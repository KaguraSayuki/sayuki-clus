//! `site init`'s probe (docs/v1-overhaul.zh.md, section 6.3): one small job, run with
//! the user's own permissions, that finds out on a compute node whether the site
//! settings work. Nothing in it needs root, and a site that lacks a feature only
//! loses that feature.
//!
//! What it checks, and what each finding means for a job:
//!
//! - Each program: its `[programs.X] load` lines, whether its command is then on
//!   PATH, and one short calculation at the cheapest level that still writes the
//!   program's normal output (Gaussian HF/3-21G, ORCA HF-3c, xTB GFN2; CREST only
//!   runs `--version`, because its shortest real run takes minutes). The calculation
//!   gets the site's cores and memory, so `%NProcShared` and ORCA's `mpirun` meet the
//!   real core count, and the molecule is dopamine (22 atoms) unless `--molecule`
//!   names the user's own: a wrong MPI build has passed a water test and failed on a
//!   real molecule (Plan.md, M0 notes). Its log is judged by `sayuki_core::evidence`,
//!   as a job's would be.
//! - When the command is not found, every directory on the way to it, or to each
//!   directory the load lines put on PATH, is tested with `test -x`, which is the
//!   kernel's answer for this user, groups and ACLs included. The first closed one is
//!   named with its owner, who can open it with `chmod`.
//! - `sayukiclus` itself on the compute node, which each step's wrap-up job runs.
//!   When it cannot run there, wrap-up jobs fail and `status` or `go` wraps steps up
//!   instead (`executor::settle`).
//! - Job dependencies: a second job, shaped like a wrap-up job
//!   (`scheduler::wrapup_header`), waits for the probe with `afterany`. A scheduler
//!   that refuses it gives the same fallback `scheduler::submit` already takes.
//! - Mail: the probe job and the dependency job ask for mail as `[scheduler] notify`
//!   says, as each step's wrap-up job does, and Slurm's `MailProg` is read with
//!   `scontrol show config`. Whether mail arrives shows only in the user's inbox, so
//!   the report names the jobs to look for and stays a warning.
//! - Submission from a compute node, which only `advance = "auto"` needs:
//!   `sbatch --test-only` (Slurm), or a held `qsub` deleted at once (PBS). `job
//!   check` reads this finding through `node_can_submit`.
//!
//! Without a scheduler the probe script runs here, in the foreground, and only the
//! programs are checked.
//!
//! Each probe is a directory `probe/<n>/` in the user's SayukiClus directory
//! (`site::user_dir`), which compute nodes must see, as they must see a job's. The
//! job only writes plain files there: what was found, exit codes, and times from
//! `date +%s`. `site probe` reads and judges them on the login node, so the scripts
//! stay short enough for a person to read, and `probe.json` records what was
//! submitted.

use super::check::CheckReport;
use super::executor::{DEFAULT_CORES, DEFAULT_MEMORY_GB};
use super::method::{keywords_template, Fill, Method};
use super::program::{prepare, read_structures, Calculation, LOG_FILE};
use super::scheduler::{
    header, label, mail_setting, queue_state, quote, submit_program, submit_script, wrapup_header,
    Header, Mail, Queue,
};
use super::site::{user_dir, SchedulerKind, Site};
use crate::doctor::{stage_program_ready, CheckStatus};
use crate::safe_write::atomic_write;
use crate::text_file::read_user_text;
use sayuki_core::coordinates::atomic_number;
use sayuki_core::evidence::{Evidence, Program, Task, Verdict};
use sayuki_core::xyz::{parse_xyz, Atom};
use sayuki_core::{Result, SayukiError};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const PROBE_DIR: &str = "probe";
const RECORD_FILE: &str = "probe.json";
const PROBE_SCRIPT: &str = "probe.sh";
const PROBE_OUTPUT: &str = "probe.out";
const DEPENDENCY_SCRIPT: &str = "dependency.sh";
const DEPENDENCY_OUTPUT: &str = "dependency.out";
const CHECK_SCRIPT: &str = "check.sh";
// Four short calculations fit in minutes even on a slow node; a short limit also
// lets a backfilling queue start the probe sooner.
const PROBE_WALLTIME: &str = "00:30:00";
const PROGRAMS: [Program; 4] = [
    Program::Gaussian,
    Program::Orca,
    Program::Xtb,
    Program::Crest,
];

