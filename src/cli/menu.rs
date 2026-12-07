use crate::cli::commands::doctor::parse_doctor_args;
use crate::cli::commands::production::{
    cmd_check, cmd_collect, cmd_failed, cmd_go, cmd_log, cmd_retry, cmd_status, cmd_submit,
};
use crate::cli::commands::stage::{project_status_rows, stage_failure_report, ProjectStatusRow};
use crate::cli::help::print_menu_help;
use crate::cli::input_resolver::{coordinate_inputs_in, InputCandidate};
use crate::cli::output::format_frame_indices;
use crate::cli::project_doctor::project_doctor_checks;
use sayuki_core::{Result, SayukiError};
use sayuki_engine::config::SayukiConfig;
use sayuki_engine::doctor::{run_doctor, CheckStatus};
use sayuki_engine::project::{load_project, ProjectDefinition};
use sayuki_engine::run::read_scheduler_state;
use sayuki_engine::thermo::imaginary_frequency_warning;
use sayuki_engine::xyz::read_xyz;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

mod generate;
pub(crate) mod job_script;
mod next;
mod profile;
mod settings;
mod setup;
mod ui;

use generate::generate_screen;
use next::{plan_project, NextStep, ProjectPlan};
use profile::Profile;
use settings::{load_chemistry, load_cluster, ProjectFiles};
use setup::{create_project, settings_screen};
use ui::{MenuResult, MenuStop, Ui};

// The guided entry point: `sayukiclus` alone, in a terminal, for people who should
// not need to learn the commands or the task files. It is a front end and owns no
// behaviour of its own. Every action calls the production command a user could type,
// every value lands in the task files `sayukiclus check` reads, and project state
// comes from the rows `status` prints, so the menu cannot drift from the CLI.
pub(super) const PROJECT_FILE: &str = "sayuki.project.toml";

// How much of a log to show in the terminal before pointing at the file.
const LOG_TAIL_LINES: usize = 30;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Flow {
    Continue,
    Exit,
}

pub(crate) fn cmd_menu(args: &[String]) -> Result<()> {
    if let Some(first) = args.first() {
        if matches!(first.as_str(), "-h" | "--help") {
            print_menu_help();
            return Ok(());
        }
        return Err(SayukiError::new(format!(
            "unknown menu option: {}; run 'sayukiclus menu --help'",
            first
        )));
    }
    let mut profile = Profile::load();
    match run_menu(&Ui, &mut profile) {
        Ok(()) | Err(MenuStop::InputClosed) => Ok(()),
        Err(MenuStop::Failed(err)) => Err(err),
    }
}

fn run_menu(ui: &Ui, profile: &mut Profile) -> MenuResult<()> {
    let started_in = env::current_dir()?;
    loop {
        let flow = if Path::new(PROJECT_FILE).exists() {
            project_screen(ui, profile)?
        } else {
            start_screen(ui, profile)?
        };
        if flow == Flow::Exit {
            remind_how_to_return(&started_in)?;
            return Ok(());
        }
    }
}

// The shell stays where the user started, so a project opened or created below it
// is one `cd` away from where the next `sayukiclus` has to run.
fn remind_how_to_return(started_in: &Path) -> Result<()> {
    let here = env::current_dir()?;
    if let Ok(relative) = here.strip_prefix(started_in) {
        if !relative.as_os_str().is_empty() {
            println!(
                "To come back to this project, first type: cd {}",
                relative.display()
            );
        }
    }
    Ok(())
}

fn child_projects() -> Result<Vec<PathBuf>> {
    let mut projects = fs::read_dir(".")?
        .filter_map(|entry| entry.ok().map(|item| item.path()))
        .filter(|path| path.join(PROJECT_FILE).is_file())
        .collect::<Vec<_>>();
    projects.sort();
    Ok(projects)
}

