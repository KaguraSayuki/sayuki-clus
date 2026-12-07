use sayuki_engine::run::RunScheduler;
use sayuki_engine::text_file::read_user_text;
use std::fs;
use std::path::{Path, PathBuf};

// Most users already have a submission script that works on their cluster, handed
// down by someone in their group. It states the queue, the core and memory limits,
// and how Gaussian gets loaded, which are exactly the site facts they cannot be
// expected to know as parameters. Reading it is a convenience, not a parser for
// Slurm or PBS: a value that is not understood stays unset and `site init --from`
// says what it found and what it did not, so the user can correct `site.toml`
// before anything runs. It belongs to `site init` (docs/v1-overhaul.zh.md, section
// 10.3) and holds no site logic of its own: `commands::site` turns a `JobScript`
// into `site.toml` keys.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct JobScript {
    pub(crate) scheduler: RunScheduler,
    pub(crate) queue: Option<String>,
    pub(crate) account: Option<String>,
    pub(crate) cores: Option<usize>,
    pub(crate) memory_gb: Option<usize>,
    pub(crate) walltime: Option<String>,
    /// `--mail-user` (Slurm) or `-M` (PBS): where the scheduler sends mail.
    pub(crate) mail_user: Option<String>,
    pub(crate) gaussian_load: Option<String>,
    pub(crate) orca_load: Option<String>,
    pub(crate) crest_load: Option<String>,
}

const JOB_SCRIPT_SUFFIXES: &[&str] = &["sh", "slurm", "pbs", "sbatch", "job", "sub"];
const JOB_SCRIPT_MAX_BYTES: u64 = 64 * 1024;

pub(crate) fn job_scripts_in(dirs: &[&Path]) -> Vec<(PathBuf, JobScript)> {
    let mut found = dirs
        .iter()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flatten()
        .filter_map(|entry| entry.ok().map(|item| item.path()))
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| JOB_SCRIPT_SUFFIXES.contains(&ext.to_ascii_lowercase().as_str()))
        })
        .filter(|path| {
            fs::metadata(path)
                .is_ok_and(|item| item.is_file() && item.len() <= JOB_SCRIPT_MAX_BYTES)
        })
        .filter_map(|path| {
            let text = read_user_text(&path).ok()?.text;
            parse_job_script(&text).map(|script| (path, script))
        })
        .collect::<Vec<_>>();
    found.sort_by(|left, right| left.0.cmp(&right.0));
    found
}

pub(crate) fn parse_job_script(text: &str) -> Option<JobScript> {
    let scheduler = if text.lines().any(|line| line.trim().starts_with("#SBATCH")) {
        RunScheduler::Slurm
    } else if text.lines().any(|line| line.trim().starts_with("#PBS")) {
        RunScheduler::Pbs
    } else {
        return None;
    };
    let mut script = JobScript {
        scheduler,
        queue: None,
        account: None,
        cores: None,
        memory_gb: None,
        walltime: None,
        mail_user: None,
        gaussian_load: None,
        orca_load: None,
        crest_load: None,
    };
    match scheduler {
        RunScheduler::Slurm => read_slurm_directives(text, &mut script),
        _ => read_pbs_directives(text, &mut script),
    }
    read_load_lines(text, &mut script);
    Some(script)
}

// `--opt=value`, `--opt value`, and `-o value` all appear in real scripts.
fn directive_options(line: &str) -> Vec<(String, String)> {
    let tokens = line.split_whitespace().skip(1).collect::<Vec<_>>();
    let mut options = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index];
        index += 1;
        if let Some((key, value)) = token.split_once('=').filter(|_| token.starts_with("--")) {
            options.push((key.to_string(), value.to_string()));
        } else if token.starts_with('-') {
            let value = tokens
                .get(index)
                .filter(|item| !item.starts_with('-'))
                .map(|item| item.to_string())
                .unwrap_or_default();
            if !value.is_empty() {
                index += 1;
            }
            options.push((token.to_string(), value));
        }
    }
    options
}

