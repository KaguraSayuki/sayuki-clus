use crate::cli::commands::doctor::parse_doctor_args;
use crate::cli::commands::production::{
    cmd_check, cmd_collect, cmd_failed, cmd_go, cmd_log, cmd_retry, cmd_status, cmd_submit,
};
use crate::cli::commands::stage::{project_status_rows, ProjectStatusRow};
use crate::cli::help::print_menu_help;
use crate::cli::input_resolver::{coordinate_inputs_in, InputCandidate};
use crate::cli::project_doctor::project_doctor_checks;
use sayuki_clus::config::SayukiConfig;
use sayuki_clus::doctor::{run_doctor, CheckStatus};
use sayuki_clus::project::{load_project, ProjectDefinition};
use sayuki_clus::run::read_scheduler_state;
use sayuki_clus::{Result, SayukiError};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

mod job_script;
mod next;
mod profile;
mod settings;
mod setup;
mod ui;

use next::{plan_project, NextStep, ProjectPlan};
use profile::Profile;
use settings::{load_chemistry, load_cluster, ProjectFiles};
use setup::{create_project, settings_screen};
use ui::{Choice, Lang, MenuResult, MenuStop, Ui};

// The guided entry point: `sayukiclus` alone, in a terminal, for people who should
// not need to learn the commands or the task files. It is a front end and owns no
// behaviour of its own. Every action calls the production command a user could type,
// every value lands in the task files `sayukiclus check` reads, and project state
// comes from the rows `status` prints, so the menu cannot drift from the CLI. All the
// text is here in both languages because this is the one surface written for them;
// the commands it calls keep their stable English output.
pub(super) const PROJECT_FILE: &str = "sayuki.project.toml";

// How much of a log to show in the terminal before pointing at the file.
const LOG_TAIL_LINES: usize = 30;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Flow {
    Continue,
    Exit,
}

pub(crate) fn cmd_menu(args: &[String]) -> Result<()> {
    let mut requested_lang = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_menu_help();
                return Ok(());
            }
            "--lang" => {
                index += 1;
                let raw = args
                    .get(index)
                    .ok_or_else(|| SayukiError::new("--lang expects zh or en"))?;
                requested_lang = Some(
                    Lang::parse(raw).ok_or_else(|| SayukiError::new("--lang expects zh or en"))?,
                );
            }
            other => return Err(SayukiError::new(format!("unknown menu option: {}", other))),
        }
        index += 1;
    }
    let mut profile = Profile::load();
    let lang = requested_lang.or(profile.language).unwrap_or(Lang::Zh);
    let mut ui = Ui { lang };
    match run_menu(&mut ui, &mut profile) {
        Ok(()) | Err(MenuStop::InputClosed) => Ok(()),
        Err(MenuStop::Failed(err)) => Err(err),
    }
}

fn run_menu(ui: &mut Ui, profile: &mut Profile) -> MenuResult<()> {
    let started_in = env::current_dir()?;
    loop {
        let flow = if Path::new(PROJECT_FILE).exists() {
            project_screen(ui, profile)?
        } else {
            start_screen(ui, profile)?
        };
        if flow == Flow::Exit {
            remind_how_to_return(ui, &started_in)?;
            return Ok(());
        }
    }
}

