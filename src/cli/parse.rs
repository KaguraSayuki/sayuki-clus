use sayuki_clus::config::SayukiConfig;
use sayuki_clus::generate::RotorMode;
use sayuki_clus::isostat::TopologyMode;
use sayuki_clus::run::{EnergyUnit, RunBackend};
use sayuki_clus::{Result, SayukiError};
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

pub(crate) fn parse_f64(raw: &str, name: &str) -> Result<f64> {
    raw.parse::<f64>()
        .map_err(|_| SayukiError::new(format!("{} expects a number, got {}", name, raw)))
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
