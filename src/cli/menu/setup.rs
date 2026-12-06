use super::job_script::{job_scripts_in, JobScript};
use super::profile::Profile;
use super::settings::{
    display_or_none, load_chemistry, load_cluster, write_charge_spin, write_cluster,
    write_gaussian_level, write_orca_level, write_sampling_length, write_sampling_temperature,
    write_solvent, ChemistrySettings, ClusterSettings, GaussianLevel, OrcaLevel, ProjectFiles,
    SOLVENTS,
};
use super::ui::{MenuResult, Ui};
use super::PROJECT_FILE;
use crate::cli::input_resolver::InputCandidate;
use sayuki_core::SayukiError;
use sayuki_engine::config::edit::{
    replace_config_default, replace_in_file, set_config_value, ConfigScalar,
};
use sayuki_engine::coordinates::atomic_number;
use sayuki_engine::project::{
    init_project_directory, load_project, ProjectInitOptions, ProjectTemplate,
};
use sayuki_engine::run::RunScheduler;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

// Questions that turn a molecule file into a runnable project. Each one has a
// default, and everything a file already states is offered for confirmation rather
// than asked, so a second molecule takes a few presses of Enter. The project itself
// comes from the same scaffold as `sayukiclus new`; only the values change.

// The standard template's 6-31G(d,p) is meant for period 1-3 elements, and a heavier
// atom needs a basis-set decision the menu cannot make for anyone.
const LAST_DEFAULT_BASIS_ELEMENT: usize = 18;

pub(super) fn create_project(
    ui: &Ui,
    profile: &mut Profile,
    molecule: &InputCandidate,
) -> MenuResult<()> {
    // Existing structures replace sampling, and only the full route has a step to
    // take them. Their settings are the same questions as for one molecule.
    let several = molecule.frame_count > 1;
    let template = if several {
        println!();
        println!(
            "These {} structures go straight to the Gaussian step, so CREST sampling is skipped.",
            molecule.frame_count
        );
        ProjectTemplate::LabGaussianOrca
    } else {
        ask_route(ui)?
    };
    if template == ProjectTemplate::LabGaussianOrca {
        warn_about_heavy_elements(molecule);
    }
    let (charge, multiplicity) = ask_charge_spin(ui, molecule)?;
    let solvent = ask_solvent(ui)?;
    let cluster = choose_cluster(ui, profile)?;

    let file_name = molecule
        .display_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| SayukiError::new("the molecule file name is not valid text"))?
        .to_string();
    let stem = molecule
        .display_path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("project")
        .to_string();
    let directory = unused_directory(&stem);
    init_project_directory(&ProjectInitOptions {
        template,
        output_dir: directory.clone(),
        force: false,
        print_stdout: false,
    })?;
    // A copy, because this is the user's own file and may belong to other jobs.
    fs::copy(&molecule.display_path, directory.join(&file_name))?;
    env::set_current_dir(&directory)?;
    if several {
        start_from_structures(&file_name)?;
    }

    let project = load_project(PROJECT_FILE)?;
    let files = ProjectFiles::discover(&project)?;
    if let Some(stage) = &files.crest {
        set_config_value(
            &stage.config,
            "sample",
            &["input", "input_path"],
            "input",
            ConfigScalar::Text(&file_name),
        )?;
    }
    replace_config_default(
        Path::new(PROJECT_FILE),
        "project",
        "default_input",
        "input.xyz",
        &file_name,
    )?;
    set_config_value(
        Path::new(PROJECT_FILE),
        "project",
        &["name"],
        "name",
        ConfigScalar::Text(&stem),
    )?;
    write_charge_spin(&files, charge, multiplicity)?;
    write_solvent(&files, &SOLVENTS[solvent])?;
    write_cluster(&files, &cluster)?;
    profile.save_cluster(&cluster);

    println!();
    println!("Created project folder: {}", directory.display());
    Ok(())
}