// Dopamine from docs/usability/materials/T1, preoptimized with GFN2-xTB: a public
// molecule with enough atoms to give every core of a node work.
const DOPAMINE: &str = "22
dopamine
C    1.42482954   -0.03282934   -0.01333251
C    0.71804452    1.16463678   -0.02249117
C   -0.66583798    1.19331140   -0.01233426
C   -1.37794514   -0.01624192    0.01111266
C   -0.67323764   -1.20785166    0.02221727
C    0.71222262   -1.21942594    0.01185921
C    2.92490151   -0.02375884    0.01859294
C    3.43785678    0.10061396    1.45866453
N    4.88650729    0.22256309    1.45643227
H    3.31668828    0.81720364   -0.55479611
H    3.06767604   -0.75859642    2.04446596
H    3.31475050   -0.94580376   -0.41749767
H    3.02993111    1.00954178    1.90999624
H    5.23473457    0.33305987    2.40240369
H    5.30752711   -0.61533298    1.06777814
H    1.26026816    2.10130829   -0.04250509
O   -1.36864687    2.35825765   -0.02518458
H   -0.75498670    3.10223200   -0.04555185
O   -2.73863264    0.03028548    0.01970578
H   -3.08948987   -0.86800484    0.03249684
H   -1.22070893   -2.14119486    0.03835824
H    1.23491175   -2.16404640    0.01900046
";

/// What one probe asked for, written before anything runs.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProbeRecord {
    scheduler: SchedulerKind,
    cores: u32,
    memory_gb: u32,
    /// Such as "dopamine (22 atoms)".
    molecule: String,
    /// Programs that `site.toml` sets up, which must work. The others are tried
    /// too, but only matter to a step that uses them.
    configured: Vec<Program>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    probe_job: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dependency_job: Option<String>,
    /// What the scheduler said when it refused the job that waits for the probe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dependency_refused: Option<String>,
    /// `[scheduler] notify` when it asks for mail: `mail` or an address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mail: Option<String>,
    /// Slurm's `MailProg`, when `scontrol show config` could be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mail_program: Option<String>,
}

fn level(program: Program) -> &'static str {
    match program {
        Program::Gaussian => "HF/3-21G",
        Program::Orca => "HF-3c",
        Program::Xtb => "GFN2-xTB",
        Program::Crest => "--version",
    }
}

/// The scheduler whose submit command is here: `sbatch` first, then `qsub`.
pub fn scheduler_here() -> SchedulerKind {
    if stage_program_ready("sbatch") {
        SchedulerKind::Slurm
    } else if stage_program_ready("qsub") {
        SchedulerKind::Pbs
    } else {
        SchedulerKind::Local
    }
}

struct Molecule {
    name: String,
    atoms: Vec<Atom>,
    charge: i32,
    multiplicity: i32,
}

// A file that does not state charge and multiplicity is taken as neutral, and as a
// singlet or doublet by its electron count, which is all a single point needs.
fn molecule(path: Option<&Path>) -> Result<Molecule> {
    let (name, frames) = match path {
        None => (
            "dopamine".to_string(),
            parse_xyz(DOPAMINE, "dopamine", None)?,
        ),
        Some(path) => {
            let text = read_user_text(path)
                .map_err(|error| {
                    SayukiError::new(format!("failed to read {}: {error}", path.display()))
                })?
                .text;
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            (name, read_structures(path, &text)?)
        }
    };
    let frame = frames
        .into_iter()
        .next()
        .ok_or_else(|| SayukiError::new(format!("{name} holds no structure")))?;
    let charge = frame.charge.unwrap_or(0);
    let multiplicity = match frame.multiplicity {
        Some(multiplicity) => multiplicity,
        None => {
            let mut electrons = -i64::from(charge);
            for atom in &frame.atoms {
                electrons += atomic_number(&atom.symbol).ok_or_else(|| {
                    SayukiError::new(format!("{name}: unknown element {}", atom.symbol))
                })? as i64;
            }
            if electrons % 2 == 0 {
                1
            } else {
                2
            }
        }
    };
    Ok(Molecule {
        name: format!("{name} ({} atoms)", frame.atoms.len()),
        atoms: frame.atoms,
        charge,
        multiplicity,
    })
}

// Prints the first directory on the way to $1 that this user cannot enter, or
// that does not exist, and a file at the end that cannot be run. Fields are
// separated by tabs, because paths may hold spaces.
const WALK: &str = r#"walk() (
  # The caller splits PATH on colons; use normal field splitting inside this walk.
  IFS=" "
  rest=${1#/}
  dir=
  while [ -n "$rest" ]; do
    case $rest in
      */*) part=${rest%%/*}; rest=${rest#*/} ;;
      *) part=$rest; rest= ;;
    esac
    [ -n "$part" ] || continue
    dir=$dir/$part
    if [ ! -e "$dir" ]; then printf 'missing\t%s\n' "$dir"; return; fi
    if [ -d "$dir" ] && [ ! -x "$dir" ]; then
      # POSIX access selects owner, group, or other bits in that order.
      set -- $(ls -nd "$dir" | awk '{print $3, $4}')
      class=o
      if [ "$1" = "$(id -u)" ]; then class=u
      else case " $(id -G) " in *" $2 "*) class=g ;; esac; fi
      printf 'blocked\t%s\t%s\t%s\n' "$dir" "$(ls -ld "$dir" 2>&1)" "$class"
      return
    fi
  done
  if [ -f "$dir" ] && [ ! -x "$dir" ]; then printf 'notexec\t%s\t%s\n' "$dir" "$(ls -ld "$dir" 2>&1)"; fi
)
"#;

