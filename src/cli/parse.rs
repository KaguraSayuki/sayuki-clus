use sayuki_core::{Result, SayukiError};
use sayuki_engine::config::SayukiConfig;
use sayuki_engine::generate::RotorMode;
use sayuki_engine::isostat::TopologyMode;
use sayuki_engine::run::{EnergyUnit, RunBackend, RunOptions};
use sayuki_engine::sample::SampleOptions;
use std::path::PathBuf;

// Helpers in this module are intentionally small and dependency-free. They are
// the temporary spine for the hand-written CLI parser while command families
// move out of main.rs; replacing them with clap or another parser should be a
// separate behavior-tested change, not part of the module split.

// The hand-written parser advances before reading option values; keep that
// convention stable because every command loop increments the same index after
// each match arm. Changing that contract can silently skip the next option.
pub(crate) fn parse_value(args: &[String], index: &mut usize, name: &str) -> Result<String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| SayukiError::new(format!("{} requires a value", name)))
}

pub(crate) fn config_path_arg(args: &[String]) -> Result<Option<PathBuf>> {
    let mut index = 0usize;
    while index < args.len() {
        if args[index] == "--config" {
            index += 1;
            let value = args
                .get(index)
                .cloned()
                .ok_or_else(|| SayukiError::new("--config requires a value"))?;
            return Ok(Some(PathBuf::from(value)));
        }
        index += 1;
    }
    Ok(None)
}

// Config is loaded before command-specific loops so later CLI flags keep
// overriding task-file defaults exactly as they did before the refactor. This
// is the main config-first precedence rule for workflow, run, sample, thermo,
// and generator commands.
pub(crate) fn load_config_arg(args: &[String]) -> Result<Option<SayukiConfig>> {
    config_path_arg(args)?.map(SayukiConfig::load).transpose()
}

// Resource config is the one layer whose section depends on the final CLI
// backend/engine. Command parsers mark only resource-backed fields while doing
// their ordinary single pass; these helpers apply the active resource section
// afterward and restore explicit CLI values. This preserves config-first
// per-setting precedence without a second raw-token scan that could mistake an
// option value such as `--command --backend` for a real selector.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RunResourceCliOverrides {
    pub(crate) jobs: bool,
    pub(crate) xtb_parallel: bool,
    pub(crate) orca_pal: bool,
    pub(crate) gaussian_nprocshared: bool,
    pub(crate) scheduler_array_throttle: bool,
    pub(crate) scheduler_time: bool,
    pub(crate) scheduler_mem: bool,
    pub(crate) scheduler_cpus_per_task: bool,
}

impl RunResourceCliOverrides {
    pub(crate) fn apply(self, config: &SayukiConfig, options: &mut RunOptions) -> Result<()> {
        let jobs = options.jobs;
        let xtb_parallel = options.xtb_parallel;
        let orca_pal = options.orca_pal;
        let gaussian_nprocshared = options.gaussian_nprocshared;
        let scheduler_array_throttle = options.scheduler_array_throttle;
        let scheduler_time = options.scheduler_time.clone();
        let scheduler_mem = options.scheduler_mem.clone();
        let scheduler_cpus_per_task = options.scheduler_cpus_per_task;

        config.apply_run_active_resources(options)?;
        if self.jobs {
            options.jobs = jobs;
        }
        if self.xtb_parallel {
            options.xtb_parallel = xtb_parallel;
        }
        if self.orca_pal {
            options.orca_pal = orca_pal;
        }
        if self.gaussian_nprocshared {
            options.gaussian_nprocshared = gaussian_nprocshared;
        }
        if self.scheduler_array_throttle {
            options.scheduler_array_throttle = scheduler_array_throttle;
        }
        if self.scheduler_time {
            options.scheduler_time = scheduler_time;
        }
        if self.scheduler_mem {
            options.scheduler_mem = scheduler_mem;
        }
        if self.scheduler_cpus_per_task {
            options.scheduler_cpus_per_task = scheduler_cpus_per_task;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SampleResourceCliOverrides {
    pub(crate) threads: bool,
}

impl SampleResourceCliOverrides {
    pub(crate) fn apply(self, config: &SayukiConfig, options: &mut SampleOptions) -> Result<()> {
        let threads = options.threads;
        config.apply_sample_active_resources(options)?;
        if self.threads {
            options.threads = threads;
        }
        Ok(())
    }
}

pub(crate) fn parse_f64(raw: &str, name: &str) -> Result<f64> {
    let value = raw
        .parse::<f64>()
        .map_err(|_| SayukiError::new(format!("{} expects a number, got {}", name, raw)))?;
    // Rust intentionally parses NaN and infinities as valid f64 values. They
    // are never meaningful CLI settings here and can bypass ordinary range
    // comparisons, so reject them at the shared parser boundary.
    if !value.is_finite() {
        return Err(SayukiError::new(format!(
            "{} expects a finite number, got {}",
            name, raw
        )));
    }
    Ok(value)
}

pub(crate) fn parse_usize(raw: &str, name: &str) -> Result<usize> {
    raw.parse::<usize>()
        .map_err(|_| SayukiError::new(format!("{} expects an integer, got {}", name, raw)))
}

pub(crate) fn parse_u64(raw: &str, name: &str) -> Result<u64> {
    raw.parse::<u64>()
        .map_err(|_| SayukiError::new(format!("{} expects an integer, got {}", name, raw)))
}

pub(crate) fn parse_i32(raw: &str, name: &str) -> Result<i32> {
    raw.parse::<i32>()
        .map_err(|_| SayukiError::new(format!("{} expects an integer, got {}", name, raw)))
}

// Backend names ultimately belong to the run module, but the user-facing error
// wording lives here with the CLI parser. Keep this list aligned with help text
// whenever a backend preset is added or removed.
pub(crate) fn parse_backend(raw: &str) -> Result<RunBackend> {
    RunBackend::parse_name(raw).map_err(|_| {
        SayukiError::new(format!(
            "--backend expects generic, xtb, orca, gaussian, mopac, ase, maple, or openbabel, got {}",
            raw
        ))
    })
}

// These rotor aliases are CLI compatibility shims for early gentor builds. The
// public documentation should prefer "simple", "rdkit-like", "rdkit-strict",
// and "chemical"; the extra names remain accepted so older wrapper scripts keep
// working. Keep "strict" mapped to the historical SayukiClus chemical mode
// rather than RDKit strict, because some private wrappers used it before
// `rdkit-strict` existed.
pub(crate) fn parse_rotor_mode(raw: &str) -> Result<RotorMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "simple" | "legacy" | "loose" => Ok(RotorMode::Simple),
        "rdkit-like" | "rdkit" | "rdkitlike" | "smarts-like" | "smartslike" => {
            Ok(RotorMode::RdkitLike)
        }
        "rdkit-strict" | "rdkitstrict" | "strict-rdkit" | "strict-rdkit-like"
        | "rdkit-strict-like" => Ok(RotorMode::RdkitStrict),
        "chemical" | "chem" | "strict" => Ok(RotorMode::Chemical),
        other => Err(SayukiError::new(format!(
            "--rotor-mode expects simple, rdkit-like, rdkit-strict, or chemical, got {}",
            other
        ))),
    }
}

// EnergyUnit::parse_label is shared by backend logic, while this wrapper keeps
// the diagnostic phrasing stable for CLI users.
pub(crate) fn parse_energy_unit(raw: &str) -> Result<EnergyUnit> {
    EnergyUnit::parse_label(raw).map_err(|_| {
        SayukiError::new(format!(
            "--energy-unit expects hartree, kcal/mol, kj/mol, or ev, got {}",
            raw
        ))
    })
}

// Boolean-like words stay CLI-only aliases for --topology-check. Config files
// should continue using the explicit topology mode names so task files remain
// clear when read later.
pub(crate) fn parse_on_off(raw: &str, flag: &str) -> Result<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" => Ok(true),
        "off" | "false" | "no" => Ok(false),
        other => Err(SayukiError::new(format!(
            "{} expects on or off, got {}",
            flag, other
        ))),
    }
}

