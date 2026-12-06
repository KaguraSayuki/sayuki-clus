use super::RunScheduler;
use std::io;
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SchedulerQueueState {
    Running,
    Pending,
    Completed,
    Cancelled,
    Failed,
    Suspended,
    Exiting,
    NotInQueue,
    QueryUnavailable,
    Unknown,
}

impl SchedulerQueueState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Pending => "pending",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
            Self::Suspended => "suspended",
            Self::Exiting => "exiting",
            Self::NotInQueue => "not-in-queue",
            Self::QueryUnavailable => "query-unavailable",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SchedulerQueuePrograms {
    pub slurm: String,
    pub pbs: String,
}

impl Default for SchedulerQueuePrograms {
    fn default() -> Self {
        Self {
            slurm: "squeue".to_string(),
            pbs: "qstat".to_string(),
        }
    }
}

// Queue queries are deliberately best-effort observability, not execution
// control. A shared cluster may lack `squeue`/`qstat` on login nodes, may purge
// completed jobs quickly, or may print site-specific columns. Treat those cases
// as display labels so `status` stays useful offline and never blocks normal
// inspect/collect/retry recovery.
pub fn query_scheduler_queue_state(scheduler: RunScheduler, job_id: &str) -> SchedulerQueueState {
    query_scheduler_queue_state_with_programs(scheduler, job_id, &SchedulerQueuePrograms::default())
}

pub fn query_scheduler_queue_state_with_programs(
    scheduler: RunScheduler,
    job_id: &str,
    programs: &SchedulerQueuePrograms,
) -> SchedulerQueueState {
    let job_id = job_id.trim();
    if job_id.is_empty() {
        return SchedulerQueueState::Unknown;
    }
    match scheduler {
        RunScheduler::Local => SchedulerQueueState::Unknown,
        RunScheduler::Slurm => query_slurm_queue_state(job_id, &programs.slurm),
        RunScheduler::Pbs => query_pbs_queue_state(job_id, &programs.pbs),
    }
}

// What `check` compares a stage's request with. `sinfo -N` prints one line per
// node, so a partition of mixed nodes reports its largest node, the most Slurm can
// still satisfy. Like the queue queries above this is best-effort: no `sinfo`, a
// failing one, or unreadable output gives None, and `sbatch` stays the final word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlurmPartition {
    pub name: String,
    pub is_default: bool,
    pub max_cpus: usize,
    pub max_memory_mb: u64,
}

pub fn query_slurm_partitions() -> Option<Vec<SlurmPartition>> {
    let output = Command::new("sinfo")
        .args(["-h", "-N", "-o", "%P|%c|%m"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let partitions = parse_sinfo_partitions(&String::from_utf8_lossy(&output.stdout));
    (!partitions.is_empty()).then_some(partitions)
}

pub(crate) fn parse_sinfo_partitions(text: &str) -> Vec<SlurmPartition> {
    let mut partitions: Vec<SlurmPartition> = Vec::new();
    for line in text.lines() {
        let fields = line.trim().split('|').collect::<Vec<_>>();
        let [name, cpus, memory] = fields[..] else {
            continue;
        };
        let (Ok(cpus), Ok(memory)) = (
            cpus.trim_end_matches('+').parse::<usize>(),
            memory.trim_end_matches('+').parse::<u64>(),
        ) else {
            continue;
        };
        let is_default = name.ends_with('*');
        let name = name.trim_end_matches('*');
        match partitions.iter_mut().find(|known| known.name == name) {
            Some(known) => {
                known.max_cpus = known.max_cpus.max(cpus);
                known.max_memory_mb = known.max_memory_mb.max(memory);
            }
            None => partitions.push(SlurmPartition {
                name: name.to_string(),
                is_default,
                max_cpus: cpus,
                max_memory_mb: memory,
            }),
        }
    }
    partitions
}

pub fn normalize_scheduler_queue_state(raw: &str) -> SchedulerQueueState {
    match raw.trim().to_ascii_uppercase().replace('-', "_").as_str() {
        "R" | "RUNNING" | "CG" | "COMPLETING" | "CONFIGURING" => SchedulerQueueState::Running,
        "PD" | "PENDING" | "Q" | "QUEUED" | "H" | "HELD" | "W" | "WAITING" => {
            SchedulerQueueState::Pending
        }
        "CD" | "COMPLETED" | "C" => SchedulerQueueState::Completed,
        "CA" | "CANCELLED" | "CANCELED" => SchedulerQueueState::Cancelled,
        "F" | "FAILED" | "TO" | "TIMEOUT" | "NF" | "NODE_FAIL" | "OOM" | "OUT_OF_MEMORY" => {
            SchedulerQueueState::Failed
        }
        "S" | "SUSPENDED" => SchedulerQueueState::Suspended,
        "E" | "EXITING" => SchedulerQueueState::Exiting,
        _ => SchedulerQueueState::Unknown,
    }
}

fn query_slurm_queue_state(job_id: &str, program: &str) -> SchedulerQueueState {
    let output = match Command::new(program)
        .args(["-h", "-j", job_id, "-o", "%T"])
        .output()
    {
        Ok(output) => output,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return SchedulerQueueState::QueryUnavailable;
        }
        Err(_) => return SchedulerQueueState::QueryUnavailable,
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        return if looks_like_missing_job(&stdout) || looks_like_missing_job(&stderr) {
            SchedulerQueueState::NotInQueue
        } else {
            SchedulerQueueState::QueryUnavailable
        };
    }
    let Some(line) = first_nonempty_line(&stdout) else {
        return SchedulerQueueState::NotInQueue;
    };
    normalize_scheduler_queue_state(line)
}

fn query_pbs_queue_state(job_id: &str, program: &str) -> SchedulerQueueState {
    let full = match Command::new(program).args(["-f", job_id]).output() {
        Ok(output) => output,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return SchedulerQueueState::QueryUnavailable;
        }
        Err(_) => return SchedulerQueueState::QueryUnavailable,
    };
    let full_stdout = String::from_utf8_lossy(&full.stdout);
    if full.status.success() {
        if let Some(state) = parse_pbs_full_state(&full_stdout) {
            return state;
        }
        return SchedulerQueueState::Unknown;
    }

    let plain = match Command::new(program).arg(job_id).output() {
        Ok(output) => output,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return SchedulerQueueState::QueryUnavailable;
        }
        Err(_) => return SchedulerQueueState::QueryUnavailable,
    };
    let plain_stdout = String::from_utf8_lossy(&plain.stdout);
    let plain_stderr = String::from_utf8_lossy(&plain.stderr);
    if !plain.status.success() {
        return if looks_like_missing_job(&plain_stdout) || looks_like_missing_job(&plain_stderr) {
            SchedulerQueueState::NotInQueue
        } else {
            SchedulerQueueState::QueryUnavailable
        };
    }
    parse_pbs_plain_state(&plain_stdout).unwrap_or(SchedulerQueueState::Unknown)
}