// One program's check: its load lines, the lookup, the directory walk, then the
// calculation. Each step writes a file the report reads; a program that is not
// found ends the script before anything starts.
fn check_script(site: &Site, program: Program, run: &str) -> String {
    let command = site.command(program);
    let word = command.split_whitespace().next().unwrap_or("").to_string();
    let load = site.program(program).load.unwrap_or_default();
    let mut out = format!(
        "#!/bin/sh\n# SayukiClus site probe for {}: load it as site.toml says, look it up,\n# test each directory on the way to it, then run one short calculation.\ncd \"$(dirname \"$0\")\" || exit 1\nbefore=$PATH\n{{ :\n{}\n}} > load.out 2>&1\nprintf '%s\\n' \"$PATH\" > path\nfound=$(command -v {word} 2>/dev/null)\nprintf '%s\\n' \"$found\" > where\n",
        program.label(),
        load.trim_end()
    );
    out.push_str(WALK);
    out.push_str(
        "if [ -n \"$found\" ]; then\n  case $found in /*) walk \"$found\" ;; esac\nelse\n  old_ifs=$IFS\n  IFS=:\n  for entry in $PATH; do\n    case \":$before:\" in\n      *\":$entry:\"*) ;;\n      *) [ -z \"$entry\" ] || { printf 'added\\t%s\\n' \"$entry\"; walk \"$entry\"; } ;;\n    esac\n  done\n  IFS=$old_ifs\nfi > access\n",
    );
    // CREST 2 runs xtb for every calculation; CREST 3 carries its own.
    if program == Program::Crest {
        out.push_str("command -v xtb > xtb-where 2>/dev/null\n");
    }
    out.push_str(&format!(
        "[ -n \"$found\" ] || exit 0\ndate +%s > started\n{run}\necho $? > exit_code\ndate +%s > ended\n"
    ));
    out
}

fn calculation(
    site: &Site,
    program: Program,
    workdir: &Path,
    molecule: &Molecule,
    cores: u32,
    memory_gb: u32,
) -> Result<String> {
    let command = site.command(program);
    if program == Program::Crest {
        return Ok(format!("{command} --version > {LOG_FILE} 2>&1"));
    }
    let method = match program {
        Program::Xtb => Method::Level("gfn2".to_string()),
        _ => Method::Template {
            text: keywords_template(program, Task::Sp, level(program), None),
            origin: level(program).to_string(),
        },
    };
    prepare(
        &Calculation {
            program,
            task: Task::Sp,
            method: &method,
            fill: Fill {
                charge: molecule.charge,
                multiplicity: molecule.multiplicity,
                atoms: &molecule.atoms,
                solvent: None,
                cores,
                memory_gb,
                title: "SayukiClus site probe",
            },
            command: &command,
            options: &[],
        },
        workdir,
    )
}

fn next_dir(root: &Path) -> PathBuf {
    (1..)
        .map(|number| root.join(number.to_string()))
        .find(|dir| !dir.exists())
        .expect("a free directory name")
}

fn probe_root() -> Result<PathBuf> {
    user_dir().map(|dir| dir.join(PROBE_DIR)).ok_or_else(|| {
        SayukiError::new(
            "cannot find the home directory; set SAYUKICLUS_HOME to a directory of your own",
        )
    })
}

// The node half of the submission test, written into the probe job.
fn submit_test(kind: SchedulerKind, queue: Option<&str>, account: Option<&str>) -> String {
    let program = submit_program(kind).unwrap_or("sbatch");
    let mut out = format!(
        "submit=$(command -v {program} 2>/dev/null)\nprintf '%s\\n' \"$submit\" > submit.where\nif [ -n \"$submit\" ]; then\n"
    );
    match kind {
        SchedulerKind::Pbs => {
            let mut options = String::from(" -h -N sayuki-test -l walltime=00:01:00");
            if let Some(queue) = queue {
                options.push_str(&format!(" -q {}", quote(queue)));
            }
            if let Some(account) = account {
                options.push_str(&format!(" -A {}", quote(account)));
            }
            out.push_str(&format!(
                "  held=$(echo true | qsub{options} 2> submit.out)\n  code=$?\n  printf '%s\\n' \"$held\" >> submit.out\n  if [ \"$code\" -eq 0 ] && [ -n \"$held\" ]; then qdel \"$held\" >> submit.out 2>&1; fi\n  echo \"$code\" > submit.exit\n"
            ));
        }
        _ => {
            let mut options = String::from(" --test-only --wrap=true");
            if let Some(queue) = queue {
                options.push_str(&format!(" --partition={}", quote(queue)));
            }
            if let Some(account) = account {
                options.push_str(&format!(" --account={}", quote(account)));
            }
            out.push_str(&format!(
                "  sbatch{options} > submit.out 2>&1\n  echo $? > submit.exit\n"
            ));
        }
    }
    out.push_str("fi\n");
    out
}