pub(crate) fn parse_topology_mode(raw: &str) -> Result<TopologyMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "false" | "no" => Ok(TopologyMode::Off),
        "filter" | "on" | "true" | "yes" => Ok(TopologyMode::Filter),
        other => Err(SayukiError::new(format!(
            "--topology-check expects off or filter, got {}",
            other
        ))),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WorkflowSource {
    Run,
    Sample,
    Isostat,
    Thermo,
}

impl WorkflowSource {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Sample => "sample",
            Self::Isostat => "isostat",
            Self::Thermo => "thermo",
        }
    }
}

// Workflow source aliases are a CLI convenience layer. Keep canonical config
// values simple, but accept older or more descriptive command-line wording so
// wrapper scripts and dry-run habits do not break during parser refactors.
pub(crate) fn parse_workflow_source(raw: &str) -> Result<WorkflowSource> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "run" | "runner" | "frames" | "frame" => Ok(WorkflowSource::Run),
        "sample" | "sampling" | "crest" => Ok(WorkflowSource::Sample),
        "isostat" | "cluster" | "sort" | "postprocess" | "post-process" => {
            Ok(WorkflowSource::Isostat)
        }
        "thermo" | "shermo" | "free-energy" | "freeenergy" => Ok(WorkflowSource::Thermo),
        other => Err(SayukiError::new(format!(
            "--source expects run, sample, isostat, or thermo, got {}",
            other
        ))),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GenerateStageKind {
    Gentor,
    Genmer,
}

// Project stage commands are stored as short strings in `sayuki.project.toml`,
// so they need the same compatibility layer as the interactive CLI. The docs
// now teach `seed torsion` and `seed assemble`, but older projects may still
// contain `generate gentor` / `generate genmer`, and some users naturally write
// the shorter `gen` family alias. Keep this parser intentionally narrow:
// project stages can dispatch the generator family, while all generator
// options continue to live in the referenced task TOML.
pub(crate) fn parse_generate_stage_command(words: &[&str]) -> Option<GenerateStageKind> {
    let [family, subcommand] = words else {
        return None;
    };
    if !matches!(*family, "seed" | "gen" | "generate") {
        return None;
    }
    match *subcommand {
        "torsion" | "gentor" | "torsions" => Some(GenerateStageKind::Gentor),
        "assemble" | "genmer" | "cluster" => Some(GenerateStageKind::Genmer),
        _ => None,
    }
}

// XYZ comment metadata is often typed by hand in examples and shell wrappers.
// Accept both comma and whitespace separators so `--energy-key E,G` and
// `--energy-key "E G"` stay equivalent.
pub(crate) fn split_energy_keys(raw: &str) -> Vec<String> {
    raw.replace(',', " ")
        .split_whitespace()
        .map(|item| item.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_point_options_reject_non_finite_values() {
        assert_eq!(parse_f64("-1.25", "--value").unwrap(), -1.25);
        for raw in ["NaN", "inf", "-inf"] {
            let error = parse_f64(raw, "--value").unwrap_err();
            assert!(error.to_string().contains("finite number"));
        }
    }
}
