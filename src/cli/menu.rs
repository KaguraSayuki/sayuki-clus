//! The numbered menu: `sayukiclus` alone at a terminal (docs/v1-overhaul.zh.md,
//! section 8.2).
//!
//! It does four things: make jobs, one or a batch; show where each job stands and
//! run its next step; handle held structures; and change a few settings (method,
//! solvent, charge and multiplicity, the advance mode, a pilot). It also sets up
//! the site on first use, which the design asks of it (section 6.3).
//!
//! It is a front end only. Every action calls the function the matching command
//! calls, and every setting goes into a structured field of `job.toml` through
//! `job::edit` or into `site.toml` through `site init` and `site import`. The menu
//! keeps no state of its own: each screen reads the job and site files again, so
//! what it shows is what the commands would show. Option numbers do not change
//! with a job's state; an option that cannot apply says why when chosen. A refused
//! action prints its reason and returns to the menu rather than ending it.

mod ui;

use crate::cli::app::SiteInitArgs;
use crate::cli::commands::job::{go_report, jobs_here, load_job, StatusTable};
use crate::cli::commands::site::site_init;
use crate::cli::input_resolver::{coordinate_inputs_in, InputCandidate};
use crate::cli::job_script::job_scripts_in;
use sayuki_core::evidence::{Program, StructureState};
use sayuki_core::solvent::find_solvent;
use sayuki_core::{Result, SayukiError};
use sayuki_engine::job::edit::{
    change, first_calculation_step, method_options, settings, transition_metals, Setting,
};
use sayuki_engine::job::report::status;
use sayuki_engine::job::review::{
    accept, drop_structures, held_structures, retry, HeldStructure, RetryRequest,
};
use sayuki_engine::job::scheduler::label as scheduler_label;
use sayuki_engine::job::site::{import_site, user_dir, Site, SITE_FILE};
use sayuki_engine::job::spec::{Advance, Preset};
use sayuki_engine::job::{create_job, Job, NewJob, JOB_FILE};
use std::path::{Path, PathBuf};
use ui::{options, MenuResult, MenuStop, Ui};

/// The pilot the menu suggests for a job with a transition metal (section 7.4).
const SUGGESTED_PILOT: u32 = 3;

pub(crate) fn run_menu() -> Result<()> {
    match menu(&Ui) {
        Ok(()) | Err(MenuStop::InputClosed) => Ok(()),
        Err(MenuStop::Failed(error)) => Err(error),
    }
}

// What the main screen shows, read again before every screen.
struct View {
    /// This directory is a job.
    in_job: bool,
    jobs: Vec<PathBuf>,
    table: StatusTable,
    /// Structure files here with no job directory of their name.
    loose: Vec<InputCandidate>,
}

impl View {
    fn read() -> Result<Self> {
        let in_job = Path::new(JOB_FILE).is_file();
        let jobs = jobs_here()?;
        let loose = if in_job {
            Vec::new()
        } else {
            coordinate_inputs_in(Path::new("."))?
                .candidates
                .into_iter()
                .filter(|candidate| !job_dir_for(candidate).join(JOB_FILE).is_file())
                .collect()
        };
        Ok(Self {
            in_job,
            table: StatusTable::read(&jobs),
            jobs,
            loose,
        })
    }

    // The option Enter takes: the step a person would take next.
    fn suggestion(&self) -> usize {
        let next = |word: &str| self.table.rows.iter().any(|row| row[3].contains(word));
        if self.jobs.is_empty() {
            if self.loose.is_empty() {
                0
            } else {
                MAKE
            }
        } else if next("sayukiclus go") {
            GO
        } else if next("held/") || next("nothing passed") {
            HELD
        } else {
            0
        }
    }
}