// `scontrol show config` prints `MailProg = /bin/mail`; `(null)` means none.
fn slurm_mail_program() -> Option<String> {
    let output = Command::new("scontrol")
        .args(["show", "config"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == "MailProg").then(|| value.trim().to_string())
        })
}

/// Writes a probe for the combined site settings and starts it: submitted under
/// Slurm or PBS, or run here at once without a scheduler. Returns what to tell
/// the person: where the jobs went, or without a scheduler the whole report.
pub fn start(site: &Site, molecule_path: Option<&Path>) -> Result<String> {
    let scheduler = site.scheduler();
    let kind = scheduler.kind.unwrap_or_default();
    let mail = mail_setting(scheduler.notify.as_deref()).map_err(SayukiError::new)?;
    let molecule = molecule(molecule_path)?;
    let cores = scheduler.cores.unwrap_or(DEFAULT_CORES).max(1);
    let memory_gb = scheduler.memory_gb.unwrap_or(DEFAULT_MEMORY_GB).max(1);
    let root = probe_root()?;
    fs::create_dir_all(&root)?;
    let dir = next_dir(&fs::canonicalize(&root)?);
    fs::create_dir_all(&dir)?;

    let mut configured = Vec::new();
    for program in PROGRAMS {
        let section = site.program(program);
        if section.load.is_some() || section.command.is_some() {
            configured.push(program);
        }
        let workdir = dir.join(program.name());
        fs::create_dir_all(&workdir)?;
        let run = calculation(site, program, &workdir, &molecule, cores, memory_gb)?;
        fs::write(
            workdir.join(CHECK_SCRIPT),
            check_script(site, program, &run),
        )?;
    }

    let bin = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|error| SayukiError::new(format!("cannot find this sayukiclus: {error}")))?;
    let mut script = match kind {
        SchedulerKind::Local => String::from("#!/bin/sh\n"),
        _ => header(&Header {
            kind,
            name: "sayuki-probe",
            tasks: 1,
            throttle: None,
            cores,
            // Task slots for ORCA's mpirun; threads of Gaussian and xTB fit in them.
            mpi_slots: true,
            memory_gb,
            walltime: Some(PROBE_WALLTIME),
            queue: scheduler.queue.as_deref(),
            account: scheduler.account.as_deref(),
            output: Some(dir.join(PROBE_OUTPUT).display().to_string()),
            mail: &mail,
        }),
    };
    script.push_str(&format!(
        "cd {} || exit 1\ndate +%s > probe.start\nuname -n > node 2>/dev/null\n{} --version > sayukiclus.out 2>&1\necho $? > sayukiclus.exit\n",
        quote(&dir.to_string_lossy()),
        quote(&bin.to_string_lossy())
    ));
    for program in PROGRAMS {
        script.push_str(&format!("sh {}/{CHECK_SCRIPT}\n", program.name()));
    }
    if kind != SchedulerKind::Local {
        script.push_str(&submit_test(
            kind,
            scheduler.queue.as_deref(),
            scheduler.account.as_deref(),
        ));
    }
    script.push_str("date +%s > probe.end\n");
    fs::write(dir.join(PROBE_SCRIPT), script)?;

    let mut record = ProbeRecord {
        scheduler: kind,
        cores,
        memory_gb,
        molecule: molecule.name.clone(),
        configured,
        probe_job: None,
        dependency_job: None,
        dependency_refused: None,
        mail: match &mail {
            Mail::Off => None,
            Mail::Default => Some("mail".to_string()),
            Mail::To(address) => Some(address.clone()),
        },
        mail_program: None,
    };
    if kind == SchedulerKind::Local {
        save(&dir, &record)?;
        let output = Command::new("sh")
            .arg(PROBE_SCRIPT)
            .current_dir(&dir)
            .output()
            .map_err(|error| SayukiError::new(format!("failed to start sh: {error}")))?;
        let mut printed = output.stdout;
        printed.extend_from_slice(&output.stderr);
        fs::write(dir.join(PROBE_OUTPUT), printed)?;
        return Ok(report_for(&dir, &record));
    }

    let dependency = format!(
        "{}cd {} || exit 1\ndate +%s > dependency.start\n",
        header(&wrapup_header(
            kind,
            "sayuki-probe-after",
            scheduler.queue.as_deref(),
            scheduler.account.as_deref(),
            &dir.join(DEPENDENCY_OUTPUT),
            &mail,
        )),
        quote(&dir.to_string_lossy())
    );
    fs::write(dir.join(DEPENDENCY_SCRIPT), dependency)?;
    let label = label(kind);
    let probe_job = submit_script(kind, &dir, PROBE_SCRIPT, None).map_err(|error| {
        SayukiError::new(format!(
            "could not submit the probe job: {error}. Its script is {}",
            dir.join(PROBE_SCRIPT).display()
        ))
    })?;
    match submit_script(kind, &dir, DEPENDENCY_SCRIPT, Some(&probe_job)) {
        Ok(id) => record.dependency_job = Some(id),
        Err(error) => record.dependency_refused = Some(error),
    }
    if kind == SchedulerKind::Slurm && mail != Mail::Off {
        record.mail_program = slurm_mail_program();
    }
    record.probe_job = Some(probe_job.clone());
    save(&dir, &record)?;

    let mut lines = vec![format!(
        "Submitted probe job {probe_job} to {label}: {}, {memory_gb} GB, at most 30 minutes, to try {} on a compute node with {}.",
        plural(cores as usize, "core"),
        PROGRAMS
            .iter()
            .map(|program| program.label())
            .collect::<Vec<_>>()
            .join(", "),
        molecule.name
    )];
    lines.push(match (&record.dependency_job, &record.dependency_refused) {
        (Some(id), _) => format!("Job {id} waits for it, as each step's wrap-up job will."),
        (_, Some(error)) => format!(
            "{label} took no job that waits for another ({error}), so `sayukiclus status` or `go` will wrap each step up instead of a wrap-up job."
        ),
        _ => String::new(),
    });
    lines.push(format!(
        "Run `sayukiclus site probe` once they end. The probe's files are in {}.",
        dir.display()
    ));
    Ok(lines.join("\n"))
}