// Rewrites a just-generated standard project to begin at the Gaussian stage, so these
// names are the scaffold's own. The sampling files go with the stage because
// `run-fast.sh` and a stray CREST template would describe a step that no longer
// exists. The topology filter goes too: it compared against the molecule CREST was
// given, and a generated cluster has no single bond graph to hold every frame to.
fn start_from_structures(file_name: &str) -> Result<(), SayukiError> {
    let project = Path::new(PROJECT_FILE);
    replace_in_file(project, r"(?ms)^\[stage\.crest\]\n.*?\n\n", "")?;
    set_config_value(
        project,
        "project",
        &["description"],
        "description",
        ConfigScalar::Text("Gaussian optfreq -> ORCA high-level SP -> combined G"),
    )?;
    for path in [
        "00-crest-100c.toml",
        "templates/crest-imtd-gc-100c.toml",
        "templates/xtb-preopt.xcontrol",
        "run-fast.sh",
    ] {
        fs::remove_file(path)?;
    }
    let gaussian = Path::new("01-gaussian-optfreq.toml");
    set_config_value(
        gaussian,
        "run",
        &["input", "input_path"],
        "input",
        ConfigScalar::Text(file_name),
    )?;
    replace_in_file(
        gaussian,
        r"(?m)^# DFT optimization can rearrange.*\n# The crest stage.*\ntopology_check.*\ntopology_reference.*\n",
        "",
    )?;
    Ok(())
}

fn unused_directory(stem: &str) -> PathBuf {
    let first = PathBuf::from(stem);
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|number| PathBuf::from(format!("{}-{}", stem, number)))
        .find(|path| !path.exists())
        .expect("an unused directory name exists")
}

fn ask_route(ui: &Ui) -> MenuResult<ProjectTemplate> {
    println!();
    println!("Choose a route:");
    println!(
        "  1) Full: CREST sampling -> Gaussian opt/freq -> ORCA single points -> free energies"
    );
    println!("  2) Quick: CREST/xTB sampling and sorting only");
    Ok(match ui.pick(1..=2, 1)? {
        2 => ProjectTemplate::LabQuick,
        _ => ProjectTemplate::LabGaussianOrca,
    })
}

fn warn_about_heavy_elements(molecule: &InputCandidate) {
    let mut heavy = molecule
        .symbols
        .iter()
        .filter(|symbol| {
            atomic_number(symbol).is_none_or(|number| number > LAST_DEFAULT_BASIS_ELEMENT)
        })
        .cloned()
        .collect::<Vec<_>>();
    heavy.sort();
    heavy.dedup();
    if !heavy.is_empty() {
        println!();
        println!("Note: this molecule contains {}", heavy.join(", "));
        println!("The full route's default basis sets only suit H to Ar. Choose a basis set and edit the files in templates first.");
    }
}

fn electron_count(molecule: &InputCandidate, charge: i64) -> Option<i64> {
    let nuclear = molecule
        .symbols
        .iter()
        .map(|symbol| atomic_number(symbol).map(|number| number as i64))
        .sum::<Option<i64>>()?;
    Some(nuclear - charge)
}

fn ask_charge_spin(ui: &Ui, molecule: &InputCandidate) -> MenuResult<(i64, i64)> {
    let stated = molecule.charge.zip(molecule.multiplicity);
    if let Some((charge, multiplicity)) = stated {
        let (charge, multiplicity) = (i64::from(charge), i64::from(multiplicity));
        println!();
        println!(
            "The file says {}: charge {}, multiplicity {}",
            molecule.config_value, charge, multiplicity
        );
        if parity_fits(molecule, charge, multiplicity) {
            println!("  1) Correct");
            println!("  2) Change");
            if ui.pick(1..=2, 1)? == 1 {
                return Ok((charge, multiplicity));
            }
        } else {
            say_parity_mismatch();
        }
    }
    loop {
        println!();
        let charge = ui.ask_value("Charge", 0i64, |_| true)?;
        let multiplicity = ui.ask_value("Multiplicity", 1i64, |value| *value >= 1)?;
        if parity_fits(molecule, charge, multiplicity) {
            return Ok((charge, multiplicity));
        }
        say_parity_mismatch();
    }
}

// Electron parity fixes whether the multiplicity is odd or even, and the quantum
// chemistry programs only reject a mismatch after a job has waited in the queue.
fn parity_fits(molecule: &InputCandidate, charge: i64, multiplicity: i64) -> bool {
    electron_count(molecule, charge)
        .is_none_or(|electrons| (electrons + multiplicity).rem_euclid(2) == 1)
}

fn say_parity_mismatch() {
    println!("That charge and multiplicity do not fit the molecule's electron count.");
}

fn ask_solvent(ui: &Ui) -> MenuResult<usize> {
    println!();
    println!("Choose a solvent:");
    for (index, solvent) in SOLVENTS.iter().enumerate() {
        println!("  {}) {}", index + 1, solvent.name);
    }
    Ok(ui.pick(1..=SOLVENTS.len(), 1)? - 1)
}

