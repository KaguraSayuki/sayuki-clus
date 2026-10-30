use super::job_script::{job_scripts_in, JobScript};
use super::profile::Profile;
use super::settings::{
    display_or_none, load_chemistry, load_cluster, write_charge_spin, write_cluster, write_solvent,
    ChemistrySettings, ClusterSettings, ProjectFiles, SOLVENTS,
};
use super::ui::{MenuResult, Ui};
use super::PROJECT_FILE;
use crate::cli::input_resolver::InputCandidate;
use sayuki_clus::config::edit::{replace_config_default, set_config_value, ConfigScalar};
use sayuki_clus::coordinates::atomic_number;
use sayuki_clus::project::{
    init_project_directory, load_project, ProjectInitOptions, ProjectTemplate,
};
use sayuki_clus::run::RunScheduler;
use sayuki_clus::SayukiError;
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
    let template = ask_route(ui)?;
    if template == ProjectTemplate::LabGaussianOrca {
        warn_about_heavy_elements(ui, molecule);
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
    println!(
        "{} {}",
        ui.t("已创建项目文件夹：", "Created project folder:"),
        directory.display()
    );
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
    ui.say("选择计算路线：", "Choose a route:");
    ui.say(
        "  1) 完整路线：CREST 采样 → Gaussian 优化和频率 → ORCA 单点 → 自由能排序",
        "  1) Full: CREST sampling -> Gaussian opt/freq -> ORCA single points -> free energies",
    );
    ui.say(
        "  2) 快速筛选：只做 CREST/xTB 采样和排序",
        "  2) Quick: CREST/xTB sampling and sorting only",
    );
    Ok(match ui.pick(1..=2, 1)? {
        2 => ProjectTemplate::LabQuick,
        _ => ProjectTemplate::LabGaussianOrca,
    })
}

fn warn_about_heavy_elements(ui: &Ui, molecule: &InputCandidate) {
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
        println!(
            "{} {}",
            ui.t("注意：分子含有", "Note: this molecule contains"),
            heavy.join(", ")
        );
        ui.say(
            "完整路线的默认基组只适合 H 到 Ar。请先确认基组，再修改 templates 文件夹里的模板。",
            "The full route's default basis sets only suit H to Ar. Choose a basis set and edit the files in templates first.",
        );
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
            "{} {}: {} {}, {} {}",
            ui.t("文件里写的是", "The file says"),
            molecule.config_value,
            ui.t("电荷", "charge"),
            charge,
            ui.t("自旋多重度", "multiplicity"),
            multiplicity
        );
        if parity_fits(molecule, charge, multiplicity) {
            ui.say("  1) 正确", "  1) Correct");
            ui.say("  2) 修改", "  2) Change");
            if ui.pick(1..=2, 1)? == 1 {
                return Ok((charge, multiplicity));
            }
        } else {
            say_parity_mismatch(ui);
        }
    }
    loop {
        println!();
        let charge = ui.ask_value(ui.t("电荷", "Charge"), 0i64, |_| true)?;
        let multiplicity = ui.ask_value(ui.t("自旋多重度", "Multiplicity"), 1i64, |value| {
            *value >= 1
        })?;
        if parity_fits(molecule, charge, multiplicity) {
            return Ok((charge, multiplicity));
        }
        say_parity_mismatch(ui);
    }
}

// Electron parity fixes whether the multiplicity is odd or even, and the quantum
// chemistry programs only reject a mismatch after a job has waited in the queue.
fn parity_fits(molecule: &InputCandidate, charge: i64, multiplicity: i64) -> bool {
    electron_count(molecule, charge)
        .is_none_or(|electrons| (electrons + multiplicity).rem_euclid(2) == 1)
}

fn say_parity_mismatch(ui: &Ui) {
    ui.say(
        "这个电荷和自旋多重度与分子的电子数不匹配，请重新输入。",
        "That charge and multiplicity do not fit the molecule's electron count.",
    );
}