// The shell stays where the user started, so a project opened or created below it
// is one `cd` away from where the next `sayukiclus` has to run.
fn remind_how_to_return(ui: &Ui, started_in: &Path) -> Result<()> {
    let here = env::current_dir()?;
    if let Ok(relative) = here.strip_prefix(started_in) {
        if !relative.as_os_str().is_empty() {
            println!(
                "{} cd {}",
                ui.t(
                    "下次回到这个项目，请先输入：",
                    "To come back to this project, first type:"
                ),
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

fn switch_language(ui: &mut Ui, profile: &mut Profile) {
    ui.lang = match ui.lang {
        Lang::Zh => Lang::En,
        Lang::En => Lang::Zh,
    };
    profile.save_language(ui.lang);
}

// "e" stays in ASCII in both languages, for the terminal that cannot show Chinese.
fn print_language_switch(ui: &Ui) {
    println!("   e) {}", ui.t("English", "中文"));
}

fn start_screen(ui: &mut Ui, profile: &mut Profile) -> MenuResult<Flow> {
    let projects = child_projects()?;
    let scan = coordinate_inputs_in(Path::new("."))?;
    let (molecules, ensembles): (Vec<InputCandidate>, Vec<InputCandidate>) = scan
        .candidates
        .into_iter()
        .partition(|item| item.frame_count == 1);

    println!();
    println!("SayukiClus  {}", env::current_dir()?.display());
    if projects.is_empty() && molecules.is_empty() {
        ui.say(
            "这个文件夹里还没有分子文件。",
            "This folder has no molecule file yet.",
        );
        ui.say(
            "请用 Xftp 把 .gjf、.xyz 或 .inp 文件上传到这里，然后再输入 sayukiclus。",
            "Upload a .gjf, .xyz, or .inp file here, then type sayukiclus again.",
        );
    }
    for item in &ensembles {
        println!(
            "{} {} ({} {})",
            ui.t(
                "暂不支持从菜单处理多结构文件：",
                "The menu cannot start from a multi-structure file yet:"
            ),
            item.config_value,
            item.frame_count,
            ui.t("个结构", "structures")
        );
    }
    for (file, reason) in &scan.unreadable {
        println!(
            "{} {}: {}",
            ui.t("无法读取：", "Could not read:"),
            file,
            reason
        );
    }
    if projects.is_empty() && molecules.is_empty() {
        return Ok(Flow::Exit);
    }

    let mut number = 0;
    if !projects.is_empty() {
        ui.say("已有项目：", "Existing projects:");
        for path in &projects {
            number += 1;
            println!("  {:>2}) {}", number, path.display());
        }
    }
    if !molecules.is_empty() {
        ui.say("用这个分子新建项目：", "Start a project from a molecule:");
        for item in &molecules {
            number += 1;
            println!(
                "  {:>2}) {} ({} {})",
                number,
                item.config_value,
                item.atom_count,
                ui.t("个原子", "atoms")
            );
        }
    }
    println!("   0) {}", ui.t("退出", "Exit"));
    print_language_switch(ui);

    let choice = match ui.pick_or_switch(0..=number, 1, true)? {
        Choice::SwitchLanguage => {
            switch_language(ui, profile);
            return Ok(Flow::Continue);
        }
        Choice::Number(0) => return Ok(Flow::Exit),
        Choice::Number(choice) => choice - 1,
    };
    if let Some(path) = projects.get(choice) {
        env::set_current_dir(path)?;
    } else {
        create_project(ui, profile, &molecules[choice - projects.len()])?;
    }
    Ok(Flow::Continue)
}

fn stage_label<'a>(ui: &Ui, stage: &'a str) -> &'a str {
    match stage {
        "crest" | "crest-xtb" => ui.t("CREST 构象采样", "CREST conformer sampling"),
        "gaussian-optfreq" => ui.t(
            "Gaussian 优化和频率",
            "Gaussian optimization and frequencies",
        ),
        "orca-final-sp" => ui.t("ORCA 高精度单点", "ORCA high-level single points"),
        "gaussian-thermo" => ui.t("Gaussian 热化学校正", "Gaussian thermochemistry"),
        "combine-free-energy" => ui.t("合并自由能", "Combine free energies"),
        "final-isostat" => ui.t("最终去重和排序", "Final sorting and cleanup"),
        other => other,
    }
}

fn stage_state(ui: &Ui, row: &ProjectStatusRow) -> String {
    let counts = row.counts.unwrap_or_default();
    match row.next.as_str() {
        "done" => ui.t("完成", "done").to_string(),
        "plan" | "submit" => ui.t("未开始", "not started").to_string(),
        "wait" => format!(
            "{} ({} {})",
            ui.t("排队或运行中", "queued or running"),
            ui.t("作业", "job"),
            row.job
        ),
        "collect" if counts.active > 0 => format!(
            "{} {}/{}",
            ui.t("运行中", "running"),
            counts.ok,
            counts.total
        ),
        "collect" => ui
            .t("已跑完，待收集", "finished, not collected")
            .to_string(),
        "retry" => format!(
            "{} {}/{}, {} {}",
            ui.t("完成", "done"),
            counts.ok,
            counts.total,
            ui.t("失败", "failed"),
            counts.failed
        ),
        _ => ui.t("需要查看", "needs a look").to_string(),
    }
}

fn print_project(
    ui: &Ui,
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
    let chemistry = load_chemistry(files, ui.lang)?;
    println!();
    println!(
        "{}  {}  {} {}  {} {}  {} {}",
        name,
        molecule,
        ui.t("电荷", "charge"),
        chemistry.charge,
        ui.t("自旋多重度", "multiplicity"),
        chemistry.multiplicity,
        ui.t("溶剂", "solvent"),
        chemistry.solvent
    );
    if files.has_queue_stages() {
        println!("{}", load_cluster(files)?.summary(ui));
    }
    println!();
    for (index, row) in rows.iter().enumerate() {
        println!(
            "  {}. {}: {}",
            index + 1,
            stage_label(ui, &row.stage),
            stage_state(ui, row)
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

fn print_next_step(ui: &Ui, plan: &ProjectPlan, rows: &[ProjectStatusRow]) {
    println!();
    for notice in rows.iter().filter_map(|row| row.notice.as_ref()) {
        println!("{}", notice);
    }
    match &plan.step {
        NextStep::RunHere { stage } => {
            println!(
                "{} {}",
                ui.t("下一步：运行", "Next: run"),
                stage_label(ui, stage)
            );
            if runs_long_here(stage, rows) {
                ui.say(
                    "这一步在当前机器上运行，关闭终端会中断。要提交到队列，先在“修改设置”里选择调度系统。",
                    "This runs on this machine and stops if the terminal closes. To use a queue, choose a scheduler in Change settings first.",
                );
            }
        }
        NextStep::Submit { stage } => println!(
            "{} {}",
            ui.t("下一步：提交到队列：", "Next: submit to the queue:"),
            stage_label(ui, stage)
        ),
        NextStep::Wait {
            stage,
            done,
            total,
            failed,
        } => {
            println!(
                "{} {}",
                stage_label(ui, stage),
                ui.t("正在排队或运行。", "is queued or running.")
            );
            if *total > 0 {
                println!(
                    "{} {}/{}, {} {}",
                    ui.t("已完成", "Done"),
                    done,
                    total,
                    ui.t("失败", "failed"),
                    failed
                );
            }
            ui.say(
                "现在可以退出，作业不受影响。之后再输入 sayukiclus 查看。",
                "You can exit now; the job keeps running. Type sayukiclus later to check.",
            );
        }
        NextStep::Collect { stage } => println!(
            "{} {}",
            ui.t(
                "作业已跑完，下一步：收集结果：",
                "The job has finished. Next: collect:"
            ),
            stage_label(ui, stage)
        ),
        NextStep::Retry { stage, failed } => println!(
            "{} {} {}",
            stage_label(ui, stage),
            failed,
            ui.t("个结构失败。", "structure(s) failed.")
        ),
        NextStep::Inspect { stage, .. } => println!(
            "{} {}",
            stage_label(ui, stage),
            ui.t(
                "没有得到结果，请查看日志。",
                "gave no result. Look at the log."
            )
        ),
        NextStep::Finished => {
            ui.say("全部完成。", "All steps are done.");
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
    ShowFailed(String),
    ShowFrameLog(String),
    ShowStageLog(String),
    ShowStatus(String),
    Settings,
    Check,
}

fn step_actions(ui: &Ui, plan: &ProjectPlan) -> Vec<(String, Action)> {
    let text = |zh: &str, en: &str| ui.t(zh, en).to_string();
    let mut actions = match &plan.step {
        NextStep::RunHere { stage } => {
            vec![(text("开始运行", "Run it"), Action::RunHere(stage.clone()))]
        }
        NextStep::Submit { stage } => vec![(
            text("提交到队列", "Submit it"),
            Action::Submit(stage.clone()),
        )],
        NextStep::Wait { stage, failed, .. } => {
            let mut actions = vec![(text("刷新进度", "Refresh"), Action::Refresh)];
            if *failed > 0 {
                actions.push((
                    text("查看失败的结构", "Show failed structures"),
                    Action::ShowFailed(stage.clone()),
                ));
            }
            actions
        }
        NextStep::Collect { stage } => vec![(
            text("收集结果", "Collect results"),
            Action::Collect(stage.clone()),
        )],
        NextStep::Retry { stage, .. } => vec![
            (
                text("重新计算失败的结构", "Rerun the failed structures"),
                Action::Retry(stage.clone()),
            ),
            (
                text("查看失败的结构", "Show failed structures"),
                Action::ShowFailed(stage.clone()),
            ),
            (
                text("查看某个结构的日志", "Show one structure's log"),
                Action::ShowFrameLog(stage.clone()),
            ),
            (
                text(
                    "不再重算，用成功的结构继续",
                    "Continue with the structures that worked",
                ),
                Action::CollectWithoutFailed(stage.clone()),
            ),
        ],
        NextStep::Inspect { stage, has_frames } => {
            if *has_frames {
                vec![(
                    text("查看这一步的状态", "Show this step's status"),
                    Action::ShowStatus(stage.clone()),
                )]
            } else {
                vec![
                    (
                        text("查看日志", "Show the log"),
                        Action::ShowStageLog(stage.clone()),
                    ),
                    (
                        text("重新提交", "Submit it again"),
                        Action::Submit(stage.clone()),
                    ),
                ]
            }
        }
        NextStep::Finished => vec![(text("刷新", "Refresh"), Action::Refresh)],
    };
    if let Some((stage, failed)) = &plan.retryable {
        actions.push((
            format!(
                "{} {} {}",
                ui.t("重新计算", "Rerun"),
                failed,
                ui.t("个失败的结构", "failed structure(s)")
            ),
            Action::Retry(stage.clone()),
        ));
    }
    actions.push((text("修改设置", "Change settings"), Action::Settings));
    actions.push((text("检查环境", "Check the setup"), Action::Check));
    actions
}

fn project_screen(ui: &mut Ui, profile: &mut Profile) -> MenuResult<Flow> {
    let project = load_project(PROJECT_FILE)?;
    let files = ProjectFiles::discover(&project)?;
    let rows = project_status_rows(&project, true);
    let plan = plan_project(&rows);
    print_project(ui, &project, &files, &rows)?;
    print_next_step(ui, &plan, &rows);
    if plan.step == NextStep::Finished {
        print_results(ui, &project)?;
    }

    println!();
    let actions = step_actions(ui, &plan);
    for (index, (label, _)) in actions.iter().enumerate() {
        println!("  {:>2}) {}", index + 1, label);
    }
    println!("   0) {}", ui.t("退出", "Exit"));
    print_language_switch(ui);

    let action = match ui.pick_or_switch(0..=actions.len(), 1, true)? {
        Choice::SwitchLanguage => {
            switch_language(ui, profile);
            return Ok(Flow::Continue);
        }
        Choice::Number(0) => return Ok(Flow::Exit),
        Choice::Number(choice) => actions[choice - 1].1.clone(),
    };
    println!();
    // A failed step is an answer to show, not a reason to drop out of the menu.
    match perform(ui, profile, &files, &rows, action) {
        Ok(()) => {}
        Err(MenuStop::Failed(err)) => {
            println!("{} {}", ui.t("这一步没有成功：", "That did not work:"), err)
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
            if setup_blocks_stage(ui, &stage)? {
                return Ok(());
            }
            cmd_go(&[stage])?;
        }
        Action::Submit(stage) => {
            if setup_blocks_stage(ui, &stage)? {
                return Ok(());
            }
            cmd_submit(&[stage])?;
        }
        Action::Collect(stage) => cmd_collect(&[stage])?,
        Action::CollectWithoutFailed(stage) => cmd_collect(&[stage, "--allow-failed".to_string()])?,
        Action::Retry(stage) => cmd_retry(&[stage])?,
        Action::ShowFailed(stage) => cmd_failed(&[stage])?,
        Action::ShowStatus(stage) => cmd_status(&[stage])?,
        Action::ShowFrameLog(stage) => {
            let frame = ui.ask_value(ui.t("结构编号", "Structure number"), 1usize, |value| {
                *value >= 1
            })?;
            cmd_log(&[stage, frame.to_string()])?;
        }
        Action::ShowStageLog(stage) => show_stage_log(ui, &stage)?,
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
fn setup_blocks_stage(ui: &Ui, stage: &str) -> Result<bool> {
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
    ui.say(
        "检查没有通过，这一步还没有开始：",
        "A check failed, so this step has not started:",
    );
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

fn print_log_tail(ui: &Ui, path: &Path) {
    println!("{} {}", ui.t("日志：", "Log:"), path.display());
    let Ok(decoded) = sayuki_clus::text_file::read_user_text(path) else {
        ui.say("这个文件还不存在。", "This file does not exist yet.");
        return;
    };
    let lines = decoded.text.lines().collect::<Vec<_>>();
    for line in &lines[lines.len().saturating_sub(LOG_TAIL_LINES)..] {
        println!("{}", line);
    }
}

fn show_stage_log(ui: &Ui, stage: &str) -> Result<()> {
    let project = load_project(PROJECT_FILE)?;
    let config = SayukiConfig::load(&project.stage(stage)?.config_path)?;
    let root = config
        .get_string_value("sample", &["work_dir", "workdir", "work_root"])?
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".sayukiclus").join(stage));
    if let Some(state) = read_scheduler_state(&root)? {
        if let Some(job) = state.job_id {
            println!("{} {}", ui.t("作业：", "Job:"), job);
        }
    }
    if let Some(path) = newest_stage_log(&root) {
        print_log_tail(ui, &path);
    }
    print_log_tail(ui, &root.join("sample.log"));
    Ok(())
}

fn print_results(ui: &Ui, project: &ProjectDefinition) -> Result<()> {
    let Some(stage) = project.stages.last() else {
        return Ok(());
    };
    let config = SayukiConfig::load(&stage.config_path)?;
    let html = config.get_string_value("isostat", &["html", "html_output"])?;
    let output = config.isostat_output()?;
    let here = env::current_dir()?;
    if let Some(path) = html.map(PathBuf::from).filter(|path| path.exists()) {
        println!(
            "{} {}",
            ui.t(
                "用 Xftp 下载这个文件，双击打开查看结果：",
                "Download this file and double-click it to see the results:"
            ),
            here.join(path).display()
        );
    } else if let Some(path) = output {
        println!(
            "{} {}",
            ui.t("结果文件：", "Results:"),
            here.join(path).display()
        );
    }
    Ok(())
}
