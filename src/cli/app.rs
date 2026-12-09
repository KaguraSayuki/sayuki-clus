//! The 1.0 command set (docs/v1-overhaul.zh.md, section 8.1), parsed by clap.
//!
//! What this module owns: the words a person types, the help clap prints from
//! them, and the one-sentence answers for commands that 1.0 retired. It does no
//! work: each command's arguments go to a function in `commands`, which calls the
//! engine. The command set and the exit codes are part of the 1.x contract
//! (section 11): 0 when a command did what it was asked, 1 when it could not, and
//! 2 when the command line itself is wrong, which clap reports.
//!
//! Three kinds of commands live here:
//!
//! - Job commands (`new`, `go`, `status`, `results`, `retry`, `accept`, `drop`,
//!   `stop`, `check`) and `site`, fully described to clap.
//! - Tools that need no job (`isostat`, `gen`, `thermo`). Their options are the
//!   0.4 ones, which scripts already use, so clap hands every word after the
//!   command to the hand-written parser unchanged, `--help` included.
//! - `menu`, hidden: the numbered menu that bare `sayukiclus` opens at a terminal.
//! - `dev`: the 0.4 single-task commands and the entry points scheduler scripts
//!   call. It is hidden from the help and kept out of the user documentation; its
//!   commands are not a compatibility promise.

use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

const AFTER_HELP: &str = "\
A job is a directory with job.toml and its structure file. Once per cluster:
  sayukiclus site init --from job.sh   read a job script that works here, then probe each program
For each molecule:
  sayukiclus new molecule.gjf          make a job (standard route: CREST, Gaussian opt+freq, ORCA SP)
  cd molecule && sayukiclus go         run or submit the next step; it stops for review after each
  sayukiclus status                    where each job stands and what to do next
  results/                             summary.csv, ensemble.xyz, one .gjf per final structure

A structure counts as finished only with its program's convergence evidence;
the others are held with a reason, for `retry`, `accept`, or `drop`.

Exit codes: 0 done, 1 the command could not do it, 2 the command line is wrong.";

#[derive(Parser)]
#[command(
    name = "sayukiclus",
    version,
    about = "Conformer searches and cluster workflows that stop for review",
    after_help = AFTER_HELP,
    disable_help_subcommand = true
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Option<Command>,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Make a job directory from each structure file
    New(NewArgs),
    /// Run or submit the next step of each job
    Go(JobsArgs),
    /// Show each job's steps, held structures, and next action
    Status(JobsArgs),
    /// Rebuild results/ from the job's state
    Results(JobArg),
    /// Run held structures of the latest step again
    Retry(RetryArgs),
    /// Let a suspicious structure pass, with the reason recorded
    Accept(AcceptArgs),
    /// Leave structures out of the selection
    Drop(DropArgs),
    /// Cancel the scheduler jobs of a running step
    Stop(JobArg),
    /// Print every check of a job: site, molecule, methods, programs
    Check(JobArg),
    /// Site settings: how this machine starts each program, and its scheduler
    #[command(subcommand)]
    Site(SiteCommand),
    /// Deduplicate and rank a multi-structure file [options: isostat --help]
    #[command(disable_help_flag = true)]
    Isostat(PassThrough),
    /// Generate starting structures: torsion or assemble [gen --help]
    #[command(disable_help_flag = true, alias = "generate")]
    Gen(PassThrough),
    /// Thermochemistry from Gaussian or ORCA frequency logs [thermo --help]
    #[command(disable_help_flag = true, alias = "shermo")]
    Thermo(PassThrough),
    /// Lower-level commands for development and wrappers
    #[command(subcommand, hide = true)]
    Dev(DevCommand),
    /// The menu, whatever the terminal: bare `sayukiclus` opens it only at one.
    /// Hidden, for tests and for a person whose terminal is not detected as one.
    #[command(hide = true)]
    Menu,
    /// The interim entry point of milestones M2 and M3. Only `job wrapup` is kept,
    /// for wrap-up jobs submitted by a binary from before the upgrade.
    #[command(hide = true, disable_help_flag = true)]
    Job(PassThrough),
}

/// Every word after the command, for a hand-written parser.
#[derive(Args)]
pub(crate) struct PassThrough {
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, num_args = 0..)]
    pub(crate) args: Vec<String>,
}