// Order of trust: a script that runs on this cluster today, then the answers given
// last time, then typing it in.
fn choose_cluster(ui: &Ui, profile: &Profile) -> MenuResult<ClusterSettings> {
    let start = profile
        .cluster
        .clone()
        .unwrap_or_else(ClusterSettings::starting_values);
    if let Some(imported) = import_job_script(ui, &[Path::new(".")], &start)? {
        return Ok(imported);
    }
    if profile.cluster.is_some() {
        println!();
        println!("Cluster settings from last time: {}", start.summary());
        println!("  1) Use them");
        println!("  2) Change them");
        if ui.pick(1..=2, 1)? == 1 {
            return Ok(start);
        }
    }
    ask_cluster(ui, start)
}

pub(super) fn import_job_script(
    ui: &Ui,
    dirs: &[&Path],
    base: &ClusterSettings,
) -> MenuResult<Option<ClusterSettings>> {
    let scripts = job_scripts_in(dirs);
    let Some((path, script)) = (match scripts.as_slice() {
        [] => None,
        [only] => Some(only),
        several => {
            println!();
            println!("Several job scripts were found. Which one has the cluster settings?");
            for (index, (path, _)) in several.iter().enumerate() {
                println!("  {}) {}", index + 1, path.display());
            }
            println!("  0) None of them");
            match ui.pick(0..=several.len(), 1)? {
                0 => return Ok(None),
                choice => several.get(choice - 1),
            }
        }
    }) else {
        return Ok(None);
    };
    let imported = apply_job_script(base, script);
    println!();
    println!(
        "Read from job script {}: {}",
        path.display(),
        imported.summary()
    );
    for load in [&script.gaussian_load, &script.orca_load, &script.crest_load]
        .into_iter()
        .flatten()
    {
        println!("  {}", load.replace('\n', "; "));
    }
    println!("  1) Use this");
    println!("  2) Do not use it");
    Ok((ui.pick(1..=2, 1)? == 1).then_some(imported))
}

pub(super) fn apply_job_script(base: &ClusterSettings, script: &JobScript) -> ClusterSettings {
    let mut cluster = base.clone();
    cluster.scheduler = script.scheduler;
    cluster.queue = script.queue.clone().unwrap_or(cluster.queue);
    cluster.account = script.account.clone().unwrap_or(cluster.account);
    cluster.cores = script.cores.unwrap_or(cluster.cores);
    cluster.memory_gb = script.memory_gb.unwrap_or(cluster.memory_gb);
    cluster.walltime = script.walltime.clone().unwrap_or(cluster.walltime);
    cluster.gaussian_load = script
        .gaussian_load
        .clone()
        .unwrap_or(cluster.gaussian_load);
    cluster.orca_load = script.orca_load.clone().unwrap_or(cluster.orca_load);
    cluster.crest_load = script.crest_load.clone().unwrap_or(cluster.crest_load);
    cluster.drop_unusable_loads();
    cluster
}

fn ask_scheduler(ui: &Ui, current: RunScheduler) -> MenuResult<RunScheduler> {
    println!();
    println!("Where do jobs run?");
    println!("  1) Slurm (submitted with sbatch)");
    println!("  2) PBS (submitted with qsub)");
    println!("  3) On this machine, with no queue");
    let default = match current {
        RunScheduler::Slurm => 1,
        RunScheduler::Pbs => 2,
        RunScheduler::Local => 3,
    };
    Ok(match ui.pick(1..=3, default)? {
        1 => RunScheduler::Slurm,
        2 => RunScheduler::Pbs,
        _ => RunScheduler::Local,
    })
}

fn ask_cluster(ui: &Ui, start: ClusterSettings) -> MenuResult<ClusterSettings> {
    let mut cluster = start;
    cluster.scheduler = ask_scheduler(ui, cluster.scheduler)?;
    if cluster.scheduler != RunScheduler::Local {
        println!();
        println!("Answer as in your usual job script. Enter keeps the value in brackets.");
        cluster.queue = ui.ask_text("Queue", &cluster.queue)?;
        cluster.cores = ui.ask_value("Cores per job", cluster.cores, |v| *v >= 1)?;
        cluster.memory_gb = ui.ask_value("Memory per job (GB)", cluster.memory_gb, |v| *v >= 1)?;
        cluster.walltime = ui.ask_text("Time limit", &cluster.walltime)?;
        cluster.gaussian_load = ui.ask_text("Load Gaussian", &cluster.gaussian_load)?;
        cluster.orca_load = ui.ask_text("Load ORCA", &cluster.orca_load)?;
        cluster.crest_load = ui.ask_text("Load CREST", &cluster.crest_load)?;
    }
    Ok(cluster)
}