fn ask_solvent(ui: &Ui) -> MenuResult<usize> {
    println!();
    ui.say("选择溶剂：", "Choose a solvent:");
    for (index, solvent) in SOLVENTS.iter().enumerate() {
        println!("  {}) {}", index + 1, solvent.label(ui.lang));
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
        println!(
            "{} {}",
            ui.t("上次的集群设置：", "Cluster settings from last time:"),
            start.summary(ui)
        );
        ui.say("  1) 继续使用", "  1) Use them");
        ui.say("  2) 修改", "  2) Change them");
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
            ui.say(
                "找到多个提交脚本，用哪个读取集群设置？",
                "Several job scripts were found. Which one has the cluster settings?",
            );
            for (index, (path, _)) in several.iter().enumerate() {
                println!("  {}) {}", index + 1, path.display());
            }
            ui.say("  0) 都不用", "  0) None of them");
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
        "{} {}: {}",
        ui.t("从提交脚本读到", "Read from job script"),
        path.display(),
        imported.summary(ui)
    );
    for load in [&script.gaussian_load, &script.orca_load, &script.crest_load]
        .into_iter()
        .flatten()
    {
        println!("  {}", load.replace('\n', "; "));
    }
    ui.say("  1) 使用", "  1) Use this");
    ui.say("  2) 不用，手动填写", "  2) Do not use it");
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
    cluster
}

fn ask_scheduler(ui: &Ui, current: RunScheduler) -> MenuResult<RunScheduler> {
    println!();
    ui.say("作业怎么运行？", "Where do jobs run?");
    ui.say(
        "  1) Slurm（用 sbatch 提交）",
        "  1) Slurm (submitted with sbatch)",
    );
    ui.say("  2) PBS（用 qsub 提交）", "  2) PBS (submitted with qsub)");
    ui.say(
        "  3) 这台机器上，不用队列",
        "  3) On this machine, with no queue",
    );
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
        ui.say(
            "下面的内容可以照你平时的提交脚本填写，直接回车使用方括号里的值。",
            "Answer as in your usual job script. Enter keeps the value in brackets.",
        );
        cluster.queue = ui.ask_text(ui.t("队列", "Queue"), &cluster.queue)?;
        cluster.cores = ui.ask_value(
            ui.t("每个任务的核数", "Cores per job"),
            cluster.cores,
            |v| *v >= 1,
        )?;
        cluster.memory_gb = ui.ask_value(
            ui.t("每个任务的内存 (GB)", "Memory per job (GB)"),
            cluster.memory_gb,
            |v| *v >= 1,
        )?;
        cluster.walltime = ui.ask_text(ui.t("最长运行时间", "Time limit"), &cluster.walltime)?;
        cluster.gaussian_load = ui.ask_text(
            ui.t("加载 Gaussian", "Load Gaussian"),
            &cluster.gaussian_load,
        )?;
        cluster.orca_load = ui.ask_text(ui.t("加载 ORCA", "Load ORCA"), &cluster.orca_load)?;
        cluster.crest_load = ui.ask_text(ui.t("加载 CREST", "Load CREST"), &cluster.crest_load)?;
    }
    Ok(cluster)
}

fn print_settings(ui: &Ui, chemistry: &ChemistrySettings, cluster: &ClusterSettings) {
    println!();
    ui.say("当前设置：", "Current settings:");
    let rows = [
        (ui.t("电荷", "Charge"), chemistry.charge.to_string()),
        (
            ui.t("自旋多重度", "Multiplicity"),
            chemistry.multiplicity.to_string(),
        ),
        (ui.t("溶剂", "Solvent"), chemistry.solvent.clone()),
        (
            ui.t("调度系统", "Scheduler"),
            cluster.scheduler.as_str().to_string(),
        ),
        (
            ui.t("队列", "Queue"),
            display_or_none(ui, &cluster.queue).to_string(),
        ),
        (
            ui.t("账户", "Account"),
            display_or_none(ui, &cluster.account).to_string(),
        ),
        (
            ui.t("每个任务的核数", "Cores per job"),
            cluster.cores.to_string(),
        ),
        (
            ui.t("每个任务的内存 (GB)", "Memory per job (GB)"),
            cluster.memory_gb.to_string(),
        ),
        (ui.t("最长运行时间", "Time limit"), cluster.walltime.clone()),
        (
            ui.t("加载 Gaussian", "Load Gaussian"),
            cluster.gaussian_load.clone(),
        ),
        (ui.t("加载 ORCA", "Load ORCA"), cluster.orca_load.clone()),
        (ui.t("加载 CREST", "Load CREST"), cluster.crest_load.clone()),
    ];
    for (index, (label, value)) in rows.iter().enumerate() {
        println!(
            "  {:>2}) {}: {}",
            index + 1,
            label,
            value.replace('\n', "; ")
        );
    }
    println!(
        "  13) {}",
        ui.t(
            "从提交脚本读取集群设置",
            "Read cluster settings from a job script"
        )
    );
    println!("   0) {}", ui.t("返回", "Back"));
}