fn save(dir: &Path, record: &ProbeRecord) -> Result<()> {
    let text = serde_json::to_string_pretty(record)
        .map_err(|error| SayukiError::new(format!("failed to write the probe record: {error}")))?;
    atomic_write(&dir.join(RECORD_FILE), format!("{text}\n").as_bytes())
}

// The newest probe directory, by number.
pub(super) fn latest_dir() -> Option<PathBuf> {
    let root = probe_root().ok()?;
    fs::read_dir(&root)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let number = entry.file_name().to_str()?.parse::<u32>().ok()?;
            entry
                .path()
                .join(RECORD_FILE)
                .is_file()
                .then(|| (number, entry.path()))
        })
        .max_by_key(|(number, _)| *number)
        .map(|(_, path)| path)
}

/// `site probe`: the findings of the newest probe, or where its job is.
pub fn report() -> Result<String> {
    let Some(dir) = latest_dir() else {
        return Ok("No site probe has run yet; `sayukiclus site init` starts one.".to_string());
    };
    let text = fs::read_to_string(dir.join(RECORD_FILE))?;
    let record: ProbeRecord = serde_json::from_str(&text).map_err(|error| {
        SayukiError::new(format!("{}: {error}", dir.join(RECORD_FILE).display()))
    })?;
    Ok(report_for(&dir, &record))
}

/// Whether the newest probe could submit a job from a compute node, when it got
/// that far. `check` warns with it when a job asks for automatic advance.
pub fn node_can_submit() -> Option<bool> {
    let dir = latest_dir()?;
    let found = fs::read_to_string(dir.join("submit.where")).ok()?;
    if found.trim().is_empty() {
        return Some(false);
    }
    Some(read_number(&dir.join("submit.exit"))? == 0)
}

fn read_trimmed(path: &Path) -> String {
    fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_string())
        .unwrap_or_default()
}

fn read_number(path: &Path) -> Option<i64> {
    read_trimmed(path).parse().ok()
}

fn last_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).rfind(|line| !line.is_empty())
}

fn first_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

