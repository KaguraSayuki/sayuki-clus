use super::SayukiConfig;
use crate::run::{RunBackend, RunOptions};
use crate::sample::{SampleEngine, SampleOptions};
use sayuki_core::{Result, SayukiError};

#[derive(Clone, Debug, Default)]
struct ResourceDefaults {
    jobs: Option<ResourceValue<usize>>,
    cores_per_job: Option<ResourceValue<usize>>,
    max_queue_jobs: Option<ResourceValue<usize>>,
    memory_per_job: Option<ResourceValue<String>>,
    walltime: Option<ResourceValue<String>>,
}

#[derive(Clone, Debug)]
struct ResourceValue<T> {
    value: T,
    source: String,
}

impl ResourceDefaults {
    fn overlay(&mut self, other: Self) {
        if other.jobs.is_some() {
            self.jobs = other.jobs;
        }
        if other.cores_per_job.is_some() {
            self.cores_per_job = other.cores_per_job;
        }
        if other.max_queue_jobs.is_some() {
            self.max_queue_jobs = other.max_queue_jobs;
        }
        if other.memory_per_job.is_some() {
            self.memory_per_job = other.memory_per_job;
        }
        if other.walltime.is_some() {
            self.walltime = other.walltime;
        }
    }
}

// `[resources]` is the user-facing resource layer. It deliberately maps onto
// existing backend-native knobs instead of introducing a second runtime model:
// local `jobs`, scheduler array throttles, backend parallelism such as xTB
// `--parallel` or ORCA `%pal`, and scheduler script resources all stay the
// single sources consumed by the execution layer. The compatibility checks below
// reject divergent duplicate settings so a task file cannot silently prefer one
// spelling over another.
pub(super) fn apply_to_run(config: &SayukiConfig, options: &mut RunOptions) -> Result<()> {
    let resources = resource_defaults(config, run_resource_sections(&options.backend))?;
    if let Some(value) = resources.jobs {
        ensure_positive_resource(&value.source, value.value)?;
        ensure_usize_compatible(config, "run", &["jobs"], &value.source, value.value)?;
        options.jobs = value.value;
        if !matches!(options.scheduler, crate::run::RunScheduler::Local)
            && matches!(options.scheduler_mode, crate::run::RunSchedulerMode::Array)
            && resources.max_queue_jobs.is_none()
        {
            ensure_usize_compatible(
                config,
                "scheduler",
                &["array_throttle", "throttle", "max_running"],
                &value.source,
                value.value,
            )?;
            options.scheduler_array_throttle = Some(value.value);
        }
    }
    if let Some(value) = resources.cores_per_job {
        ensure_positive_resource(&value.source, value.value)?;
        match &options.backend {
            RunBackend::Xtb => {
                ensure_usize_compatible(config, "xtb", &["parallel"], &value.source, value.value)?;
                options.xtb_parallel = Some(value.value);
            }
            RunBackend::Orca => {
                ensure_usize_compatible(
                    config,
                    "orca",
                    &["pal", "nprocs", "parallel"],
                    &value.source,
                    value.value,
                )?;
                options.orca_pal = Some(value.value);
            }
            RunBackend::Gaussian => {
                ensure_usize_compatible(
                    config,
                    "gaussian",
                    &["nprocshared", "nproc", "parallel", "threads"],
                    &value.source,
                    value.value,
                )?;
                options.gaussian_nprocshared = Some(value.value);
            }
            RunBackend::Generic
            | RunBackend::Mopac
            | RunBackend::Ase
            | RunBackend::Maple
            | RunBackend::OpenBabel => {}
        }
        ensure_usize_compatible(
            config,
            "scheduler",
            &["cpus_per_task", "ncpus", "cores_per_task"],
            &value.source,
            value.value,
        )?;
        options.scheduler_cpus_per_task = Some(value.value);
    }
    if let Some(value) = resources.max_queue_jobs {
        ensure_positive_resource(&value.source, value.value)?;
        ensure_usize_compatible(
            config,
            "scheduler",
            &["array_throttle", "throttle", "max_running"],
            &value.source,
            value.value,
        )?;
        options.scheduler_array_throttle = Some(value.value);
    }
    if let Some(value) = resources.memory_per_job {
        ensure_string_compatible(
            config,
            "scheduler",
            &["mem", "memory"],
            &value.source,
            &value.value,
        )?;
        options.scheduler_mem = Some(value.value);
    }
    if let Some(value) = resources.walltime {
        ensure_string_compatible(
            config,
            "scheduler",
            &["time", "walltime"],
            &value.source,
            &value.value,
        )?;
        options.scheduler_time = Some(value.value);
    }
    Ok(())
}

pub(super) fn apply_to_sample(config: &SayukiConfig, options: &mut SampleOptions) -> Result<()> {
    let resources = resource_defaults(config, sample_resource_sections(options.engine))?;
    if let Some(value) = resources.cores_per_job {
        ensure_positive_resource(&value.source, value.value)?;
        ensure_usize_compatible(
            config,
            "sample",
            &["threads", "t"],
            &value.source,
            value.value,
        )?;
        options.threads = Some(value.value);
    }
    Ok(())
}