// What a number on the start screen does. A list instead of offsets, because the
// screen mixes projects, molecules, and files of several structures.
enum Start<'a> {
    Open(&'a Path),
    New(&'a InputCandidate),
    Generate,
}

fn start_screen(ui: &Ui, profile: &mut Profile) -> MenuResult<Flow> {
    let projects = child_projects()?;
    let scan = coordinate_inputs_in(Path::new("."))?;
    let (molecules, ensembles): (Vec<InputCandidate>, Vec<InputCandidate>) = scan
        .candidates
        .into_iter()
        .partition(|item| item.frame_count == 1);
    let nothing_to_start = projects.is_empty() && molecules.is_empty() && ensembles.is_empty();

    println!();
    println!("SayukiClus  {}", env::current_dir()?.display());
    if nothing_to_start {
        println!("This folder has no molecule file yet.");
        println!("Upload a .gjf, .xyz, or .inp file here, then type sayukiclus again.");
    }
    for (file, reason) in &scan.unreadable {
        println!("Could not read: {}: {}", file, reason);
    }
    if nothing_to_start {
        return Ok(Flow::Exit);
    }

    let mut choices = Vec::new();
    if !projects.is_empty() {
        println!("Existing projects:");
        for path in &projects {
            choices.push(Start::Open(path));
            println!("  {:>2}) {}", choices.len(), path.display());
        }
    }
    if !molecules.is_empty() {
        println!("Start a project from a molecule:");
        for item in &molecules {
            choices.push(Start::New(item));
            println!(
                "  {:>2}) {} ({} atoms)",
                choices.len(),
                item.config_value,
                item.atom_count
            );
        }
    }
    if !ensembles.is_empty() {
        println!("Start a project from existing structures:");
        for item in &ensembles {
            choices.push(Start::New(item));
            println!(
                "  {:>2}) {} ({} structures, {} atoms each)",
                choices.len(),
                item.config_value,
                item.frame_count,
                item.atom_count
            );
        }
    }
    if !molecules.is_empty() {
        println!("Make more structures first:");
        choices.push(Start::Generate);
        println!("  {:>2}) Generate structures", choices.len());
    }
    println!("   0) Exit");

    let choice = ui.pick(0..=choices.len(), 1)?;
    if choice == 0 {
        return Ok(Flow::Exit);
    }
    match choices[choice - 1] {
        Start::Open(path) => env::set_current_dir(path)?,
        Start::New(item) => create_project(ui, profile, item)?,
        // A molecule with no rotatable bond is an answer to show, as in `perform`.
        Start::Generate => match generate_screen(ui, &molecules) {
            Err(MenuStop::Failed(err)) => println!("That did not work: {}", err),
            other => other?,
        },
    }
    Ok(Flow::Continue)
}

fn stage_label(stage: &str) -> &str {
    match stage {
        "crest" | "crest-xtb" => "CREST conformer sampling",
        "gaussian-optfreq" => "Gaussian optimization and frequencies",
        "orca-final-sp" => "ORCA high-level single points",
        "gaussian-thermo" => "Gaussian thermochemistry",
        "combine-free-energy" => "Combine free energies",
        "final-isostat" => "Final sorting and cleanup",
        other => other,
    }
}

fn stage_state(row: &ProjectStatusRow) -> String {
    let counts = row.counts.unwrap_or_default();
    match row.next.as_str() {
        "done" => "done".to_string(),
        "plan" | "submit" => "not started".to_string(),
        "wait" => format!("queued or running (job {})", row.job),
        "collect" if counts.active > 0 => format!("running {}/{}", counts.ok, counts.total),
        "collect" => "finished, not collected".to_string(),
        "retry" => format!(
            "done {}/{}, failed {}",
            counts.ok, counts.total, counts.failed
        ),
        _ => "needs a look".to_string(),
    }
}

fn print_project(
    project: &ProjectDefinition,
    files: &ProjectFiles,
    rows: &[ProjectStatusRow],
) -> Result<()> {
    let config = SayukiConfig::load(&project.path)?;
    let name = config
        .get_string_value("project", &["name"])?
        .unwrap_or_else(|| "SayukiClus".to_string());
    let molecule = config
        .get_string_value("project", &["default_input"])?
        .unwrap_or_default();
    let chemistry = load_chemistry(files)?;
    println!();
    println!(
        "{}  {}  charge {}  multiplicity {}  solvent {}",
        name, molecule, chemistry.charge, chemistry.multiplicity, chemistry.solvent
    );
    let mut levels = Vec::new();
    if let Some(sampling) = &chemistry.sampling {
        levels.push(format!("CREST at {} K", sampling.temperature));
    }
    if let Some(level) = &chemistry.gaussian {
        levels.push(format!("Gaussian {}", level.label()));
    }
    if let Some(level) = &chemistry.orca {
        levels.push(format!("ORCA {}", level.label()));
    }
    if !levels.is_empty() {
        println!("{}", levels.join(", "));
    }
    if files.has_queue_stages() {
        println!("{}", load_cluster(files)?.summary());
    }
    println!();
    for (index, row) in rows.iter().enumerate() {
        println!(
            "  {}. {}: {}",
            index + 1,
            stage_label(&row.stage),
            stage_state(row)
        );
    }
    Ok(())
}

// A chemistry stage started here stops when the SSH session does, so the menu says
// so before starting one.
fn runs_long_here(stage: &str, rows: &[ProjectStatusRow]) -> bool {
    rows.iter()
        .find(|row| row.stage == stage)
        .is_some_and(|row| row.computes)
}

fn print_next_step(plan: &ProjectPlan, rows: &[ProjectStatusRow]) {
    println!();
    for notice in rows.iter().filter_map(|row| row.notice.as_ref()) {
        println!("{}", notice);
    }
    match &plan.step {
        NextStep::RunHere { stage } => {
            println!("Next: run {}", stage_label(stage));
            if runs_long_here(stage, rows) {
                println!("This runs on this machine and stops if the terminal closes. To use a queue, choose a scheduler in Change settings first.");
            }
        }
        NextStep::Submit { stage } => println!("Next: submit to the queue: {}", stage_label(stage)),
        NextStep::Wait {
            stage,
            done,
            total,
            failed,
        } => {
            println!("{} is queued or running.", stage_label(stage));
            if *total > 0 {
                println!("Done {}/{}, failed {}", done, total, failed);
            }
            println!("You can exit now; the job keeps running. Type sayukiclus later to check.");
        }
        NextStep::Collect { stage } => println!(
            "The job has finished. Next: collect: {}",
            stage_label(stage)
        ),
        NextStep::Retry { stage, failed } => {
            println!("{} {} structure(s) failed.", stage_label(stage), failed)
        }
        NextStep::Inspect { stage, .. } => {
            println!("{} gave no result. Look at the log.", stage_label(stage))
        }
        NextStep::Finished => {
            println!("All steps are done.");
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Action {
    Refresh,
    RunHere(String),
    Submit(String),
    Collect(String),
    CollectWithoutFailed(String),
    Retry(String),
    ContinueFromLastGeometry(String),
    ShowFailed(String),
    ShowFrameLog(String),
    ShowStageLog(String),
    ShowStatus(String),
    Settings,
    Check,
}

fn step_actions(plan: &ProjectPlan, can_continue: bool) -> Vec<(String, Action)> {
    let mut actions = match &plan.step {
        NextStep::RunHere { stage } => {
            vec![("Run it".to_string(), Action::RunHere(stage.clone()))]
        }
        NextStep::Submit { stage } => {
            vec![("Submit it".to_string(), Action::Submit(stage.clone()))]
        }
        NextStep::Wait { stage, failed, .. } => {
            let mut actions = vec![("Refresh".to_string(), Action::Refresh)];
            if *failed > 0 {
                actions.push((
                    "Show failed structures".to_string(),
                    Action::ShowFailed(stage.clone()),
                ));
            }
            actions
        }
        NextStep::Collect { stage } => vec![(
            "Collect results".to_string(),
            Action::Collect(stage.clone()),
        )],
        NextStep::Retry { stage, .. } => vec![
            (
                "Rerun the failed structures".to_string(),
                Action::Retry(stage.clone()),
            ),
            (
                "Show failed structures".to_string(),
                Action::ShowFailed(stage.clone()),
            ),
            (
                "Show one structure's log".to_string(),
                Action::ShowFrameLog(stage.clone()),
            ),
            (
                "Continue with the structures that worked".to_string(),
                Action::CollectWithoutFailed(stage.clone()),
            ),
        ],
        NextStep::Inspect { stage, has_frames } => {
            if *has_frames {
                vec![(
                    "Show this step's status".to_string(),
                    Action::ShowStatus(stage.clone()),
                )]
            } else {
                vec![
                    (
                        "Show the log".to_string(),
                        Action::ShowStageLog(stage.clone()),
                    ),
                    ("Submit it again".to_string(), Action::Submit(stage.clone())),
                ]
            }
        }
        NextStep::Finished => vec![("Refresh".to_string(), Action::Refresh)],
    };
    if let Some(stage) = plan.failed_stage().filter(|_| can_continue) {
        actions.insert(
            0,
            (
                "Continue the failed structures from their last geometry".to_string(),
                Action::ContinueFromLastGeometry(stage.to_string()),
            ),
        );
    }
    if let Some((stage, failed)) = &plan.retryable {
        actions.push((
            format!("Rerun {} failed structure(s)", failed),
            Action::Retry(stage.clone()),
        ));
    }
    actions.push(("Change settings".to_string(), Action::Settings));
    actions.push(("Check the setup".to_string(), Action::Check));
    actions
}

fn project_screen(ui: &Ui, profile: &mut Profile) -> MenuResult<Flow> {
    let project = load_project(PROJECT_FILE)?;
    let files = ProjectFiles::discover(&project)?;
    let rows = project_status_rows(&project, true);
    let plan = plan_project(&rows);
    print_project(&project, &files, &rows)?;
    print_next_step(&plan, &rows);
    // Shown without being asked for: the reason is what decides the next choice here,
    // and most programs print it far from the end of their log.
    let failures = plan
        .failed_stage()
        .and_then(|stage| project.stage(stage).ok())
        .and_then(|stage| stage_failure_report(stage).ok());
    for line in failures.iter().flat_map(|report| &report.lines) {
        println!("{}", line);
    }
    if plan.step == NextStep::Finished {
        print_results(&project)?;
    }

    println!();
    let can_continue = failures.is_some_and(|report| report.can_continue);
    let actions = step_actions(&plan, can_continue);
    for (index, (label, _)) in actions.iter().enumerate() {
        println!("  {:>2}) {}", index + 1, label);
    }
    println!("   0) Exit");

    let choice = ui.pick(0..=actions.len(), 1)?;
    if choice == 0 {
        return Ok(Flow::Exit);
    }
    let action = actions[choice - 1].1.clone();
    println!();
    // A failed step is an answer to show, not a reason to drop out of the menu.
    match perform(ui, profile, &files, &rows, action) {
        Ok(()) => {}
        Err(MenuStop::Failed(err)) => {
            println!("That did not work: {}", err)
        }
        Err(stop) => return Err(stop),
    }
    Ok(Flow::Continue)
}

fn perform(
    ui: &Ui,
    profile: &mut Profile,
    files: &ProjectFiles,
    rows: &[ProjectStatusRow],
    action: Action,
) -> MenuResult<()> {
    match action {
        Action::Refresh => {}
        Action::RunHere(stage) => {
            if setup_blocks_stage(&stage)? {
                return Ok(());
            }
            cmd_go(&[stage])?;
        }
        Action::Submit(stage) => {
            if setup_blocks_stage(&stage)? {
                return Ok(());
            }
            cmd_submit(&[stage])?;
        }
        Action::Collect(stage) => cmd_collect(&[stage])?,
        Action::CollectWithoutFailed(stage) => cmd_collect(&[stage, "--allow-failed".to_string()])?,
        Action::Retry(stage) => cmd_retry(&[stage])?,
        Action::ContinueFromLastGeometry(stage) => {
            cmd_retry(&[stage, "--from-last-geometry".to_string()])?
        }
        Action::ShowFailed(stage) => cmd_failed(&[stage])?,
        Action::ShowStatus(stage) => cmd_status(&[stage])?,
        Action::ShowFrameLog(stage) => {
            let frame = ui.ask_value("Structure number", 1usize, |value| *value >= 1)?;
            cmd_log(&[stage, frame.to_string()])?;
        }
        Action::ShowStageLog(stage) => show_stage_log(&stage)?,
        Action::Settings => {
            let started = rows
                .iter()
                .any(|row| row.next != "plan" && row.next != "submit");
            settings_screen(ui, profile, files, started)?;
        }
        Action::Check => cmd_check(&["--warn-only".to_string()])?,
    }
    Ok(())
}

// Checks run before anything is queued, because a job that dies on a typo costs a
// day in the queue. Only failures for this stage or the whole project stop it: a
// missing ORCA should not stand in the way of the CREST step before it.
fn setup_blocks_stage(stage: &str) -> Result<bool> {
    let options = parse_doctor_args(&["--project".to_string(), PROJECT_FILE.to_string()])?;
    let mut report = run_doctor(&options);
    report
        .checks
        .extend(project_doctor_checks(Path::new(PROJECT_FILE), false));
    let stage_check = format!("stage:{}", stage);
    let failures = report
        .checks
        .iter()
        .filter(|check| check.status == CheckStatus::Fail)
        .filter(|check| check.name == stage_check || !check.name.starts_with("stage:"))
        .collect::<Vec<_>>();
    if failures.is_empty() {
        return Ok(false);
    }
    println!("A check failed, so this step has not started:");
    for check in failures {
        println!("  {}: {}", check.name, check.detail);
    }
    Ok(true)
}

fn newest_stage_log(root: &Path) -> Option<PathBuf> {
    fs::read_dir(root)
        .ok()?
        .filter_map(|entry| entry.ok().map(|item| item.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("stage") && name.ends_with(".out"))
        })
        .max_by_key(|path| {
            fs::metadata(path)
                .and_then(|item| item.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH)
        })
}

fn print_log_tail(path: &Path) {
    println!("Log: {}", path.display());
    let Ok(decoded) = sayuki_engine::text_file::read_user_text(path) else {
        println!("This file does not exist yet.");
        return;
    };
    let lines = decoded.text.lines().collect::<Vec<_>>();
    for line in &lines[lines.len().saturating_sub(LOG_TAIL_LINES)..] {
        println!("{}", line);
    }
}

fn show_stage_log(stage: &str) -> Result<()> {
    let project = load_project(PROJECT_FILE)?;
    let config = SayukiConfig::load(&project.stage(stage)?.config_path)?;
    let root = config
        .get_string_value("sample", &["work_dir", "workdir", "work_root"])?
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".sayukiclus").join(stage));
    if let Some(state) = read_scheduler_state(&root)? {
        if let Some(job) = state.job_id {
            println!("Job: {}", job);
        }
    }
    if let Some(path) = newest_stage_log(&root) {
        print_log_tail(&path);
    }
    print_log_tail(&root.join("sample.log"));
    Ok(())
}

fn print_results(project: &ProjectDefinition) -> Result<()> {
    let Some(stage) = project.stages.last() else {
        return Ok(());
    };
    let config = SayukiConfig::load(&stage.config_path)?;
    let html = config.get_string_value("isostat", &["html", "html_output"])?;
    let output = config.isostat_output()?;
    let here = env::current_dir()?;
    if let Some(path) = html.map(PathBuf::from).filter(|path| path.exists()) {
        println!(
            "Download this file and double-click it to see the results: {}",
            here.join(path).display()
        );
    } else if let Some(path) = &output {
        println!("Results: {}", here.join(path).display());
    }
    if let Some(warning) = output.and_then(|path| imaginary_warning(&path)) {
        println!("{}", warning);
    }
    Ok(())
}

// The last thing the menu says about a project, because the report's own note is one
// line in a file a user may only skim for the lowest G.
fn imaginary_warning(path: &Path) -> Option<String> {
    let frames = read_xyz(path, None).ok()?;
    let ranks = frames
        .iter()
        .enumerate()
        .filter(|(_, frame)| {
            frame
                .metadata
                .get("imag_freqs")
                .and_then(|value| value.parse::<usize>().ok())
                .is_some_and(|count| count > 0)
        })
        .map(|(index, _)| index + 1)
        .collect::<Vec<_>>();
    (!ranks.is_empty()).then(|| imaginary_frequency_warning(&format_frame_indices(&ranks)))
}