fn report_for(dir: &Path, record: &ProbeRecord) -> String {
    let number = dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let label = label(record.scheduler);
    let started = dir.join("probe.start").exists();
    let ended = dir.join("probe.end").exists();
    let mut report = CheckReport { lines: Vec::new() };
    if let Some(id) = &record.probe_job {
        if !ended {
            match queue_state(record.scheduler, id) {
                Queue::Waiting(state) => {
                    login_findings(record, &mut report);
                    return format!(
                        "Probe {number}: {label} job {id} is {state}. Run `sayukiclus site probe` again once it ends.\n{}",
                        report.text(false)
                    );
                }
                _ if !started => {
                    let said = last_line(&read_trimmed(&dir.join(PROBE_OUTPUT)))
                        .map(|line| format!(" Its output ends: {line}"))
                        .unwrap_or_default();
                    return format!(
                        "Probe {number}: {label} job {id} left the queue without starting the probe.{said}\nCompute nodes must see {}, as they must see every job's directory; run `sayukiclus site init` to try again.",
                        dir.display()
                    );
                }
                _ => {}
            }
        }
    }
    let node = read_trimmed(&dir.join("node"));
    let place = match &record.probe_job {
        Some(id) => format!("{label} job {id} on {node}"),
        None => format!("this machine, {node}"),
    };
    let mut lines = vec![format!(
        "Probe {number} ({place}): {}, {} GB, {}.",
        plural(record.cores as usize, "core"),
        record.memory_gb,
        record.molecule
    )];
    if record.scheduler != SchedulerKind::Local {
        sayukiclus_finding(dir, &mut report);
    }
    for program in PROGRAMS {
        let (status, line) = program_finding(dir, program, record);
        report.lines.push((status, line));
    }
    if record.scheduler == SchedulerKind::Local {
        report.lines.push((
            CheckStatus::Ok,
            "scheduler: none; steps run on this machine, so job dependencies, mail, and submission from compute nodes are not needed".to_string(),
        ));
    } else {
        login_findings(record, &mut report);
        dependency_finding(dir, record, &mut report);
        submit_finding(dir, record, &mut report);
    }
    if started && !ended {
        report.lines.push((
            CheckStatus::Warn,
            format!(
                "the probe job stopped before it ended, at its {PROBE_WALLTIME} limit or on a node failure; its output is {}",
                dir.join(PROBE_OUTPUT).display()
            ),
        ));
    }
    lines.push(report.text(false));
    let failures = report.failures();
    let warnings = report
        .lines
        .iter()
        .filter(|(status, _)| *status == CheckStatus::Warn)
        .count();
    lines.push(if failures > 0 {
        format!(
            "{} to fix in site.toml (`sayukiclus site show` prints it); then `sayukiclus site init` probes again.",
            plural(failures, "problem")
        )
    } else if warnings > 0 {
        "Review the warnings above before relying on these site settings.".to_string()
    } else {
        "Everything a job needs works here.".to_string()
    });
    lines.join("\n")
}

fn sayukiclus_finding(dir: &Path, report: &mut CheckReport) {
    let output = read_trimmed(&dir.join("sayukiclus.out"));
    match read_number(&dir.join("sayukiclus.exit")) {
        Some(0) => report.lines.push((
            CheckStatus::Ok,
            format!(
                "{} runs on the compute node, so each step's wrap-up can run there as a job",
                first_line(&output).unwrap_or("sayukiclus")
            ),
        )),
        Some(_) => report.lines.push((
            CheckStatus::Warn,
            format!(
                "sayukiclus did not run on the compute node ({}); wrap-up jobs will fail there, and `sayukiclus status` or `go` wraps each step up instead. Install it where compute nodes can run it",
                last_line(&output).unwrap_or("no output")
            ),
        )),
        None => {}
    }
}

// What the directory walk found on the way to a program, or to a directory its
// load lines put on PATH. `place` is "here" or "on the compute node".
fn access_reason(work: &Path, place: &str) -> Option<String> {
    let access = read_trimmed(&work.join("access"));
    let mut added: Option<&str> = None;
    for line in access.lines() {
        let fields = line.split('\t').collect::<Vec<_>>();
        let via = added
            .map(|dir| format!("its load lines put {dir} on PATH, but "))
            .unwrap_or_default();
        match fields.as_slice() {
            ["added", dir] => added = Some(dir),
            ["blocked", dir, listing, class @ ("u" | "g" | "o")] => {
                return Some(format!(
                    "{via}{dir} is closed to you ({listing}); its owner can open it with `chmod {class}+x {dir}`"
                ))
            }
            // Existing probe directories predate the recorded access class.
            ["blocked", dir, listing] => {
                return Some(format!(
                    "{via}{dir} is closed to you ({listing}); its owner can open it with `chmod o+x {dir}`, or `chmod g+x {dir}` for a group you share, without root"
                ))
            }
            ["missing", path] if added == Some(*path) => {
                return Some(format!("{via}that directory does not exist {place}"))
            }
            ["missing", path] => return Some(format!("{via}{path} does not exist {place}")),
            ["notexec", path, listing] => {
                return Some(format!(
                    "{path} cannot be run by you ({listing}); its owner can allow it with `chmod o+rx {path}`"
                ))
            }
            _ => {}
        }
    }
    None
}

fn added_dirs(work: &Path) -> Vec<String> {
    read_trimmed(&work.join("access"))
        .lines()
        .filter_map(|line| line.strip_prefix("added\t").map(str::to_string))
        .collect()
}