// A sampler has no frame scheduler, so nothing else maps its memory and walltime.
// A stage job needs them, and they keep the same conflict rule as run stages: a
// value set in both `[resources]` and `[scheduler]` has to agree.
pub(super) fn sample_job_limits(
    config: &SayukiConfig,
    engine: SampleEngine,
) -> Result<(Option<String>, Option<String>)> {
    let resources = resource_defaults(config, sample_resource_sections(engine))?;
    let mut limits = [None, None];
    for (slot, resource, keys) in [
        (0, resources.memory_per_job, &["mem", "memory"]),
        (1, resources.walltime, &["time", "walltime"]),
    ] {
        limits[slot] = match resource {
            Some(value) => {
                ensure_string_compatible(config, "scheduler", keys, &value.source, &value.value)?;
                Some(value.value)
            }
            None => config.string("scheduler", keys)?,
        };
    }
    let [mem, time] = limits;
    Ok((mem, time))
}

fn resource_defaults(config: &SayukiConfig, sections: &[&str]) -> Result<ResourceDefaults> {
    let mut resources = ResourceDefaults::default();
    for section in sections {
        resources.overlay(resource_section(config, section)?);
    }
    Ok(resources)
}

fn resource_section(config: &SayukiConfig, section: &str) -> Result<ResourceDefaults> {
    Ok(ResourceDefaults {
        jobs: resource_usize(
            config,
            section,
            &["jobs", "local_jobs", "frame_jobs", "workers"],
            "jobs",
        )?,
        cores_per_job: resource_usize(
            config,
            section,
            &[
                "cores_per_job",
                "cores",
                "cpus_per_job",
                "threads_per_job",
                "threads",
                "nprocs",
                "parallel",
            ],
            "cores_per_job",
        )?,
        max_queue_jobs: resource_usize(
            config,
            section,
            &[
                "max_queue_jobs",
                "array_throttle",
                "throttle",
                "max_running",
            ],
            "max_queue_jobs",
        )?,
        memory_per_job: resource_string(
            config,
            section,
            &["memory_per_job", "mem_per_job", "mem", "memory"],
            "memory_per_job",
        )?,
        walltime: resource_string(
            config,
            section,
            &["walltime", "time", "time_per_job", "job_time"],
            "walltime",
        )?,
    })
}

fn resource_usize(
    config: &SayukiConfig,
    section: &str,
    keys: &[&str],
    canonical: &str,
) -> Result<Option<ResourceValue<usize>>> {
    Ok(config.usize(section, keys)?.map(|value| ResourceValue {
        value,
        source: format!("[{}].{}", section, canonical),
    }))
}

fn resource_string(
    config: &SayukiConfig,
    section: &str,
    keys: &[&str],
    canonical: &str,
) -> Result<Option<ResourceValue<String>>> {
    Ok(config.string(section, keys)?.map(|value| ResourceValue {
        value,
        source: format!("[{}].{}", section, canonical),
    }))
}

fn run_resource_sections(backend: &RunBackend) -> &'static [&'static str] {
    match backend {
        RunBackend::Generic => &["resources", "resources.run"],
        RunBackend::Xtb => &["resources", "resources.run", "resources.xtb"],
        RunBackend::Orca => &["resources", "resources.run", "resources.orca"],
        RunBackend::Gaussian => &[
            "resources",
            "resources.run",
            "resources.gaussian",
            "resources.g16",
        ],
        RunBackend::Mopac => &["resources", "resources.run", "resources.mopac"],
        RunBackend::Ase => &["resources", "resources.run", "resources.ase"],
        RunBackend::Maple => &["resources", "resources.run", "resources.maple"],
        RunBackend::OpenBabel => &[
            "resources",
            "resources.run",
            "resources.openbabel",
            "resources.obabel",
        ],
    }
}

fn sample_resource_sections(engine: SampleEngine) -> &'static [&'static str] {
    match engine {
        SampleEngine::Crest => &["resources", "resources.sample", "resources.crest"],
        SampleEngine::AseMd => &[
            "resources",
            "resources.sample",
            "resources.ase",
            "resources.ase-md",
            "resources.ase_sample",
        ],
    }
}

fn ensure_positive_resource(resource_name: &str, value: usize) -> Result<()> {
    if value == 0 {
        return Err(SayukiError::new(format!(
            "{} must be greater than zero",
            resource_name
        )));
    }
    Ok(())
}

fn ensure_usize_compatible(
    config: &SayukiConfig,
    section: &str,
    keys: &[&str],
    resource_name: &str,
    resource_value: usize,
) -> Result<()> {
    if let Some(existing) = config.usize(section, keys)? {
        if existing != resource_value {
            return Err(SayukiError::new(format!(
                "conflicting resource settings: {} = {} but [{}].{} = {}; remove one setting or make the values equal",
                resource_name,
                resource_value,
                section,
                keys.join("|"),
                existing
            )));
        }
    }
    Ok(())
}

fn ensure_string_compatible(
    config: &SayukiConfig,
    section: &str,
    keys: &[&str],
    resource_name: &str,
    resource_value: &str,
) -> Result<()> {
    if let Some(existing) = config.string(section, keys)? {
        if existing != resource_value {
            return Err(SayukiError::new(format!(
                "conflicting resource settings: {} = {:?} but [{}].{} = {:?}; remove one setting or make the values equal",
                resource_name,
                resource_value,
                section,
                keys.join("|"),
                existing
            )));
        }
    }
    Ok(())
}