fn read_slurm_directives(text: &str, script: &mut JobScript) {
    let mut cpus_per_task = None;
    let mut tasks_per_node = None;
    let mut tasks = None;
    let mut mem_per_cpu = None;
    for line in text
        .lines()
        .filter(|line| line.trim().starts_with("#SBATCH"))
    {
        for (key, value) in directive_options(line) {
            match key.as_str() {
                "-p" | "--partition" => script.queue = Some(value),
                "-A" | "--account" => script.account = Some(value),
                "-t" | "--time" => script.walltime = Some(value),
                "-c" | "--cpus-per-task" => cpus_per_task = value.parse::<usize>().ok(),
                "--ntasks-per-node" => tasks_per_node = value.parse::<usize>().ok(),
                "-n" | "--ntasks" => tasks = value.parse::<usize>().ok(),
                "--mem" => script.memory_gb = memory_gb(&value),
                "--mem-per-cpu" => mem_per_cpu = memory_gb_exact(&value),
                "--mail-user" => script.mail_user = Some(value).filter(|value| !value.is_empty()),
                _ => {}
            }
        }
    }
    script.cores = cpus_per_task.or(tasks_per_node).or(tasks);
    if script.memory_gb.is_none() {
        if let (Some(per_cpu), Some(cores)) = (mem_per_cpu, script.cores) {
            script.memory_gb = Some((per_cpu * cores as f64) as usize).filter(|gb| *gb > 0);
        }
    }
}

fn read_pbs_directives(text: &str, script: &mut JobScript) {
    for line in text.lines().filter(|line| line.trim().starts_with("#PBS")) {
        for (key, value) in directive_options(line) {
            match key.as_str() {
                "-q" => script.queue = Some(value),
                "-A" => script.account = Some(value),
                "-M" => script.mail_user = Some(value).filter(|value| !value.is_empty()),
                "-l" => read_pbs_resources(&value, script),
                _ => {}
            }
        }
    }
}

// `-l nodes=1:ppn=24,walltime=48:00:00` packs several resources into one value.
fn read_pbs_resources(value: &str, script: &mut JobScript) {
    for resource in value.split(',') {
        if let Some(walltime) = resource.strip_prefix("walltime=") {
            script.walltime = Some(walltime.to_string());
            continue;
        }
        for part in resource.split(':') {
            if let Some(cores) = part
                .strip_prefix("ppn=")
                .or_else(|| part.strip_prefix("ncpus="))
            {
                script.cores = cores.parse::<usize>().ok().or(script.cores);
            } else if let Some(memory) = part.strip_prefix("mem=") {
                script.memory_gb = memory_gb(memory).or(script.memory_gb);
            }
        }
    }
}

fn memory_gb_exact(raw: &str) -> Option<f64> {
    let raw = raw.trim().to_ascii_lowercase();
    let digits = raw
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect::<String>();
    let number = digits.parse::<f64>().ok()?;
    match raw[digits.len()..].trim_end_matches('b') {
        "t" => Some(number * 1024.0),
        "g" => Some(number),
        // A bare number in `--mem` is megabytes, the Slurm default.
        "m" | "" => Some(number / 1024.0),
        "k" => Some(number / 1024.0 / 1024.0),
        _ => None,
    }
}

fn memory_gb(raw: &str) -> Option<usize> {
    memory_gb_exact(raw)
        .map(|value| value as usize)
        .filter(|value| *value > 0)
}