fn program_finding(dir: &Path, program: Program, record: &ProbeRecord) -> (CheckStatus, String) {
    let work = dir.join(program.name());
    let name = program.label();
    let section = format!("[programs.{}]", program.name());
    if !work.join("where").exists() {
        return (
            CheckStatus::Warn,
            format!("{name}: not tried; the probe stopped before it"),
        );
    }
    let found = read_trimmed(&work.join("where"));
    let configured = record.configured.contains(&program);
    let place = if record.scheduler == SchedulerKind::Local {
        "here"
    } else {
        "on the compute node"
    };
    if found.is_empty() {
        let mut line = format!("{name}: not found {place}");
        if let Some(reason) = access_reason(&work, place) {
            line.push_str(&format!("; {reason}"));
        } else if let Some(said) = first_line(&read_trimmed(&work.join("load.out"))) {
            line.push_str(&format!("; its load lines said: {said}"));
        } else {
            let added = added_dirs(&work);
            if !added.is_empty() {
                line.push_str(&format!(
                    "; it is not in {}, which its load lines put on PATH",
                    added.join(", ")
                ));
            }
        }
        return if configured {
            line.push_str(&format!("; check {section} in site.toml"));
            (CheckStatus::Fail, line)
        } else {
            line.push_str(&format!(
                "; only steps that use it need it, through {section} in site.toml"
            ));
            (CheckStatus::Warn, line)
        };
    }
    if let Some(reason) = access_reason(&work, place) {
        return (
            CheckStatus::Fail,
            format!("{name}: {found} is found, but {reason}"),
        );
    }
    let log = fs::read(work.join(LOG_FILE))
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let ending = last_line(&log);
    let tail = ending
        .map(|line| format!("; its log ends: {line}"))
        .unwrap_or_else(|| "; it wrote no log".to_string());
    let Some(code) = read_number(&work.join("exit_code")) else {
        return (
            CheckStatus::Fail,
            format!("{name}: {found} started and did not end before the probe job stopped{tail}"),
        );
    };
    if program == Program::Crest {
        if code != 0 {
            return (
                CheckStatus::Fail,
                format!("{name}: {found} --version exited with {code}{tail}"),
            );
        }
        let version = log
            .lines()
            .map(str::trim)
            .find(|line| line.to_ascii_lowercase().contains("version"))
            .or_else(|| first_line(&log))
            .unwrap_or("no version line");
        if version.contains("Version 2.") && read_trimmed(&work.join("xtb-where")).is_empty() {
            return (
                CheckStatus::Fail,
                format!("{name}: {found} is CREST 2 ({version}), which runs xtb, and xtb is not on PATH after its load lines; add xTB to {section} load"),
            );
        }
        return (CheckStatus::Ok, format!("{name}: {found} runs ({version})"));
    }
    let seconds = match (
        read_number(&work.join("started")),
        read_number(&work.join("ended")),
    ) {
        (Some(start), Some(end)) if end >= start => format!(" in {} s", end - start),
        _ => String::new(),
    };
    let verdict = Evidence::read(program, Task::Sp, &log)
        .map(|evidence| evidence.verdict(program, Task::Sp))
        .unwrap_or_else(|error| Verdict::Failed(error.to_string()));
    match verdict {
        Verdict::Converged => (
            CheckStatus::Ok,
            format!(
                "{name}: {found} ran {} on {} with {}{seconds}",
                level(program),
                record.molecule,
                plural(record.cores as usize, "core")
            ),
        ),
        Verdict::Unconverged(reason) | Verdict::Failed(reason) => {
            // The program's own error line is often the log's last.
            let tail = if ending.is_some_and(|line| reason.contains(line)) {
                String::new()
            } else {
                tail
            };
            (
                CheckStatus::Fail,
                format!(
                    "{name}: {found} ran {} and failed: {reason}{tail} ({})",
                    level(program),
                    work.join(LOG_FILE).display()
                ),
            )
        }
    }
}

// Findings known on the login node as soon as the jobs were submitted.
fn login_findings(record: &ProbeRecord, report: &mut CheckReport) {
    let label = label(record.scheduler);
    if let Some(error) = &record.dependency_refused {
        report.lines.push((
            CheckStatus::Warn,
            format!(
                "job dependencies: {label} took no job that waits for another ({error}); `sayukiclus status` or `go` wraps each step up instead of a wrap-up job"
            ),
        ));
    }
    let probe_job = record.probe_job.as_deref().unwrap_or("?");
    let Some(mail) = &record.mail else {
        report.lines.push((
            CheckStatus::Ok,
            "mail: off; set [scheduler] notify = \"mail\" or an address in site.toml to hear when each step ends".to_string(),
        ));
        return;
    };
    let to = if mail == "mail" {
        "you".to_string()
    } else {
        mail.clone()
    };
    // Slurm mails from the controller as its own user (SlurmUser), so a mail
    // program set up for this user can still fail there; a real site's msmtp
    // could not read its account file as the slurm user. Only the inbox shows it.
    let jobs = match &record.dependency_job {
        Some(dependency) => format!("probe jobs {probe_job} and {dependency}"),
        None => format!("probe job {probe_job}"),
    };
    let unsure = "Mail should arrive as each job ends. If none does, check the address, then ask the scheduler administrator for the mail program's exit status: the scheduler sends mail as its own user, so a mail setup that works for you can fail for it.";
    match (record.scheduler, record.mail_program.as_deref()) {
        (SchedulerKind::Slurm, Some(program))
            if program.is_empty() || program.eq_ignore_ascii_case("(null)") =>
        {
            report.lines.push((
                CheckStatus::Warn,
                "mail: Slurm has no MailProg here, so it sends no mail; set notify = \"none\" in site.toml".to_string(),
            ))
        }
        (SchedulerKind::Slurm, Some(program)) => report.lines.push((
            CheckStatus::Warn,
            format!("mail: {jobs} requested mail to {to}; Slurm lists {program} as MailProg. {unsure}"),
        )),
        _ => report.lines.push((
            CheckStatus::Warn,
            format!("mail: {jobs} asked {label} to mail {to}. {unsure}"),
        )),
    }
}