pub(crate) fn parse_pbs_full_state(text: &str) -> Option<SchedulerQueueState> {
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "job_state" {
            return Some(normalize_scheduler_queue_state(value));
        }
    }
    None
}

pub(crate) fn parse_pbs_plain_state(text: &str) -> Option<SchedulerQueueState> {
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        if line.to_ascii_lowercase().contains("job id") || line.starts_with("---") {
            continue;
        }
        let tokens = line.split_whitespace().collect::<Vec<_>>();
        for token in tokens.iter().rev() {
            let state = normalize_scheduler_queue_state(token);
            if state != SchedulerQueueState::Unknown {
                return Some(state);
            }
        }
    }
    None
}

fn first_nonempty_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

fn looks_like_missing_job(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("invalid job")
        || lower.contains("unknown job")
        || lower.contains("unknown job id")
        || lower.contains("not found")
        || lower.contains("does not exist")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn missing_program(label: &str) -> String {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("sayuki-missing-{}-{}", label, stamp))
            .to_string_lossy()
            .to_string()
    }

    #[test]
    fn normalizes_slurm_and_pbs_queue_states() {
        assert_eq!(
            normalize_scheduler_queue_state("RUNNING"),
            SchedulerQueueState::Running
        );
        assert_eq!(
            normalize_scheduler_queue_state("PD"),
            SchedulerQueueState::Pending
        );
        assert_eq!(
            normalize_scheduler_queue_state("job_state = R"),
            SchedulerQueueState::Unknown
        );
        assert_eq!(
            parse_pbs_full_state("job_state = Q\n"),
            Some(SchedulerQueueState::Pending)
        );
        assert_eq!(
            parse_pbs_plain_state("123.server job user 00:00:00 R queue\n"),
            Some(SchedulerQueueState::Running)
        );
    }

    #[test]
    fn missing_query_command_degrades_to_query_unavailable() {
        let programs = SchedulerQueuePrograms {
            slurm: missing_program("squeue"),
            pbs: missing_program("qstat"),
        };
        assert_eq!(
            query_scheduler_queue_state_with_programs(RunScheduler::Slurm, "42", &programs),
            SchedulerQueueState::QueryUnavailable
        );
        assert_eq!(
            query_scheduler_queue_state_with_programs(RunScheduler::Pbs, "42", &programs),
            SchedulerQueueState::QueryUnavailable
        );
    }

    #[test]
    fn failing_query_command_degrades_to_query_unavailable() {
        if !Path::new("/bin/false").exists() {
            return;
        }
        let programs = SchedulerQueuePrograms {
            slurm: "/bin/false".to_string(),
            pbs: "/bin/false".to_string(),
        };
        assert_eq!(
            query_scheduler_queue_state_with_programs(RunScheduler::Slurm, "42", &programs),
            SchedulerQueueState::QueryUnavailable
        );
        assert_eq!(
            query_scheduler_queue_state_with_programs(RunScheduler::Pbs, "42", &programs),
            SchedulerQueueState::QueryUnavailable
        );
    }

    #[test]
    fn sinfo_partitions_keep_the_largest_node_and_the_default_mark() {
        let text = "cpu*|24|192000\ncpu*|48|384000\ngpu|16+|96000\nnoise\nbad|x|1\n";
        assert_eq!(
            parse_sinfo_partitions(text),
            vec![
                SlurmPartition {
                    name: "cpu".to_string(),
                    is_default: true,
                    max_cpus: 48,
                    max_memory_mb: 384000,
                },
                SlurmPartition {
                    name: "gpu".to_string(),
                    is_default: false,
                    max_cpus: 16,
                    max_memory_mb: 96000,
                },
            ]
        );
    }

    #[test]
    fn pbs_plain_parser_ignores_headers() {
        let text = "Job id            Name             User              Time Use S Queue\n---------------  ---------------  ---------------  -------- - -----\n123.server       opt              alice             00:00:01 Q workq\n";
        assert_eq!(
            parse_pbs_plain_state(text),
            Some(SchedulerQueueState::Pending)
        );
        let _ = fs::remove_file(missing_program("unused"));
    }
}