#[derive(Args)]
pub(crate) struct NewArgs {
    /// Structure files (.xyz, .gjf, .inp); each becomes a job. None lists the ones here
    pub(crate) structures: Vec<PathBuf>,
    /// Job directory, for one structure [default: the file's name]
    #[arg(short, long, value_name = "DIR")]
    pub(crate) output: Option<PathBuf>,
    /// Route: quick (CREST; xTB opt for a file of several structures) or standard (CREST,
    /// Gaussian opt+freq, ORCA SP)
    #[arg(long, value_name = "NAME", default_value = "standard")]
    pub(crate) preset: String,
    /// Same as --preset quick
    #[arg(long)]
    pub(crate) quick: bool,
    /// Charge, when the structure file does not say it [default: 0]
    #[arg(long, allow_hyphen_values = true)]
    pub(crate) charge: Option<i32>,
    /// Multiplicity, when the structure file does not say it [default: 1]
    #[arg(long, visible_alias = "mult")]
    pub(crate) multiplicity: Option<i32>,
    /// Implicit solvent, such as water or dichloromethane [default: gas phase]
    #[arg(long, value_name = "NAME")]
    pub(crate) solvent: Option<String>,
    /// Replace an existing job.toml
    #[arg(long)]
    pub(crate) force: bool,
}

#[derive(Args)]
pub(crate) struct JobsArgs {
    /// Job directories [default: this one, else every subdirectory with a job.toml]
    pub(crate) jobs: Vec<PathBuf>,
}

#[derive(Args)]
pub(crate) struct JobArg {
    /// Job directory [default: this one]
    pub(crate) job: Option<PathBuf>,
}

#[derive(Args)]
pub(crate) struct RetryArgs {
    /// Structure IDs, such as c017
    pub(crate) ids: Vec<String>,
    /// Every unconverged structure of the latest step
    #[arg(long)]
    pub(crate) all_unconverged: bool,
    /// Every failed structure of the latest step
    #[arg(long)]
    pub(crate) all_failed: bool,
    /// Start from the step's input instead of the last geometry
    #[arg(long)]
    pub(crate) from_input: bool,
    /// Write the inputs and stop; the next `go` runs them
    #[arg(long)]
    pub(crate) prepare: bool,
    /// Job directory [default: this one]
    #[arg(long, visible_alias = "dir", value_name = "DIR")]
    pub(crate) job: Option<PathBuf>,
}

#[derive(Args)]
pub(crate) struct AcceptArgs {
    /// Structure IDs, such as c017
    #[arg(required = true)]
    pub(crate) ids: Vec<String>,
    /// Why the structure may pass; required, and kept with it and in methods.txt
    // Not `required` to clap: the engine's refusal says why a reason is needed.
    #[arg(long)]
    pub(crate) reason: Option<String>,
    /// Job directory [default: this one]
    #[arg(long, visible_alias = "dir", value_name = "DIR")]
    pub(crate) job: Option<PathBuf>,
}

#[derive(Args)]
pub(crate) struct DropArgs {
    /// Structure IDs, such as c017
    #[arg(required = true)]
    pub(crate) ids: Vec<String>,
    /// Why the structure is left out; kept with it
    #[arg(long)]
    pub(crate) reason: Option<String>,
    /// Job directory [default: this one]
    #[arg(long, visible_alias = "dir", value_name = "DIR")]
    pub(crate) job: Option<PathBuf>,
}

#[derive(Subcommand)]
pub(crate) enum SiteCommand {
    /// Write your site.toml from a job script, then probe it on a compute node
    Init(SiteInitArgs),
    /// Read the findings of the last probe
    Probe,
    /// Print the combined site settings and where each came from
    Show,
    /// Copy an exported site file into your own settings
    Import {
        /// A file written by `site export`
        file: PathBuf,
        /// Replace your existing site.toml
        #[arg(long)]
        force: bool,
    },
    /// Write the combined settings, templates included, to one file
    Export {
        /// Exported file
        #[arg(short, long, value_name = "PATH", default_value = "site.toml")]
        output: PathBuf,
        /// Replace an existing file
        #[arg(long)]
        force: bool,
    },
}

#[derive(Args)]
pub(crate) struct SiteInitArgs {
    /// A job script that works on this cluster: its #SBATCH or #PBS lines, module
    /// loads, and mail address
    #[arg(long, value_name = "SCRIPT")]
    pub(crate) from: Option<PathBuf>,
    /// Probe with this structure instead of dopamine (22 atoms)
    #[arg(long, value_name = "FILE")]
    pub(crate) molecule: Option<PathBuf>,
    /// Write the settings without probing them
    #[arg(long)]
    pub(crate) no_probe: bool,
    /// Update the keys of an existing site.toml and keep the rest
    #[arg(long)]
    pub(crate) force: bool,
}