// `new` names a job after its structure file.
fn job_dir_for(candidate: &InputCandidate) -> PathBuf {
    PathBuf::from(
        candidate
            .display_path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
}

const MAKE: usize = 1;
const GO: usize = 2;
const SHOW: usize = 3;
const HELD: usize = 4;
const SETTINGS: usize = 5;
const SITE: usize = 6;

fn menu(ui: &Ui) -> MenuResult<()> {
    let here = std::env::current_dir()
        .map(|dir| dir.display().to_string())
        .unwrap_or_else(|_| ".".to_string());
    println!("SayukiClus {} in {here}", env!("CARGO_PKG_VERSION"));
    if Site::load()?.sources.is_empty() {
        attempt(first_site(ui))?;
    }
    loop {
        let view = View::read()?;
        println!();
        println!("{}", site_line());
        if !view.jobs.is_empty() {
            println!("{}", view.table.text());
        } else if view.loose.is_empty() {
            println!("No job and no structure file (.xyz, .gjf, .inp) here. Copy a structure file here, or start the menu in a folder that has one.");
        }
        if !view.loose.is_empty() {
            println!(
                "Structure files without a job: {}",
                view.loose
                    .iter()
                    .map(|candidate| candidate.display_path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        println!();
        options(
            &[
                "Make jobs from structure files".to_string(),
                "Run the next step".to_string(),
                "Show a job in full".to_string(),
                "Held structures: retry, drop, or accept".to_string(),
                "Change a job's settings".to_string(),
                "Site settings".to_string(),
            ],
            "Quit",
        );
        let choice = ui.pick(SITE, view.suggestion())?;
        println!();
        let done = match choice {
            0 => return Ok(()),
            MAKE => make_jobs(ui, &view),
            GO => run_steps(ui, &view),
            SHOW => show_job(ui, &view),
            HELD => held(ui, &view),
            SETTINGS => change_settings(ui, &view),
            _ => site_menu(ui),
        };
        attempt(done)?;
    }
}

// A refused action is reported and the menu goes on; closed input still ends it.
fn attempt(result: MenuResult<()>) -> MenuResult<()> {
    match result {
        Err(MenuStop::Failed(error)) => {
            println!("sayukiclus: {error}");
            Ok(())
        }
        other => other,
    }
}

fn site_line() -> String {
    match Site::load() {
        Ok(site) if site.sources.is_empty() => {
            "Site: no settings yet; programs run on this machine from PATH (6 sets them up)."
                .to_string()
        }
        Ok(site) => format!(
            "Site: {}, {}.",
            site.sources
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", "),
            match site.scheduler().kind.unwrap_or_default() {
                kind @ (sayuki_engine::job::site::SchedulerKind::Slurm
                | sayuki_engine::job::site::SchedulerKind::Pbs) =>
                    format!("steps go to {}", scheduler_label(kind)),
                _ => "steps run on this machine".to_string(),
            }
        ),
        Err(error) => format!("Site: cannot be read: {error}"),
    }
}

fn fail(message: impl Into<String>) -> MenuStop {
    MenuStop::Failed(SayukiError::new(message))
}

// Picks one job: the only one without asking, else from a numbered list.
fn pick_job(ui: &Ui, view: &View, what: &str) -> MenuResult<Option<Job>> {
    match view.jobs.as_slice() {
        [] => Err(fail(no_job(view))),
        [only] => Ok(Some(load_job(Some(only.clone()))?)),
        jobs => {
            println!("{what}:");
            options(&job_lines(view), "Back");
            match ui.pick(jobs.len(), 1)? {
                0 => Ok(None),
                number => Ok(Some(load_job(Some(jobs[number - 1].clone()))?)),
            }
        }
    }
}

fn job_lines(view: &View) -> Vec<String> {
    view.table
        .rows
        .iter()
        .map(|row| format!("{}  {}", row[0], row[1]))
        .collect()
}

fn no_job(view: &View) -> String {
    if view.loose.is_empty() {
        "there is no job here yet".to_string()
    } else {
        "there is no job here yet; 1 makes one from a structure file".to_string()
    }
}

// 1: one job per chosen structure file, with the same questions `new` takes as
// options, then the two suggestions sections 7.3 and 7.4 ask of the menu.
fn make_jobs(ui: &Ui, view: &View) -> MenuResult<()> {
    if view.in_job {
        return Err(fail(
            "this directory is a job; make new jobs from the folder that holds the structure files",
        ));
    }
    if view.loose.is_empty() {
        return Err(fail(
            "every structure file here has a job already; copy another .xyz, .gjf, or .inp here first",
        ));
    }
    println!("Structure files here without a job:");
    for (index, candidate) in view.loose.iter().enumerate() {
        println!("  {}  {}", index + 1, describe_candidate(candidate));
    }
    let picked = ui
        .pick_many(view.loose.len())?
        .into_iter()
        .map(|index| &view.loose[index])
        .collect::<Vec<_>>();

    println!("Route:");
    options(
        &[
            "standard: CREST sampling, Gaussian opt+freq, ORCA single point, ranked by G"
                .to_string(),
            "quick: CREST sampling only, ranked by its energies; a file of several structures, such as cluster seeds, gets an xTB optimization of each instead".to_string(),
        ],
        "Back",
    );
    let preset = match ui.pick(2, 1)? {
        0 => return Ok(()),
        1 => Preset::Standard,
        _ => Preset::Quick,
    };
    let solvent = loop {
        let answer = ui.ask("Solvent, such as water or dichloromethane, or gas", "gas")?;
        match find_solvent(&answer) {
            Ok(found) => break found.map(|solvent| solvent.name.to_ascii_lowercase()),
            Err(error) => println!("{error}"),
        }
    };
    let unsaid = picked
        .iter()
        .filter(|candidate| candidate.charge.is_none() || candidate.multiplicity.is_none())
        .map(|candidate| candidate.display_path.display().to_string())
        .collect::<Vec<_>>();
    let (mut charge, mut multiplicity) = (None, None);
    if !unsaid.is_empty() {
        println!(
            "{} do{} not say charge and multiplicity.",
            unsaid.join(", "),
            if unsaid.len() == 1 { "es" } else { "" }
        );
        charge = Some(ui.ask_number("Charge", 0i32, |_| true)?);
        multiplicity = Some(ui.ask_number("Multiplicity", 1i32, |value| *value >= 1)?);
    }

    let mut made = Vec::new();
    for candidate in picked {
        let result = create_job(&NewJob {
            structure: candidate.display_path.clone(),
            dir: None,
            preset,
            charge: candidate.charge.is_none().then_some(charge).flatten(),
            multiplicity: candidate
                .multiplicity
                .is_none()
                .then_some(multiplicity)
                .flatten(),
            solvent: solvent.clone(),
            force: false,
        });
        match result {
            Ok(job) => {
                println!("Created {}", job.dir.join(JOB_FILE).display());
                made.push(job);
            }
            Err(error) => println!("sayukiclus: {}: {error}", candidate.display_path.display()),
        }
    }
    suggest_pilot(ui, &made)?;
    suggest_auto(ui, &made)?;
    if !made.is_empty() {
        println!("Next: 2 runs the first step.");
    }
    Ok(())
}

fn describe_candidate(candidate: &InputCandidate) -> String {
    let mut facts = vec![format!("{} atoms", candidate.atom_count)];
    if candidate.frame_count > 1 {
        facts.push(format!(
            "{} structures, so sampling is skipped",
            candidate.frame_count
        ));
    }
    if let Some(charge) = candidate.charge {
        facts.push(format!("charge {charge}"));
    }
    if let Some(multiplicity) = candidate.multiplicity {
        facts.push(format!("multiplicity {multiplicity}"));
    }
    format!("{}  {}", candidate.display_path.display(), facts.join(", "))
}

// Section 7.4: with a transition metal, problems show on three structures, so the
// first calculation step runs those first. Suggested, Enter accepts.
fn suggest_pilot(ui: &Ui, jobs: &[Job]) -> MenuResult<()> {
    let candidates = jobs
        .iter()
        .filter_map(|job| {
            let metals = transition_metals(job);
            let step = first_calculation_step(job)?;
            (!metals.is_empty()).then_some((job, step, metals))
        })
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return Ok(());
    }
    let metals = candidates
        .iter()
        .flat_map(|(_, _, metals)| metals.iter().cloned())
        .fold(Vec::<String>::new(), |mut all, metal| {
            if !all.contains(&metal) {
                all.push(metal);
            }
            all
        });
    println!(
        "{} {} a transition metal ({}). A pilot runs the {SUGGESTED_PILOT} lowest structures of the first calculation step first and stops, so a wrong spin state or method shows before the rest run.",
        names(candidates.iter().map(|(job, _, _)| *job)),
        if candidates.len() == 1 { "has" } else { "have" },
        metals.join(", ")
    );
    if ui.confirm("Run a pilot first?", true)? {
        for (job, step, _) in candidates {
            println!(
                "{}: {}",
                job.name,
                change(
                    &job.dir,
                    &Setting::Pilot {
                        step,
                        count: Some(SUGGESTED_PILOT),
                    },
                )?
            );
        }
    }
    Ok(())
}

// Section 7.3: automatic advance is offered only to closed-shell main-group jobs
// with more than one step, and never chosen for them: Enter keeps review.
fn suggest_auto(ui: &Ui, jobs: &[Job]) -> MenuResult<()> {
    let candidates = jobs
        .iter()
        .filter(|job| auto_allowed(job) && job.spec.steps.len() > 1)
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return Ok(());
    }
    println!(
        "Each step stops for your review. {} can instead go on by itself while at most {:.0}% of a step's structures are held; held structures are never passed on either way.",
        names(candidates.iter().copied()),
        candidates[0].spec.max_held * 100.0
    );
    if ui.confirm("Go on by itself?", false)? {
        for job in candidates {
            println!(
                "{}: {}",
                job.name,
                change(&job.dir, &Setting::Advance(Advance::Auto))?
            );
        }
    }
    Ok(())
}

fn auto_allowed(job: &Job) -> bool {
    job.multiplicity == 1 && transition_metals(job).is_empty()
}

fn names<'a>(jobs: impl Iterator<Item = &'a Job>) -> String {
    jobs.map(|job| job.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

// 2: `go` for one job or every job.
fn run_steps(ui: &Ui, view: &View) -> MenuResult<()> {
    let chosen = match view.jobs.as_slice() {
        [] => return Err(fail(no_job(view))),
        [only] => vec![only.clone()],
        jobs => {
            println!("Run the next step of:");
            let mut lines = vec![format!("every job ({})", jobs.len())];
            lines.extend(job_lines(view));
            options(&lines, "Back");
            match ui.pick(jobs.len() + 1, 1)? {
                0 => return Ok(()),
                1 => jobs.to_vec(),
                number => vec![jobs[number - 2].clone()],
            }
        }
    };
    let several = chosen.len() > 1;
    for dir in chosen {
        if several {
            println!("== {}", dir.display());
        }
        match load_job(Some(dir)).and_then(|job| go_report(&job)) {
            Ok(report) => println!("{report}"),
            Err(error) => println!("sayukiclus: {error}"),
        }
    }
    Ok(())
}

// 3: `status` of one job.
fn show_job(ui: &Ui, view: &View) -> MenuResult<()> {
    if let Some(job) = pick_job(ui, view, "Show which job")? {
        println!("{}", status(&job)?);
    }
    Ok(())
}

// 4: the held structures of a job's latest step, and `retry`, `drop`, or `accept`.
fn held(ui: &Ui, view: &View) -> MenuResult<()> {
    let mut holding = Vec::new();
    for dir in &view.jobs {
        let job = load_job(Some(dir.clone()))?;
        if let Some((step, held)) = held_structures(&job)? {
            if !held.is_empty() {
                holding.push((job, step, held));
            }
        }
    }
    let (job, step, held) = match holding.len() {
        0 if view.jobs.is_empty() => return Err(fail(no_job(view))),
        0 => {
            println!("No job here holds a structure in its latest step.");
            return Ok(());
        }
        1 => holding.remove(0),
        count => {
            println!("Which job:");
            let lines = holding
                .iter()
                .map(|(job, step, held)| {
                    format!("{}  {} held in step {step}", job.name, held.len())
                })
                .collect::<Vec<_>>();
            options(&lines, "Back");
            match ui.pick(count, 1)? {
                0 => return Ok(()),
                number => holding.remove(number - 1),
            }
        }
    };
    println!("Held in step {step} of {}:", job.name);
    print_held(&held);
    println!(
        "Logs and last geometries are in {}/results/held/.",
        job.dir.display()
    );
    options(
        &[
            "Retry from the last geometry".to_string(),
            "Drop: leave out of the selection".to_string(),
            "Accept a suspicious structure, with a reason".to_string(),
        ],
        "Back",
    );
    match ui.pick(3, 1)? {
        0 => Ok(()),
        1 => {
            let ids = pick_ids(ui, &held)?;
            let request = RetryRequest {
                ids,
                ..RetryRequest::default()
            };
            println!("{}", retry(&job, &request)?);
            Ok(())
        }
        2 => {
            let ids = pick_ids(ui, &held)?;
            let reason = ui.ask("Why (optional)", "")?;
            let reason = (!reason.is_empty()).then_some(reason);
            println!("{}", drop_structures(&job, &ids, reason.as_deref())?);
            Ok(())
        }
        _ => {
            let suspicious = held
                .iter()
                .filter(|structure| structure.state == StructureState::Suspicious)
                .cloned()
                .collect::<Vec<_>>();
            if suspicious.is_empty() {
                return Err(fail(
                    "only a suspicious structure can be accepted; unconverged and failed ones are retried or dropped",
                ));
            }
            if suspicious.len() < held.len() {
                println!("Only these can be accepted:");
                print_held(&suspicious);
            }
            let ids = pick_ids(ui, &suspicious)?;
            let reason =
                ui.ask_required("Why may it pass? This is kept with it and in methods.txt")?;
            println!("{}", accept(&job, &ids, &reason)?);
            Ok(())
        }
    }
}

fn print_held(held: &[HeldStructure]) {
    for (index, structure) in held.iter().enumerate() {
        println!(
            "  {}  {}  {:<11} {}",
            index + 1,
            structure.id,
            structure.state.name(),
            structure.reason
        );
    }
}

fn pick_ids(ui: &Ui, held: &[HeldStructure]) -> MenuResult<Vec<String>> {
    if let [only] = held {
        return Ok(vec![only.id.clone()]);
    }
    Ok(ui
        .pick_many(held.len())?
        .into_iter()
        .map(|index| held[index].id.clone())
        .collect())
}

// 5: the settings of one job, changed one at a time until Back.
fn change_settings(ui: &Ui, view: &View) -> MenuResult<()> {
    let Some(job) = pick_job(ui, view, "Change which job")? else {
        return Ok(());
    };
    loop {
        // Read again after each change, so the screen shows the file.
        let job = load_job(Some(job.dir.clone()))?;
        let current = settings(&job)?;
        println!(
            "Settings of {} ({}):",
            job.name,
            job.dir.join(JOB_FILE).display()
        );
        let fixed = current
            .molecule_fixed_by
            .as_ref()
            .map(|step| format!(" (fixed: step {step} has run)"))
            .unwrap_or_default();
        let mut lines = vec![
            format!(
                "Solvent: {}{fixed}",
                current.solvent.as_deref().unwrap_or("gas phase")
            ),
            format!(
                "Charge {}, multiplicity {}{}{fixed}",
                current.charge,
                current.multiplicity,
                if current.charge_in_file {
                    format!(" (from {})", current.structure)
                } else {
                    String::new()
                }
            ),
            format!(
                "Advance: {}",
                match current.advance {
                    Advance::Review => "stop for review after every step",
                    Advance::Auto => "go on by itself while few structures are held",
                }
            ),
        ];
        for step in &current.steps {
            let mut line = format!(
                "Step {} ({} {}): method {}",
                step.name,
                step.program.name(),
                step.task.name(),
                step.method
            );
            if let Some(pilot) = step.pilot {
                line.push_str(&format!("; pilot {pilot}"));
            }
            if step.started {
                line.push_str("; has run");
            }
            lines.push(line);
        }
        options(&lines, "Back");
        let choice = ui.pick(lines.len(), 0)?;
        let result = match choice {
            0 => return Ok(()),
            1 => ask_solvent(ui, &job),
            2 => ask_charge(ui, &job),
            3 => ask_advance(ui, &job),
            number => {
                let step = &current.steps[number - 4];
                ask_step(ui, &job, &step.name, step.program, step.started, step.task)
            }
        };
        attempt(result)?;
        println!();
    }
}

fn ask_solvent(ui: &Ui, job: &Job) -> MenuResult<()> {
    let current = job.spec.solvent.map_or("gas".to_string(), |solvent| {
        solvent.name.to_ascii_lowercase()
    });
    let answer = ui.ask(
        "Solvent, such as water or dichloromethane, or gas",
        &current,
    )?;
    println!("{}", change(&job.dir, &Setting::Solvent(Some(answer)))?);
    Ok(())
}

fn ask_charge(ui: &Ui, job: &Job) -> MenuResult<()> {
    let charge = ui.ask_number("Charge", job.charge, |_| true)?;
    let multiplicity = ui.ask_number("Multiplicity", job.multiplicity, |value| *value >= 1)?;
    println!("{}", change(&job.dir, &Setting::Charge(charge))?);
    println!(
        "{}",
        change(&job.dir, &Setting::Multiplicity(multiplicity))?
    );
    Ok(())
}

fn ask_advance(ui: &Ui, job: &Job) -> MenuResult<()> {
    if !auto_allowed(job) {
        return Err(fail(format!(
            "the menu offers automatic advance only for closed-shell molecules without a transition metal, where few structures are held; to use it for {} anyway, write advance = \"auto\" under [route] in job.toml",
            job.name
        )));
    }
    options(
        &[
            "Stop for review after every step".to_string(),
            "Go on by itself while few structures are held".to_string(),
        ],
        "Back",
    );
    let current = match job.spec.advance {
        Advance::Review => 1,
        Advance::Auto => 2,
    };
    let advance = match ui.pick(2, current)? {
        0 => return Ok(()),
        1 => Advance::Review,
        _ => Advance::Auto,
    };
    println!("{}", change(&job.dir, &Setting::Advance(advance))?);
    Ok(())
}

fn ask_step(
    ui: &Ui,
    job: &Job,
    step: &str,
    program: Program,
    started: bool,
    task: sayuki_core::evidence::Task,
) -> MenuResult<()> {
    let can_pilot = !started && task != sayuki_core::evidence::Task::Sample;
    let mut lines = vec!["Method".to_string()];
    if can_pilot {
        lines.push("Pilot: run the lowest structures first and stop".to_string());
    }
    options(&lines, "Back");
    match ui.pick(lines.len(), 1)? {
        0 => Ok(()),
        1 => ask_method(ui, job, step, program),
        _ => {
            let current = job
                .spec
                .step(step)
                .and_then(|step| step.pilot)
                .map_or(SUGGESTED_PILOT, |pilot| pilot as u32);
            let count = ui.ask_number(
                "How many structures first (0 for no pilot)",
                current,
                |_| true,
            )?;
            let count = (count > 0).then_some(count);
            println!(
                "{}",
                change(
                    &job.dir,
                    &Setting::Pilot {
                        step: step.to_string(),
                        count,
                    },
                )?
            );
            Ok(())
        }
    }
}

fn ask_method(ui: &Ui, job: &Job, step: &str, program: Program) -> MenuResult<()> {
    let extra = method_options(job, step)?;
    let mut lines = vec!["The default for this step".to_string()];
    lines.extend(extra.iter().map(|(label, _)| label.clone()));
    let typed = match program {
        Program::Crest | Program::Xtb => "Type a level: gfn2, gfn1, or gfnff",
        Program::Gaussian => {
            "Type the route keywords, such as B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ"
        }
        Program::Orca => "Type the ! keywords, such as r2SCAN-3c",
    };
    lines.push(typed.to_string());
    options(&lines, "Back");
    let choice = ui.pick(lines.len(), 1)?;
    let method = match choice {
        0 => return Ok(()),
        1 => None,
        number if number == lines.len() => Some(ui.ask_required("Keywords")?),
        number => Some(extra[number - 2].1.clone()),
    };
    println!(
        "{}",
        change(
            &job.dir,
            &Setting::Method {
                step: step.to_string(),
                method,
            },
        )?
    );
    Ok(())
}

// 6: the site settings, as `site init`, `site import`, and `site show` change and
// print them.
fn site_menu(ui: &Ui) -> MenuResult<()> {
    println!("{}", site_line());
    options(
        &[
            "Read them from a job script that works on this cluster".to_string(),
            "Import a site file someone in your group gave you".to_string(),
            "Probe them: one short calculation per program on a compute node".to_string(),
            "Show them".to_string(),
        ],
        "Back",
    );
    match ui.pick(4, 0)? {
        0 => Ok(()),
        1 => from_script(ui),
        2 => import(ui),
        3 => Ok(site_init(SiteInitArgs {
            from: None,
            molecule: None,
            no_probe: false,
            force: false,
        })?),
        _ => {
            let site = Site::load()?;
            println!("# {}", site.describe_sources());
            print!(
                "{}",
                sayuki_engine::job::site::site_text(&site.self_contained()?)?
            );
            Ok(())
        }
    }
}

// Section 6.3: on first use, ask where the site settings come from.
fn first_site(ui: &Ui) -> MenuResult<()> {
    println!("No site settings yet: SayukiClus does not know how this machine starts programs or which queue to use.");
    options(
        &[
            "Read them from a job script that works on this cluster".to_string(),
            "Import a site file someone in your group gave you".to_string(),
        ],
        "Not now; ask again next time",
    );
    match ui.pick(2, 1)? {
        0 => Ok(()),
        1 => from_script(ui),
        _ => import(ui),
    }
}

fn from_script(ui: &Ui) -> MenuResult<()> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut dirs = vec![Path::new(".")];
    if let Some(home) = &home {
        dirs.push(home.as_path());
    }
    let found = job_scripts_in(&dirs)
        .first()
        .map(|(path, _)| path.display().to_string())
        .unwrap_or_default();
    let path = if found.is_empty() {
        ui.ask_required("Path of a job script you submit calculations with")?
    } else {
        ui.ask("Path of a job script you submit calculations with", &found)?
    };
    let probe = ui.confirm(
        "Probe the settings now with one short calculation per program?",
        true,
    )?;
    site_init(SiteInitArgs {
        from: Some(PathBuf::from(path)),
        molecule: None,
        no_probe: !probe,
        force: true,
    })?;
    Ok(())
}

fn import(ui: &Ui) -> MenuResult<()> {
    let path = PathBuf::from(ui.ask_required("Path of the site file")?);
    let existing = user_dir().map(|dir| dir.join(SITE_FILE));
    let force = match &existing {
        Some(existing) if existing.is_file() => {
            if !ui.confirm(
                &format!(
                    "Replace {}? The old one is kept as site.toml.bak",
                    existing.display()
                ),
                false,
            )? {
                return Ok(());
            }
            true
        }
        _ => false,
    };
    let written = import_site(&path, force)?;
    println!("Imported {} to {}", path.display(), written.display());
    Ok(())
}