// One row of the settings screen. Rows come from what the project has, so a quick
// project offers no Gaussian method and a project that started from existing
// structures offers no sampling settings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Field {
    Charge,
    Multiplicity,
    Solvent,
    GaussianLevel,
    OrcaLevel,
    SamplingTemperature,
    SamplingLength,
    Scheduler,
    Queue,
    Account,
    Cores,
    Memory,
    Walltime,
    GaussianLoad,
    OrcaLoad,
    CrestLoad,
    JobScript,
}

const AUTO_LENGTH: &str = "chosen by CREST";

fn settings_rows(
    files: &ProjectFiles,
    chemistry: &ChemistrySettings,
    cluster: &ClusterSettings,
) -> Vec<(Field, &'static str, String)> {
    let shown = |value: &str| display_or_none(value).replace('\n', "; ");
    let mut rows = vec![
        (Field::Charge, "Charge", chemistry.charge.to_string()),
        (
            Field::Multiplicity,
            "Multiplicity",
            chemistry.multiplicity.to_string(),
        ),
        (Field::Solvent, "Solvent", chemistry.solvent.clone()),
    ];
    if let Some(level) = &chemistry.gaussian {
        rows.push((Field::GaussianLevel, "Gaussian method/basis", level.label()));
    }
    if let Some(level) = &chemistry.orca {
        rows.push((Field::OrcaLevel, "ORCA method/basis", level.label()));
    }
    if let Some(sampling) = &chemistry.sampling {
        rows.push((
            Field::SamplingTemperature,
            "Sampling temperature (K)",
            sampling.temperature.clone(),
        ));
        rows.push((
            Field::SamplingLength,
            "Sampling length (ps)",
            sampling
                .length
                .clone()
                .unwrap_or_else(|| AUTO_LENGTH.to_string()),
        ));
    }
    rows.extend([
        (
            Field::Scheduler,
            "Scheduler",
            cluster.scheduler.as_str().to_string(),
        ),
        (Field::Queue, "Queue", shown(&cluster.queue)),
        (Field::Account, "Account", shown(&cluster.account)),
        (Field::Cores, "Cores per job", cluster.cores.to_string()),
        (
            Field::Memory,
            "Memory per job (GB)",
            cluster.memory_gb.to_string(),
        ),
        (Field::Walltime, "Time limit", cluster.walltime.clone()),
    ]);
    if files.gaussian.is_some() {
        rows.push((
            Field::GaussianLoad,
            "Load Gaussian",
            shown(&cluster.gaussian_load),
        ));
    }
    if files.orca.is_some() {
        rows.push((Field::OrcaLoad, "Load ORCA", shown(&cluster.orca_load)));
    }
    if files.crest.is_some() {
        rows.push((Field::CrestLoad, "Load CREST", shown(&cluster.crest_load)));
    }
    rows.push((
        Field::JobScript,
        "Read cluster settings from a job script",
        String::new(),
    ));
    rows
}