#[derive(Subcommand)]
pub(crate) enum DevCommand {
    /// Wrap up a submitted batch; the wrap-up job runs this
    Wrapup {
        /// Job directory [default: this one]
        job: Option<PathBuf>,
        /// The array job whose batch to wrap up
        #[arg(long, value_name = "ID")]
        batch: String,
    },
    /// Turn a standard 0.4 project into a job.toml; other projects get a report
    Migrate {
        /// A 0.4 project, or a folder of them [default: this directory]
        dir: Option<PathBuf>,
        /// Print the job.toml without writing it
        #[arg(long)]
        dry_run: bool,
        /// Replace an existing job.toml
        #[arg(long)]
        force: bool,
    },
    /// 0.4 per-frame runs of one program over a multi-frame file
    #[command(disable_help_flag = true)]
    Run(PassThrough),
    /// 0.4 sampling with CREST or an ASE script
    #[command(disable_help_flag = true)]
    Sample(PassThrough),
    /// 0.4 run or sample followed by isostat, from one sayuki.toml
    #[command(disable_help_flag = true)]
    Workflow(PassThrough),
    /// Summarize a 0.4 run directory offline
    #[command(disable_help_flag = true)]
    Inspect(PassThrough),
    /// Check programs and a sayuki.toml
    #[command(disable_help_flag = true)]
    Doctor(PassThrough),
    /// Run one frame of a 0.4 run; scheduler scripts call this
    #[command(disable_help_flag = true)]
    RunWorker(PassThrough),
    /// Run a 0.4 frame pool; scheduler scripts call this
    #[command(disable_help_flag = true)]
    RunPool(PassThrough),
    /// Pack a job's settings, state, and held structures' logs into one zip for
    /// the group's maintainer
    Bundle {
        /// Job directory [default: this one]
        job: Option<PathBuf>,
        /// Where to write it [default: <job>-bundle.zip here]
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    /// Say what this build carries: the version and the pages' wasm module
    BuildInfo,
    /// Print what the job model reads from a program's log: the evidence, the
    /// verdict, the gate's checks, and a frequency log's thermochemistry
    Evidence {
        /// The program's log or output
        log: PathBuf,
        /// The program that wrote it
        #[arg(long, value_parser = ["crest", "xtb", "gaussian", "orca"])]
        program: String,
        /// What the calculation was asked to do, as a step's kind
        #[arg(long, value_parser = ["sample", "opt", "freq", "optfreq", "sp"])]
        task: String,
        /// Spin multiplicity, for the <S**2> check and the electronic entropy
        #[arg(long, default_value_t = 1)]
        multiplicity: i32,
        /// The structure the calculation started from, for the bond check
        /// [default: the log's first geometry]
        #[arg(long, value_name = "FILE")]
        input: Option<PathBuf>,
        /// Print the reading as JSON
        #[arg(long)]
        json: bool,
    },
    /// Write the command reference, every visible command's help, as Markdown
    Reference {
        /// Where to write it [default: print it]
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    /// Write workbench.html, the offline page releases publish
    Workbench {
        /// Where to write it
        #[arg(short, long, default_value = "workbench.html")]
        output: PathBuf,
    },
}

/// Commands 1.0 retired, with what replaced them. clap would only say "unrecognized
/// subcommand"; a person who learned 0.4 deserves the new word. These run before
/// clap, so they also catch a 0.4 wrapper script.
pub(crate) fn retired(command: &str) -> Option<String> {
    let project = "1.0 runs jobs instead of 0.4 projects: `sayukiclus new <structure>` makes one and `sayukiclus go` runs it. `sayukiclus dev migrate` writes a job.toml for a 0.4 project.";
    let instead = |new: &str| format!("`{command}` is a 0.4 project command; {new}. {project}");
    Some(match command {
        "project" | "stage" | "init" | "recipe" | "script" => {
            format!("`{command}` is a 0.4 command. {project}")
        }
        "plan" => instead("`sayukiclus check` prints what a job will run"),
        "submit" | "collect" => {
            instead("`sayukiclus go` submits a step, and its wrap-up job collects it")
        }
        "failed" | "failures" | "log" | "logs" => instead(
            "`sayukiclus status` lists held structures with their reasons, and results/held/ holds their logs",
        ),
        "final" => instead("the final ensemble is in results/ when the last step ends"),
        "cancel" => instead("`sayukiclus stop` cancels a running step"),
        "clean" | "cleanup" | "archive" => {
            format!("`{command}` cleaned 0.4 run directories. {project}")
        }
        "run" | "sample" | "workflow" | "inspect" | "doctor" | "run-worker" | "run-pool" => {
            format!("`{command}` moved to `sayukiclus dev {command}` in 1.0; jobs need neither.")
        }
        "seed" => "`seed` is now `sayukiclus gen`.".to_string(),
        _ => return None,
    })
}