fn dependency_finding(dir: &Path, record: &ProbeRecord, report: &mut CheckReport) {
    let Some(id) = &record.dependency_job else {
        return;
    };
    let started = read_number(&dir.join("dependency.start"));
    let probe_end = read_number(&dir.join("probe.end"));
    let line = match (started, probe_end) {
        (Some(start), Some(end)) if start < end => (
            CheckStatus::Warn,
            format!("job dependencies: job {id} started before the probe ended, so `afterany` is not kept here; `sayukiclus status` or `go` wraps each step up instead"),
        ),
        (Some(_), _) => (
            CheckStatus::Ok,
            format!("job dependencies: job {id} waited for the probe, so each step's wrap-up runs as a job after its calculations"),
        ),
        (None, _) => match queue_state(record.scheduler, id) {
            Queue::Waiting(state) => (
                CheckStatus::Ok,
                format!("job dependencies: accepted; job {id}, which waits for the probe, is {state}"),
            ),
            Queue::Unknown(why) => (
                CheckStatus::Warn,
                format!("job dependencies: accepted, but whether job {id} ran is unknown: {why}"),
            ),
            Queue::Gone => (
                CheckStatus::Warn,
                format!(
                    "job dependencies: job {id}, which waited for the probe, left the queue without running ({}); `sayukiclus status` or `go` wraps a step up when its wrap-up job does not",
                    last_line(&read_trimmed(&dir.join(DEPENDENCY_OUTPUT))).unwrap_or("no output")
                ),
            ),
        },
    };
    report.lines.push(line);
}

fn submit_finding(dir: &Path, record: &ProbeRecord, report: &mut CheckReport) {
    let program = submit_program(record.scheduler).unwrap_or("sbatch");
    let where_file = dir.join("submit.where");
    if !where_file.exists() {
        return;
    }
    let consequence = "advance = \"auto\" then waits for `sayukiclus go` to start each next step; review mode needs nothing here";
    let line = if read_trimmed(&where_file).is_empty() {
        (
            CheckStatus::Warn,
            format!("submission from compute nodes: {program} is not there, so {consequence}"),
        )
    } else {
        match read_number(&dir.join("submit.exit")) {
            Some(0) => (
                CheckStatus::Ok,
                "submission from compute nodes: works, so advance = \"auto\" can start the next step from the wrap-up job".to_string(),
            ),
            _ => (
                CheckStatus::Warn,
                format!(
                    "submission from compute nodes: {program} refused ({}), so {consequence}",
                    first_line(&read_trimmed(&dir.join("submit.out"))).unwrap_or("no output")
                ),
            ),
        }
    };
    report.lines.push(line);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_molecule_is_a_closed_shell() {
        let molecule = molecule(None).unwrap();
        assert_eq!(molecule.name, "dopamine (22 atoms)");
        assert_eq!((molecule.charge, molecule.multiplicity), (0, 1));
    }

    // PBS has no `--test-only`: the probe submits a held job and deletes it at once.
    #[test]
    fn pbs_nodes_try_a_held_job_and_delete_it() {
        let test = submit_test(SchedulerKind::Pbs, Some("workq"), None);
        assert!(
            test.contains("held=$(echo true | qsub -h -N sayuki-test -l walltime=00:01:00 -q 'workq' 2> submit.out)"),
            "{test}"
        );
        assert!(test.contains("qdel \"$held\""), "{test}");
        let slurm = submit_test(SchedulerKind::Slurm, None, Some("chem"));
        assert!(
            slurm.contains("sbatch --test-only --wrap=true --account='chem' > submit.out 2>&1"),
            "{slurm}"
        );
    }

    #[test]
    fn a_closed_directory_is_named_with_its_fix() {
        let dir = std::env::temp_dir().join(format!("sayuki-probe-access-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("access"),
            "added\t/share/bob/orca\nblocked\t/share/bob\tdrwx------ 2 bob chem 4096 Jan 1 00:00 /share/bob\n",
        )
        .unwrap();
        let reason = access_reason(&dir, "here").unwrap();
        assert!(
            reason.starts_with(
                "its load lines put /share/bob/orca on PATH, but /share/bob is closed to you (drwx------"
            ),
            "{reason}"
        );
        assert!(reason.contains("`chmod o+x /share/bob`"), "{reason}");
        assert_eq!(added_dirs(&dir), vec!["/share/bob/orca".to_string()]);
        let _ = fs::remove_dir_all(dir);
    }
}