fn print_settings(rows: &[(Field, &'static str, String)]) {
    println!();
    println!("Current settings:");
    for (index, (_, label, value)) in rows.iter().enumerate() {
        if value.is_empty() {
            println!("  {:>2}) {}", index + 1, label);
        } else {
            println!("  {:>2}) {}: {}", index + 1, label, value);
        }
    }
    println!("   0) Back");
}

pub(super) fn settings_screen(
    ui: &Ui,
    profile: &mut Profile,
    files: &ProjectFiles,
    work_started: bool,
) -> MenuResult<()> {
    loop {
        let chemistry = load_chemistry(files)?;
        let mut cluster = load_cluster(files)?;
        let rows = settings_rows(files, &chemistry, &cluster);
        print_settings(&rows);
        if work_started {
            println!(
                "Steps already submitted or finished are not rerun. Changes only reach later steps."
            );
        }
        let choice = ui.pick(0..=rows.len(), 0)?;
        if choice == 0 {
            return Ok(());
        }
        match rows[choice - 1].0 {
            Field::Charge => {
                let charge = ui.ask_value("Charge", chemistry.charge, |_| true)?;
                write_charge_spin(files, charge, chemistry.multiplicity)?;
            }
            Field::Multiplicity => {
                let multiplicity =
                    ui.ask_value("Multiplicity", chemistry.multiplicity, |value| *value >= 1)?;
                write_charge_spin(files, chemistry.charge, multiplicity)?;
            }
            Field::Solvent => {
                let solvent = ask_solvent(ui)?;
                for path in write_solvent(files, &SOLVENTS[solvent])? {
                    println!(
                        "This template has no solvent line and was not changed: {}",
                        path.display()
                    );
                }
            }
            Field::GaussianLevel => {
                if let Some(level) = &chemistry.gaussian {
                    write_gaussian_level(files, &ask_gaussian_level(ui, level)?)?;
                }
            }
            Field::OrcaLevel => {
                if let Some(level) = &chemistry.orca {
                    write_orca_level(files, &ask_orca_level(ui, level)?)?;
                }
            }
            Field::SamplingTemperature => {
                if let Some(sampling) = &chemistry.sampling {
                    let current = sampling.temperature.parse().unwrap_or(373.15);
                    let kelvin =
                        ui.ask_value("Sampling temperature (K)", current, |value| *value > 0.0)?;
                    write_sampling_temperature(files, kelvin)?;
                }
            }
            Field::SamplingLength => ask_sampling_length(ui, files)?,
            Field::JobScript => {
                // The project was created one level below the folder the script was
                // uploaded to, so that folder is searched too.
                let dirs = [Path::new("."), Path::new("..")];
                if let Some(imported) = import_job_script(ui, &dirs, &cluster)? {
                    write_cluster(files, &imported)?;
                    profile.save_cluster(&imported);
                } else if job_scripts_in(&dirs).is_empty() {
                    println!("No script with #SBATCH or #PBS lines is here or one folder up.");
                }
            }
            field => {
                edit_cluster_field(ui, field, &mut cluster)?;
                write_cluster(files, &cluster)?;
                profile.save_cluster(&cluster);
            }
        }
    }
}

// Dispersion is asked with the method because it is a pair: GD3BJ has no parameters
// for M06-2X, and Gaussian stops on it, while wB97XD already includes its own.
fn ask_gaussian_level(ui: &Ui, current: &GaussianLevel) -> MenuResult<GaussianLevel> {
    println!(
        "The method and dispersion must suit each other, and the basis must cover every element."
    );
    Ok(GaussianLevel {
        method: ui.ask_word("Gaussian method", &current.method)?,
        basis: ui.ask_word("Gaussian basis set", &current.basis)?,
        dispersion: ui.ask_clearable("EmpiricalDispersion", &current.dispersion)?,
    })
}

fn ask_orca_level(ui: &Ui, current: &OrcaLevel) -> MenuResult<OrcaLevel> {
    Ok(OrcaLevel {
        method: ui.ask_word("ORCA method", &current.method)?,
        basis: ui.ask_clearable("ORCA basis set", &current.basis)?,
    })
}

// CREST scales its own length to the molecule. A fixed one is not, and it is the
// value most likely to turn a small job into one that outlives its walltime.
fn ask_sampling_length(ui: &Ui, files: &ProjectFiles) -> MenuResult<()> {
    println!();
    println!("Sampling length:");
    println!("  1) Let CREST choose from the size of the molecule");
    println!("  2) Fixed length in ps");
    if ui.pick(1..=2, 1)? == 1 {
        write_sampling_length(files, None)?;
        return Ok(());
    }
    let length = ui.ask_value("Sampling length (ps)", 100.0, |value: &f64| *value > 0.0)?;
    write_sampling_length(files, Some(&length.to_string()))?;
    Ok(())
}

fn edit_cluster_field(ui: &Ui, field: Field, cluster: &mut ClusterSettings) -> MenuResult<()> {
    match field {
        Field::Scheduler => cluster.scheduler = ask_scheduler(ui, cluster.scheduler)?,
        Field::Queue => cluster.queue = ui.ask_text("Queue", &cluster.queue)?,
        Field::Account => cluster.account = ui.ask_clearable("Account", &cluster.account)?,
        Field::Cores => {
            cluster.cores = ui.ask_value("Cores per job", cluster.cores, |v| *v >= 1)?
        }
        Field::Memory => {
            cluster.memory_gb =
                ui.ask_value("Memory per job (GB)", cluster.memory_gb, |v| *v >= 1)?
        }
        Field::Walltime => cluster.walltime = ui.ask_text("Time limit", &cluster.walltime)?,
        Field::GaussianLoad => {
            cluster.gaussian_load = ui.ask_clearable("Load Gaussian", &cluster.gaussian_load)?
        }
        Field::OrcaLoad => cluster.orca_load = ui.ask_clearable("Load ORCA", &cluster.orca_load)?,
        Field::CrestLoad => {
            cluster.crest_load = ui.ask_clearable("Load CREST", &cluster.crest_load)?
        }
        _ => {}
    }
    Ok(())
}