// Environment setup is sorted by the program it mentions, and anything general,
// such as a compiler module, is kept in front of every program's lines. A bare
// `export` is only kept when it names a program: thread settings written for this
// script's job have no business in a differently sized job.
fn read_load_lines(text: &str, script: &mut JobScript) {
    let mut common = Vec::new();
    let mut gaussian = Vec::new();
    let mut orca = Vec::new();
    let mut crest = Vec::new();
    // Submit-generated scripts load the literal modules at the call site. The
    // positional parameters and scratch helper only exist in the original shell.
    // Rebuild the portable setup, without running or copying the helper bodies.
    let wrapped = text.lines().any(|line| line.trim() == "submit_modules() {")
        && text
            .lines()
            .any(|line| line.trim() == r#"module load "$@""#);
    for line in text.lines().map(str::trim) {
        let normalized;
        let line = if wrapped {
            if line == r#"module load "$@""# || line.contains("$(submit_scratch ") {
                continue;
            }
            if let Some(modules) = line.strip_prefix("submit_modules ") {
                if !modules
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b" _-./+".contains(&c))
                {
                    continue;
                }
                normalized = format!("module load {modules}");
                normalized.as_str()
            } else if let Some(init) = line
                .strip_prefix("source ")
                .and_then(|p| p.strip_suffix("/init/bash"))
            {
                normalized = format!(". {init}/init/sh");
                normalized.as_str()
            } else {
                line
            }
        } else {
            line
        };
        let is_load = [
            "module load ",
            "module add ",
            "module use ",
            "ml ",
            "source ",
            ". ",
            "conda activate ",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix));
        if !is_load && !line.starts_with("export ") {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if ["g16", "g09", "gaussian", "gauss_"]
            .iter()
            .any(|name| lower.contains(name))
        {
            gaussian.push(line.to_string());
        } else if lower.contains("orca") {
            orca.push(line.to_string());
        } else if lower.contains("crest") || lower.contains("xtb") {
            crest.push(line.to_string());
        } else if is_load {
            common.push(line.to_string());
        }
    }
    let combine = |program: Vec<String>| -> Option<String> {
        (!program.is_empty()).then(|| {
            common
                .iter()
                .chain(program.iter())
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        })
    };
    script.gaussian_load = combine(gaussian);
    script.orca_load = combine(orca);
    script.crest_load = combine(crest);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_slurm_gaussian_script() {
        let script = parse_job_script(
            "#!/bin/bash\r\n#SBATCH -p cpu\r\n#SBATCH --mail-user=someone@example.org\r\n#SBATCH --job-name=g16\r\n#SBATCH --nodes=1\r\n#SBATCH --ntasks-per-node=32\r\n#SBATCH --mem=128G\r\n#SBATCH --time=24:00:00\r\n#SBATCH -A chem\r\nmodule load intel\r\nmodule load gaussian/16\r\nexport GAUSS_SCRDIR=/tmp\r\nexport OMP_NUM_THREADS=1\r\ng16 < mol.gjf > mol.log\r\n",
        )
        .unwrap();
        assert_eq!(script.scheduler, RunScheduler::Slurm);
        assert_eq!(script.queue.as_deref(), Some("cpu"));
        assert_eq!(script.account.as_deref(), Some("chem"));
        assert_eq!(script.mail_user.as_deref(), Some("someone@example.org"));
        assert_eq!(script.cores, Some(32));
        assert_eq!(script.memory_gb, Some(128));
        assert_eq!(script.walltime.as_deref(), Some("24:00:00"));
        assert_eq!(
            script.gaussian_load.as_deref(),
            Some("module load intel\nmodule load gaussian/16\nexport GAUSS_SCRDIR=/tmp")
        );
        assert_eq!(script.orca_load, None);
    }

    #[test]
    fn imports_literal_modules_from_submit_helper() {
        let script = parse_job_script(
            r#"#SBATCH -c 2
submit_modules() {
    source /example/modules/init/bash
    module use /example/modules/tree
    module load "$@"
}
submit_modules gaussian/16 nbo/7
export GAUSS_SCRDIR="$(submit_scratch gaussian)"
"#,
        )
        .unwrap();
        assert_eq!(script.gaussian_load.as_deref(), Some(". /example/modules/init/sh\nmodule use /example/modules/tree\nmodule load gaussian/16 nbo/7"));
    }

    #[test]
    fn cpus_per_task_wins_over_task_counts() {
        let script = parse_job_script(
            "#SBATCH --ntasks=1\n#SBATCH --cpus-per-task=24\n#SBATCH --mem-per-cpu=4G\n",
        )
        .unwrap();
        assert_eq!(script.cores, Some(24));
        assert_eq!(script.memory_gb, Some(96));
    }

    #[test]
    fn a_bare_memory_number_is_megabytes() {
        assert_eq!(memory_gb("192000"), Some(187));
        assert_eq!(memory_gb("240GB"), Some(240));
        assert_eq!(memory_gb("1t"), Some(1024));
        assert_eq!(memory_gb("many"), None);
    }

    #[test]
    fn reads_torque_and_pbs_pro_resources() {
        let torque = parse_job_script(
            "#PBS -q workq\n#PBS -M someone@example.org\n#PBS -l nodes=1:ppn=24,walltime=48:00:00\n#PBS -l mem=64gb\nsource /opt/orca/env.sh\n",
        )
        .unwrap();
        assert_eq!(torque.scheduler, RunScheduler::Pbs);
        assert_eq!(torque.queue.as_deref(), Some("workq"));
        assert_eq!(torque.mail_user.as_deref(), Some("someone@example.org"));
        assert_eq!(torque.cores, Some(24));
        assert_eq!(torque.memory_gb, Some(64));
        assert_eq!(torque.walltime.as_deref(), Some("48:00:00"));
        assert_eq!(torque.orca_load.as_deref(), Some("source /opt/orca/env.sh"));

        let pro = parse_job_script("#PBS -l select=1:ncpus=48:mem=180gb\n").unwrap();
        assert_eq!(pro.cores, Some(48));
        assert_eq!(pro.memory_gb, Some(180));
    }

    #[test]
    fn plain_scripts_are_not_job_scripts() {
        assert!(parse_job_script("#!/bin/bash\ng16 < mol.gjf\n").is_none());
    }
}
