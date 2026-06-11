use sayuki_clus::config::SayukiConfig;
use sayuki_clus::generate::RotorMode;
use sayuki_clus::isostat::TopologyMode;
use sayuki_clus::run::{EnergyUnit, RunBackend};
use sayuki_clus::{Result, SayukiError};
use std::path::PathBuf;

// The hand-written parser advances before reading option values; keep that
// convention stable while command parsers are split into smaller modules.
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
// overriding task-file defaults exactly as they did before the refactor.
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

pub(crate) fn parse_backend(raw: &str) -> Result<RunBackend> {
    RunBackend::parse_name(raw).map_err(|_| {
        SayukiError::new(format!(
            "--backend expects generic, xtb, orca, gaussian, mopac, ase, maple, or openbabel, got {}",
            raw
        ))
    })
}

// These rotor aliases are kept for CLI compatibility with early gentor builds.
pub(crate) fn parse_rotor_mode(raw: &str) -> Result<RotorMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "simple" | "legacy" | "loose" => Ok(RotorMode::Simple),
        "chemical" | "chem" | "strict" => Ok(RotorMode::Chemical),
        other => Err(SayukiError::new(format!(
            "--rotor-mode expects simple or chemical, got {}",
            other
        ))),
    }
}

pub(crate) fn parse_energy_unit(raw: &str) -> Result<EnergyUnit> {
    EnergyUnit::parse_label(raw).map_err(|_| {
        SayukiError::new(format!(
            "--energy-unit expects hartree, kcal/mol, kj/mol, or ev, got {}",
            raw
        ))
    })
}

// Boolean-like words stay CLI-only aliases for --topology-check.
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