pub(super) fn settings_screen(
    ui: &Ui,
    profile: &mut Profile,
    files: &ProjectFiles,
    work_started: bool,
) -> MenuResult<()> {
    loop {
        let chemistry = load_chemistry(files, ui.lang)?;
        let mut cluster = load_cluster(files)?;
        print_settings(ui, &chemistry, &cluster);
        if work_started {
            ui.say(
                "已经提交或完成的步骤不会重新计算，修改只影响之后的步骤。",
                "Steps already submitted or finished are not rerun. Changes only reach later steps.",
            );
        }
        match ui.pick(0..=13, 0)? {
            0 => return Ok(()),
            1 => {
                let charge = ui.ask_value(ui.t("电荷", "Charge"), chemistry.charge, |_| true)?;
                write_charge_spin(files, charge, chemistry.multiplicity)?;
            }
            2 => {
                let multiplicity = ui.ask_value(
                    ui.t("自旋多重度", "Multiplicity"),
                    chemistry.multiplicity,
                    |value| *value >= 1,
                )?;
                write_charge_spin(files, chemistry.charge, multiplicity)?;
            }
            3 => {
                let solvent = ask_solvent(ui)?;
                for path in write_solvent(files, &SOLVENTS[solvent])? {
                    println!(
                        "{} {}",
                        ui.t(
                            "这个模板里没有溶剂设置，没有修改：",
                            "This template has no solvent line and was not changed:"
                        ),
                        path.display()
                    );
                }
            }
            13 => {
                // The project was created one level below the folder the script was
                // uploaded to, so that folder is searched too.
                let dirs = [Path::new("."), Path::new("..")];
                if let Some(imported) = import_job_script(ui, &dirs, &cluster)? {
                    write_cluster(files, &imported)?;
                    profile.save_cluster(&imported);
                } else if job_scripts_in(&dirs).is_empty() {
                    ui.say(
                        "这里和上一级文件夹都没有带 #SBATCH 或 #PBS 的脚本。",
                        "No script with #SBATCH or #PBS lines is here or one folder up.",
                    );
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

fn edit_cluster_field(ui: &Ui, field: usize, cluster: &mut ClusterSettings) -> MenuResult<()> {
    match field {
        4 => cluster.scheduler = ask_scheduler(ui, cluster.scheduler)?,
        5 => cluster.queue = ui.ask_text(ui.t("队列", "Queue"), &cluster.queue)?,
        6 => cluster.account = ui.ask_text(ui.t("账户", "Account"), &cluster.account)?,
        7 => {
            cluster.cores = ui.ask_value(
                ui.t("每个任务的核数", "Cores per job"),
                cluster.cores,
                |v| *v >= 1,
            )?
        }
        8 => {
            cluster.memory_gb = ui.ask_value(
                ui.t("每个任务的内存 (GB)", "Memory per job (GB)"),
                cluster.memory_gb,
                |v| *v >= 1,
            )?
        }
        9 => {
            cluster.walltime = ui.ask_text(ui.t("最长运行时间", "Time limit"), &cluster.walltime)?
        }
        10 => {
            cluster.gaussian_load = ui.ask_text(
                ui.t("加载 Gaussian", "Load Gaussian"),
                &cluster.gaussian_load,
            )?
        }
        11 => {
            cluster.orca_load = ui.ask_text(ui.t("加载 ORCA", "Load ORCA"), &cluster.orca_load)?
        }
        _ => {
            cluster.crest_load =
                ui.ask_text(ui.t("加载 CREST", "Load CREST"), &cluster.crest_load)?
        }
    }
    Ok(())
}
