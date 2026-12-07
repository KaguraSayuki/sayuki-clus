use crate::coordinates::read_coordinate_frames;
use crate::text_file::read_user_text;
use crate::xyz::{crest_comment_energy, read_xyz, write_plain_xyz, Frame};
use sayuki_core::{Result, SayukiError};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

mod ase;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SampleEngine {
    Crest,
    AseMd,
}

impl SampleEngine {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Crest => "crest",
            Self::AseMd => "ase-md",
        }
    }

    fn display_name(self) -> &'static str {
        match self {
            Self::Crest => "CREST",
            Self::AseMd => "ASE-MD",
        }
    }
}

pub fn parse_sample_engine(raw: &str) -> Result<SampleEngine> {
    match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "crest" => Ok(SampleEngine::Crest),
        "ase" | "ase-md" | "ase-sample" | "ase-sampling" => Ok(SampleEngine::AseMd),
        other => Err(SayukiError::new(format!(
            "sample engine expects crest or ase-md, got {}",
            other
        ))),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SampleCollect {
    Conformers,
    Rotamers,
    Both,
}

impl SampleCollect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Conformers => "conformers",
            Self::Rotamers => "rotamers",
            Self::Both => "both",
        }
    }

    fn includes(self, kind: SampleOutputKind) -> bool {
        matches!(
            (self, kind),
            (Self::Conformers, SampleOutputKind::Conformers)
                | (Self::Rotamers, SampleOutputKind::Rotamers)
                | (Self::Both, _)
        )
    }

    fn specs(self) -> Vec<SampleCollectSpec> {
        match self {
            Self::Conformers => vec![SampleCollectSpec::conformers()],
            Self::Rotamers => vec![SampleCollectSpec::rotamers()],
            Self::Both => vec![
                SampleCollectSpec::conformers(),
                SampleCollectSpec::rotamers(),
            ],
        }
    }
}

pub fn parse_sample_collect(raw: &str) -> Result<SampleCollect> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "conformers" | "conformer" | "conf" => Ok(SampleCollect::Conformers),
        "rotamers" | "rotamer" | "rot" => Ok(SampleCollect::Rotamers),
        "both" | "all" => Ok(SampleCollect::Both),
        other => Err(SayukiError::new(format!(
            "sample collect expects conformers, rotamers, or both, got {}",
            other
        ))),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SampleOutputKind {
    Conformers,
    Rotamers,
}

impl SampleOutputKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Conformers => "conformers",
            Self::Rotamers => "rotamers",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SampleCollectSpec {
    pub kind: SampleOutputKind,
    pub file_name: &'static str,
}

impl SampleCollectSpec {
    fn conformers() -> Self {
        Self {
            kind: SampleOutputKind::Conformers,
            file_name: "crest_conformers.xyz",
        }
    }

    fn rotamers() -> Self {
        Self {
            kind: SampleOutputKind::Rotamers,
            file_name: "crest_rotamers.xyz",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SampleCollectPath {
    pub kind: SampleOutputKind,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SampleSplitOutput {
    pub kind: SampleOutputKind,
    pub path: PathBuf,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CrestRuntype {
    V3,
    V4,
    Nci,
    Entropy,
    Screen,
    Mdopt,
}

impl CrestRuntype {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::V3 => "v3",
            Self::V4 => "v4",
            Self::Nci => "nci",
            Self::Entropy => "entropy",
            Self::Screen => "screen",
            Self::Mdopt => "mdopt",
        }
    }

    fn flag(self) -> &'static str {
        match self {
            Self::V3 => "--v3",
            Self::V4 => "--v4",
            Self::Nci => "--nci",
            Self::Entropy => "--entropy",
            Self::Screen => "--screen",
            Self::Mdopt => "--mdopt",
        }
    }

    fn consumes_input_file(self) -> bool {
        matches!(self, Self::Screen | Self::Mdopt)
    }
}

pub fn parse_crest_runtype(raw: &str) -> Result<CrestRuntype> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "v3" => Ok(CrestRuntype::V3),
        "v4" => Ok(CrestRuntype::V4),
        "nci" => Ok(CrestRuntype::Nci),
        "entropy" => Ok(CrestRuntype::Entropy),
        "screen" => Ok(CrestRuntype::Screen),
        "mdopt" => Ok(CrestRuntype::Mdopt),
        other => Err(SayukiError::new(format!(
            "CREST runtype expects v3, v4, nci, entropy, screen, or mdopt, got {}",
            other
        ))),
    }
}

#[derive(Clone, Debug)]
pub struct SampleOptions {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub work_root: Option<PathBuf>,
    pub engine: SampleEngine,
    pub sample_setup: String,
    pub crest_bin: String,
    pub crest_setup: String,
    pub crest_args: String,
    pub crest_input: Option<PathBuf>,
    pub crest_cinp: Option<PathBuf>,
    pub crest_fix_atoms: Option<String>,
    pub crest_constrain_atoms: Option<String>,
    pub crest_constraint_force_constant: Option<f64>,
    pub crest_wall: Option<String>,
    pub crest_wall_atoms: Option<String>,
    pub crest_wall_potential: String,
    pub crest_cma: bool,
    pub crest_runtype: Option<CrestRuntype>,
    pub crest_mtd_routes: Option<usize>,
    pub crest_threads_per_route: Option<usize>,
    pub ase_python: String,
    pub ase_setup: String,
    pub ase_sample_setup: String,
    pub ase_script: Option<PathBuf>,
    pub ase_sample_output: String,
    pub ase_args: String,
    pub ase_temperature_kelvin: Option<f64>,
    pub ase_timestep_fs: Option<f64>,
    pub ase_friction: Option<f64>,
    pub ase_model: Option<String>,
    pub ase_seed: Option<u64>,
    pub ase_device: Option<String>,
    pub sample_stride: usize,
    pub threads: Option<usize>,
    pub charge: Option<i32>,
    pub uhf: Option<i32>,
    pub collect: SampleCollect,
    pub conformers_output_path: Option<PathBuf>,
    pub rotamers_output_path: Option<PathBuf>,
    pub dry_run: bool,
    pub resume: bool,
    /// Collect what an earlier sampler run left in the work directory, and
    /// never start the sampler. `dev workflow --scheduler-collect` on a sample
    /// source sets this: the scheduler job already ran CREST on a compute node,
    /// and starting it again here would run a whole conformer search on the
    /// login node, unseen, and overwrite the job's ensemble. Missing sampler
    /// output is an error.
    pub collect_only: bool,
    pub keepdir: bool,
}

impl Default for SampleOptions {
    fn default() -> Self {
        Self {
            input_path: PathBuf::from("input.xyz"),
            output_path: PathBuf::from("sampled.xyz"),
            work_root: None,
            engine: SampleEngine::Crest,
            sample_setup: String::new(),
            crest_bin: "crest".to_string(),
            crest_setup: String::new(),
            crest_args: String::new(),
            crest_input: None,
            crest_cinp: None,
            crest_fix_atoms: None,
            crest_constrain_atoms: None,
            crest_constraint_force_constant: None,
            crest_wall: None,
            crest_wall_atoms: None,
            crest_wall_potential: "logfermi".to_string(),
            crest_cma: false,
            crest_runtype: None,
            crest_mtd_routes: None,
            crest_threads_per_route: None,
            ase_python: "python3".to_string(),
            ase_setup: String::new(),
            ase_sample_setup: String::new(),
            ase_script: None,
            ase_sample_output: "ase_sampled.xyz".to_string(),
            ase_args: String::new(),
            ase_temperature_kelvin: None,
            ase_timestep_fs: None,
            ase_friction: None,
            ase_model: None,
            ase_seed: None,
            ase_device: None,
            sample_stride: 1,
            threads: None,
            charge: None,
            uhf: None,
            collect: SampleCollect::Conformers,
            conformers_output_path: None,
            rotamers_output_path: None,
            dry_run: false,
            resume: false,
            collect_only: false,
            keepdir: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SamplePlan {
    pub engine: SampleEngine,
    pub workdir: PathBuf,
    pub input_path: PathBuf,
    pub input_copy: PathBuf,
    pub crest_input_path: Option<PathBuf>,
    pub crest_input_copy: Option<PathBuf>,
    pub crest_cinp_path: Option<PathBuf>,
    pub crest_cinp_copy: Option<PathBuf>,
    pub crest_cinp_generated: Option<String>,
    pub ase_script_path: Option<PathBuf>,
    pub ase_script_copy: Option<PathBuf>,
    pub output_path: PathBuf,
    pub command: String,
    pub runtype: Option<CrestRuntype>,
    pub collect: SampleCollect,
    pub sample_stride: usize,
    pub collect_paths: Vec<SampleCollectPath>,
    pub split_outputs: Vec<SampleSplitOutput>,
}

#[derive(Clone, Debug)]
pub struct SampleResult {
    pub workdir: PathBuf,
    pub output_path: PathBuf,
    pub command: String,
    pub status: i32,
    pub reused: bool,
    pub frame_count: usize,
    pub collected_paths: Vec<PathBuf>,
    pub split_outputs: Vec<SampleSplitOutput>,
}

const CREST_INPUT_COPY_NAME: &str = "crest-input.toml";
const CREST_CINP_COPY_NAME: &str = "crest-constraints.inp";

fn timestamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{}-{}", now, std::process::id())
}

fn default_work_root() -> PathBuf {
    PathBuf::from(".sayukiclus").join(format!("sample-{}", timestamp()))
}

fn default_split_output_path(output_path: &Path, kind: SampleOutputKind) -> PathBuf {
    let stem = output_path
        .file_stem()
        .and_then(|item| item.to_str())
        .filter(|item| !item.is_empty())
        .unwrap_or("sampled");
    let extension = output_path
        .extension()
        .and_then(|item| item.to_str())
        .filter(|item| !item.is_empty())
        .unwrap_or("xyz");
    let file_name = format!("{}.{}.{}", stem, kind.as_str(), extension);
    output_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(|parent| parent.join(&file_name))
        .unwrap_or_else(|| PathBuf::from(file_name))
}

fn run_shell_command(command: &str, cwd: &Path) -> Result<(i32, String)> {
    #[cfg(windows)]
    let output = Command::new("cmd")
        .arg("/C")
        .arg(command)
        .current_dir(cwd)
        .output()?;
    #[cfg(not(windows))]
    let output = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(cwd)
        .output()?;

    let mut log = String::new();
    log.push_str(&String::from_utf8_lossy(&output.stdout));
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok((output.status.code().unwrap_or(-1), log))
}

fn push_flag(command: &mut String, flag: &str) {
    command.push(' ');
    command.push_str(flag);
}

fn push_value(command: &mut String, flag: &str, value: impl ToString) {
    push_flag(command, flag);
    command.push(' ');
    command.push_str(&value.to_string());
}

fn shell_word(raw: &str) -> String {
    if raw.chars().all(|ch| {
        ch.is_ascii_alphanumeric()
            || matches!(ch, '_' | '-' | '.' | '/' | ':' | '+' | '=' | ',' | '@')
    }) {
        return raw.to_string();
    }
    format!("'{}'", raw.replace('\'', "'\\''"))
}

fn push_env(command: &mut String, key: &str, value: impl ToString) {
    if !command.is_empty() {
        command.push(' ');
    }
    command.push_str(key);
    command.push('=');
    command.push_str(&shell_word(&value.to_string()));
}

fn normalize_crest_atom_list(raw: &str, label: &str) -> Result<String> {
    let mut tokens = Vec::new();
    for token in raw.replace(',', " ").split_whitespace() {
        if let Some((start, end)) = token.split_once('-') {
            let start = parse_positive_atom_index(start, label)?;
            let end = parse_positive_atom_index(end, label)?;
            if end < start {
                return Err(SayukiError::new(format!(
                    "{} atom range {} must be ascending",
                    label, token
                )));
            }
            for index in start..=end {
                tokens.push(index.to_string());
            }
        } else {
            tokens.push(parse_positive_atom_index(token, label)?.to_string());
        }
    }
    if tokens.is_empty() {
        return Err(SayukiError::new(format!("{} atom list is empty", label)));
    }
    Ok(tokens.join(","))
}

fn parse_positive_atom_index(raw: &str, label: &str) -> Result<usize> {
    let value = raw.trim().parse::<usize>().map_err(|_| {
        SayukiError::new(format!(
            "{} atom list expects positive integers or ranges, got {}",
            label, raw
        ))
    })?;
    if value == 0 {
        return Err(SayukiError::new(format!(
            "{} atom indices are 1-based and must be positive",
            label
        )));
    }
    Ok(value)
}

fn normalize_crest_wall_atoms(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("all") {
        Ok("all".to_string())
    } else {
        normalize_crest_atom_list(trimmed, "CREST wall atoms")
    }
}

fn normalize_crest_wall_radius(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("auto") {
        return Ok("auto".to_string());
    }
    let value = trimmed.parse::<f64>().map_err(|_| {
        SayukiError::new(format!(
            "CREST wall radius expects auto or a positive Bohr value, got {}",
            raw
        ))
    })?;
    if !value.is_finite() || value <= 0.0 {
        return Err(SayukiError::new(
            "CREST wall radius must be positive and finite when numeric",
        ));
    }
    Ok(trimmed.to_string())
}

fn normalize_crest_keyword(raw: &str, label: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SayukiError::new(format!("{} cannot be empty", label)));
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return Err(SayukiError::new(format!(
            "{} may only contain letters, digits, '-' or '_'",
            label
        )));
    }
    Ok(trimmed.to_string())
}

fn has_generated_crest_cinp_options(options: &SampleOptions) -> bool {
    options.crest_fix_atoms.is_some()
        || options.crest_constrain_atoms.is_some()
        || options.crest_constraint_force_constant.is_some()
        || options.crest_wall.is_some()
        || options.crest_wall_atoms.is_some()
        || options.crest_cma
}

fn generated_crest_cinp_text(options: &SampleOptions) -> Result<Option<String>> {
    if !has_generated_crest_cinp_options(options) {
        return Ok(None);
    }
    if options.crest_wall_atoms.is_some() && options.crest_wall.is_none() {
        return Err(SayukiError::new(
            "--crest-wall-atoms requires --crest-wall so the wall shape is explicit",
        ));
    }
    if options.crest_constraint_force_constant.is_some() && options.crest_constrain_atoms.is_none()
    {
        return Err(SayukiError::new(
            "--crest-force-constant requires --crest-constrain-atoms",
        ));
    }

    let mut blocks = Vec::new();
    if let Some(atoms) = &options.crest_fix_atoms {
        blocks.push(format!(
            "$fix\n   atoms: {}\n$end",
            normalize_crest_atom_list(atoms, "CREST fixed atoms")?
        ));
    }
    if options.crest_constrain_atoms.is_some() || options.crest_constraint_force_constant.is_some()
    {
        let mut lines = vec!["$constrain".to_string()];
        if let Some(value) = options.crest_constraint_force_constant {
            if value <= 0.0 {
                return Err(SayukiError::new(
                    "CREST constraint force constant must be positive",
                ));
            }
            lines.push(format!("   force constant={}", value));
        }
        if let Some(atoms) = &options.crest_constrain_atoms {
            lines.push(format!(
                "   atoms: {}",
                normalize_crest_atom_list(atoms, "CREST constrained atoms")?
            ));
        }
        lines.push("$end".to_string());
        blocks.push(lines.join("\n"));
    }
    if let Some(radius) = &options.crest_wall {
        let wall = normalize_crest_wall_radius(radius)?;
        let atoms = options
            .crest_wall_atoms
            .as_deref()
            .map(normalize_crest_wall_atoms)
            .transpose()?
            .unwrap_or_else(|| "all".to_string());
        let potential =
            normalize_crest_keyword(&options.crest_wall_potential, "CREST wall potential")?;
        blocks.push(format!(
            "$wall\n   potential={}\n   sphere: {}, {}\n$end",
            potential, wall, atoms
        ));
    }
    if options.crest_cma {
        blocks.push("$cma\n$end".to_string());
    }

    Ok(Some(blocks.join("\n\n") + "\n"))
}

fn resolved_crest_mtd_layout(
    options: &SampleOptions,
) -> Result<(Option<usize>, Option<usize>, Option<usize>)> {
    let routes = options.crest_mtd_routes;
    let per_route = options.crest_threads_per_route;
    let total = options.threads;

    if matches!(routes, Some(0)) {
        return Err(SayukiError::new(
            "CREST mtd_routes must be positive when provided",
        ));
    }
    if matches!(per_route, Some(0)) {
        return Err(SayukiError::new(
            "CREST threads_per_route must be positive when provided",
        ));
    }

    match (routes, per_route, total) {
        (Some(routes), Some(per_route), Some(total)) => {
            let expected = routes.checked_mul(per_route).ok_or_else(|| {
                SayukiError::new("CREST mtd_routes * threads_per_route overflows usize")
            })?;
            if expected != total {
                return Err(SayukiError::new(format!(
                    "CREST mtd_routes ({}) * threads_per_route ({}) = {}, but total threads is {}",
                    routes, per_route, expected, total
                )));
            }
            Ok((Some(routes), Some(per_route), Some(total)))
        }
        (Some(routes), Some(per_route), None) => {
            let total = routes.checked_mul(per_route).ok_or_else(|| {
                SayukiError::new("CREST mtd_routes * threads_per_route overflows usize")
            })?;
            Ok((Some(routes), Some(per_route), Some(total)))
        }
        (Some(routes), None, Some(total)) => {
            if total % routes != 0 {
                return Err(SayukiError::new(format!(
                    "CREST total threads ({}) must be divisible by mtd_routes ({})",
                    total, routes
                )));
            }
            Ok((Some(routes), Some(total / routes), Some(total)))
        }
        (None, Some(per_route), Some(total)) => {
            if total % per_route != 0 {
                return Err(SayukiError::new(format!(
                    "CREST total threads ({}) must be divisible by threads_per_route ({})",
                    total, per_route
                )));
            }
            Ok((Some(total / per_route), Some(per_route), Some(total)))
        }
        (None, None, Some(total)) => Ok((None, None, Some(total))),
        (None, None, None) => Ok((None, None, None)),
        (Some(_), None, None) => Err(SayukiError::new(
            "CREST mtd_routes requires threads_per_route or total threads",
        )),
        (None, Some(_), None) => Err(SayukiError::new(
            "CREST threads_per_route requires mtd_routes or total threads",
        )),
    }
}

fn build_crest_command(options: &SampleOptions, has_generated_cinp: bool) -> Result<String> {
    let bin = options.crest_bin.trim();
    if bin.is_empty() {
        return Err(SayukiError::new("--crest-bin cannot be empty"));
    }
    if let Some(0) = options.threads {
        return Err(SayukiError::new("--threads must be positive when provided"));
    }

    let (mtd_routes, threads_per_route, total_threads) = resolved_crest_mtd_layout(options)?;
    let mut command = bin.to_string();
    if let Some(routes) = mtd_routes {
        let mut prefixed = String::new();
        push_env(&mut prefixed, "SAYUKICLUS_CREST_MTD_ROUTES", routes);
        if let Some(per_route) = threads_per_route {
            push_env(
                &mut prefixed,
                "SAYUKICLUS_CREST_THREADS_PER_ROUTE",
                per_route,
            );
        }
        let total =
            total_threads.expect("CREST MTD layout resolution should provide total threads");
        push_env(&mut prefixed, "SAYUKICLUS_CREST_TOTAL_THREADS", total);
        prefixed.push(' ');
        prefixed.push_str(&command);
        command = prefixed;
    }
    match options.crest_runtype {
        Some(runtype) if runtype.consumes_input_file() => {
            push_value(&mut command, runtype.flag(), "input.xyz");
        }
        Some(runtype) => {
            command.push_str(" input.xyz");
            push_flag(&mut command, runtype.flag());
        }
        None => command.push_str(" input.xyz"),
    }
    if let Some(threads) = total_threads {
        push_value(&mut command, "-T", threads);
    }
    if let Some(routes) = mtd_routes {
        push_value(&mut command, "-nmtd", routes);
    }
    if let Some(charge) = options.charge {
        push_value(&mut command, "--chrg", charge);
    }
    if let Some(uhf) = options.uhf {
        push_value(&mut command, "--uhf", uhf);
    }
    if options.keepdir {
        push_flag(&mut command, "--keepdir");
    }
    if options.crest_input.is_some() {
        push_value(&mut command, "--input", CREST_INPUT_COPY_NAME);
    }
    if options.crest_cinp.is_some() || has_generated_cinp {
        push_value(&mut command, "--cinp", CREST_CINP_COPY_NAME);
    }
    let args = options.crest_args.trim();
    if !args.is_empty() {
        command.push(' ');
        command.push_str(args);
    }
    Ok(command)
}

fn combined_sample_setup(options: &SampleOptions) -> String {
    let mut snippets = vec![options.sample_setup.as_str()];
    match options.engine {
        SampleEngine::Crest => snippets.push(options.crest_setup.as_str()),
        SampleEngine::AseMd => {
            snippets.push(options.ase_setup.as_str());
            snippets.push(options.ase_sample_setup.as_str());
        }
    }
    snippets
        .into_iter()
        .filter_map(|setup| {
            let trimmed = setup.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn command_with_setup(setup: &str, command: &str) -> String {
    let mut text = setup.trim().to_string();
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(command.trim_start());
    text
}

fn sample_split_outputs(options: &SampleOptions) -> Result<Vec<SampleSplitOutput>> {
    if options.conformers_output_path.is_some()
        && !options.collect.includes(SampleOutputKind::Conformers)
    {
        return Err(SayukiError::new(
            "--conformers-output requires --collect conformers or both",
        ));
    }
    if options.rotamers_output_path.is_some()
        && !options.collect.includes(SampleOutputKind::Rotamers)
    {
        return Err(SayukiError::new(
            "--rotamers-output requires --collect rotamers or both",
        ));
    }

    let mut outputs = Vec::new();
    if options.collect.includes(SampleOutputKind::Conformers) {
        if let Some(path) = options.conformers_output_path.clone() {
            outputs.push(SampleSplitOutput {
                kind: SampleOutputKind::Conformers,
                path,
            });
        } else if options.collect == SampleCollect::Both {
            outputs.push(SampleSplitOutput {
                kind: SampleOutputKind::Conformers,
                path: default_split_output_path(&options.output_path, SampleOutputKind::Conformers),
            });
        }
    }
    if options.collect.includes(SampleOutputKind::Rotamers) {
        if let Some(path) = options.rotamers_output_path.clone() {
            outputs.push(SampleSplitOutput {
                kind: SampleOutputKind::Rotamers,
                path,
            });
        } else if options.collect == SampleCollect::Both {
            outputs.push(SampleSplitOutput {
                kind: SampleOutputKind::Rotamers,
                path: default_split_output_path(&options.output_path, SampleOutputKind::Rotamers),
            });
        }
    }

    for output in &outputs {
        if output.path == options.output_path {
            return Err(SayukiError::new(format!(
                "{} split output must differ from main output {}",
                output.kind.as_str(),
                options.output_path.display()
            )));
        }
    }
    if let (Some(first), Some(second)) = (outputs.first(), outputs.get(1)) {
        if first.path == second.path {
            return Err(SayukiError::new(
                "conformers and rotamers split outputs must differ",
            ));
        }
    }

    Ok(outputs)
}

pub fn plan_sample(options: &SampleOptions) -> Result<SamplePlan> {
    let workdir = options.work_root.clone().unwrap_or_else(default_work_root);
    if options.sample_stride == 0 {
        return Err(SayukiError::new("--sample-stride must be positive"));
    }
    if options.engine != SampleEngine::Crest && has_generated_crest_cinp_options(options) {
        return Err(SayukiError::new(
            "generated CREST constraint helpers require --engine crest",
        ));
    }
    let crest_cinp_generated = match options.engine {
        SampleEngine::Crest => generated_crest_cinp_text(options)?,
        SampleEngine::AseMd => None,
    };
    let command = match options.engine {
        SampleEngine::Crest => build_crest_command(options, crest_cinp_generated.is_some())?,
        SampleEngine::AseMd => ase::build_command(options)?,
    };
    let setup = combined_sample_setup(options);
    let command = if setup.is_empty() {
        command
    } else {
        command_with_setup(&setup, &command)
    };
    let crest_input_copy = options
        .crest_input
        .as_ref()
        .map(|_| workdir.join(CREST_INPUT_COPY_NAME));
    let crest_cinp_copy = if options.crest_cinp.is_some() || crest_cinp_generated.is_some() {
        Some(workdir.join(CREST_CINP_COPY_NAME))
    } else {
        None
    };
    let ase_script_copy = match options.engine {
        SampleEngine::Crest => None,
        SampleEngine::AseMd => Some(workdir.join(ase::script_copy_name(options)?)),
    };
    let collect_paths = match options.engine {
        SampleEngine::Crest => options
            .collect
            .specs()
            .into_iter()
            .map(|spec| SampleCollectPath {
                kind: spec.kind,
                path: workdir.join(spec.file_name),
            })
            .collect::<Vec<_>>(),
        SampleEngine::AseMd => ase::collect_paths(options, &workdir)?,
    };
    let split_outputs = sample_split_outputs(options)?;

    Ok(SamplePlan {
        engine: options.engine,
        workdir: workdir.clone(),
        input_path: options.input_path.clone(),
        input_copy: workdir.join("input.xyz"),
        crest_input_path: options.crest_input.clone(),
        crest_input_copy,
        crest_cinp_path: options.crest_cinp.clone(),
        crest_cinp_copy,
        crest_cinp_generated,
        ase_script_path: options.ase_script.clone(),
        ase_script_copy,
        output_path: options.output_path.clone(),
        command,
        runtype: options.crest_runtype,
        collect: options.collect,
        sample_stride: options.sample_stride,
        collect_paths,
        split_outputs,
    })
}

pub fn sample_plan_table(plan: &SamplePlan) -> String {
    let collect = plan
        .collect_paths
        .iter()
        .map(|item| format!("{}={}", item.kind.as_str(), item.path.display()))
        .collect::<Vec<_>>()
        .join(", ");
    let split_outputs = if plan.split_outputs.is_empty() {
        String::new()
    } else {
        format!(
            "SPLIT_OUTPUTS {}\n",
            plan.split_outputs
                .iter()
                .map(|item| format!("{}={}", item.kind.as_str(), item.path.display()))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    format!(
        "Dry run: {} sampling\nINPUT {}\nWORKDIR {}\nINPUT_COPY {}\n{}{}{}{}OUTPUT {}\n{}RUNTYPE {}\nCOLLECT {} ({})\nSAMPLE_STRIDE {}\nCOMMAND {}\n",
        plan.engine.display_name(),
        plan.input_path.display(),
        plan.workdir.display(),
        plan.input_copy.display(),
        plan.crest_input_path
            .as_ref()
            .zip(plan.crest_input_copy.as_ref())
            .map(|(source, copy)| format!(
                "CREST_INPUT {} -> {}\n",
                source.display(),
                copy.display()
            ))
            .unwrap_or_default(),
        plan.crest_cinp_path
            .as_ref()
            .zip(plan.crest_cinp_copy.as_ref())
            .map(|(source, copy)| format!("CREST_CINP {} -> {}\n", source.display(), copy.display()))
            .or_else(|| {
                plan.crest_cinp_generated.as_ref().zip(plan.crest_cinp_copy.as_ref()).map(
                    |(_, copy)| format!("CREST_CINP generated -> {}\n", copy.display()),
                )
            })
            .unwrap_or_default(),
        plan.crest_cinp_generated
            .as_ref()
            .zip(plan.crest_cinp_copy.as_ref())
            .filter(|_| plan.crest_cinp_path.is_some())
            .map(|(_, copy)| format!("CREST_CINP_HELPER generated -> {}\n", copy.display()))
            .unwrap_or_default(),
        plan.ase_script_path
            .as_ref()
            .zip(plan.ase_script_copy.as_ref())
            .map(|(source, copy)| format!("ASE_SCRIPT {} -> {}\n", source.display(), copy.display()))
            .unwrap_or_default(),
        plan.output_path.display(),
        split_outputs,
        plan.runtype
            .map(CrestRuntype::as_str)
            .unwrap_or(if plan.engine == SampleEngine::Crest {
                "default"
            } else {
                "n/a"
            }),
        plan.collect.as_str(),
        collect,
        plan.sample_stride,
        plan.command
    )
}

struct CollectedFrames {
    frames: Vec<Frame>,
    conformers: Vec<Frame>,
    rotamers: Vec<Frame>,
    paths: Vec<PathBuf>,
}

fn reset_source_indices(frames: &mut [Frame]) {
    for (offset, frame) in frames.iter_mut().enumerate() {
        frame.source_index = offset + 1;
    }
}

fn metadata_value_f64(value: f64) -> String {
    format!("{:.6}", value)
}

fn sample_metadata(options: &SampleOptions) -> Vec<(&'static str, String)> {
    let mut items = vec![
        ("sample_engine", options.engine.as_str().to_string()),
        ("sample_stride", options.sample_stride.to_string()),
    ];
    if options.engine == SampleEngine::AseMd {
        if let Some(value) = options.ase_temperature_kelvin {
            items.push(("sample_temperature_K", metadata_value_f64(value)));
        }
        if let Some(value) = options.ase_timestep_fs {
            items.push(("sample_timestep_fs", metadata_value_f64(value)));
        }
        if let Some(value) = options.ase_friction {
            items.push(("sample_friction", metadata_value_f64(value)));
        }
        if let Some(value) = options.ase_model.as_ref() {
            items.push(("sample_model", value.clone()));
        }
        if let Some(value) = options.ase_seed {
            items.push(("sample_seed", value.to_string()));
        }
        if let Some(value) = options.ase_device.as_ref() {
            items.push(("sample_device", value.clone()));
        }
    }
    items
}

fn quote_comment_value(value: &str) -> String {
    if value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '/' | ':' | '+'))
    {
        return value.to_string();
    }
    format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn thin_frames(frames: Vec<Frame>, stride: usize) -> Vec<Frame> {
    if stride <= 1 {
        return frames;
    }
    frames
        .into_iter()
        .enumerate()
        .filter_map(|(index, frame)| (index % stride == 0).then_some(frame))
        .collect()
}

fn annotate_sample_frames(frames: &mut [Frame], metadata: &[(&'static str, String)]) {
    for frame in frames {
        for (key, value) in metadata {
            frame.metadata.insert((*key).to_string(), value.clone());
        }
        let prefix = metadata
            .iter()
            .map(|(key, value)| format!("{}={}", key, quote_comment_value(value)))
            .collect::<Vec<_>>()
            .join(" ");
        let comment = frame.comment.trim();
        // CREST writes its energy unlabeled, as the whole XYZ comment: a bare
        // Hartree value in crest_conformers.xyz, the value plus a weight and a
        // `!origin` marker in crest_rotamers.xyz. The XYZ parser accepts those
        // forms only when they are the whole line, so prepending sample
        // provenance would otherwise make a `sample -> isostat` round trip lose
        // the energy. Normalize them to an explicit E key and retain the exact
        // source comment; already-labelled E/G comments and non-energy comments
        // stay untouched.
        let numeric_only_energy = frame
            .energy_hartree
            .filter(|_| crest_comment_energy(comment).is_some());
        frame.comment = if let Some(energy) = numeric_only_energy {
            let energy_text = format!("{:.12}", energy);
            let original_comment = comment.to_string();
            frame.metadata.insert("E".to_string(), energy_text.clone());
            frame
                .metadata
                .insert("original_comment".to_string(), original_comment.clone());
            format!(
                "E={} {} original_comment={}",
                energy_text,
                prefix,
                quote_comment_value(&original_comment)
            )
        } else if comment.is_empty() {
            prefix
        } else {
            format!("{} {}", prefix, comment)
        }
    }
}

fn collect_frames(plan: &SamplePlan, options: &SampleOptions) -> Result<CollectedFrames> {
    let mut frames = Vec::new();
    let mut conformers = Vec::new();
    let mut rotamers = Vec::new();
    let mut collected = Vec::new();
    let metadata = sample_metadata(options);
    for item in &plan.collect_paths {
        if !item.path.exists() {
            return Err(SayukiError::new(format!(
                "expected sample output not found: {}",
                item.path.display()
            )));
        }
        let mut items = thin_frames(read_xyz(&item.path, None)?, options.sample_stride);
        annotate_sample_frames(&mut items, &metadata);
        reset_source_indices(&mut items);
        match item.kind {
            SampleOutputKind::Conformers => conformers = items.clone(),
            SampleOutputKind::Rotamers => rotamers = items.clone(),
        }
        collected.push(item.path.clone());
        frames.append(&mut items);
    }
    if frames.is_empty() {
        return Err(SayukiError::new("sample output contained no frames"));
    }
    reset_source_indices(&mut frames);
    Ok(CollectedFrames {
        frames,
        conformers,
        rotamers,
        paths: collected,
    })
}

fn can_reuse(plan: &SamplePlan) -> bool {
    plan.collect_paths.iter().all(|item| item.path.exists())
}

fn missing_sampler_output(plan: &SamplePlan) -> SayukiError {
    let missing = plan
        .collect_paths
        .iter()
        .find(|item| !item.path.exists())
        .map(|item| item.path.display().to_string())
        .unwrap_or_default();
    SayukiError::new(format!(
        "nothing to collect: {} does not exist; the sampling job writes it when it finishes",
        missing
    ))
}

// CREST reads this copy with its own TOML parser, which a byte-order mark from
// Notepad would stop. Legacy bytes stay as they are: they can only be in comments,
// and rewriting them here would lose them.
fn copy_crest_input(source: &Path, destination: &Path) -> Result<()> {
    copy_required_file(source, destination, "CREST input")?;
    let decoded = read_user_text(source)?;
    if !decoded.lossy {
        fs::write(destination, decoded.text)?;
    }
    Ok(())
}

fn copy_required_file(source: &Path, destination: &Path, label: &str) -> Result<()> {
    if !source.exists() {
        return Err(SayukiError::new(format!(
            "{} not found: {}",
            label,
            source.display()
        )));
    }
    fs::copy(source, destination).map_err(|err| {
        SayukiError::new(format!(
            "failed to copy {} {} to {}: {}",
            label,
            source.display(),
            destination.display(),
            err
        ))
    })?;
    Ok(())
}

fn write_crest_cinp(plan: &SamplePlan) -> Result<()> {
    let Some(destination) = plan.crest_cinp_copy.as_ref() else {
        return Ok(());
    };
    match (
        plan.crest_cinp_path.as_ref(),
        plan.crest_cinp_generated.as_ref(),
    ) {
        (Some(source), None) => copy_required_file(source, destination, "CREST constraint input"),
        (source, generated) => {
            let mut text = String::new();
            if let Some(source) = source {
                if !source.exists() {
                    return Err(SayukiError::new(format!(
                        "CREST constraint input not found: {}",
                        source.display()
                    )));
                }
                text = fs::read_to_string(source).map_err(|err| {
                    SayukiError::new(format!(
                        "failed to read CREST constraint input {}: {}",
                        source.display(),
                        err
                    ))
                })?;
                if !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push('\n');
            }
            if let Some(generated) = generated {
                text.push_str(generated);
            }
            fs::write(destination, text).map_err(|err| {
                SayukiError::new(format!(
                    "failed to write CREST constraint input {}: {}",
                    destination.display(),
                    err
                ))
            })?;
            Ok(())
        }
    }
}

fn create_parent_dir(path: &Path) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

pub fn run_sample(options: &SampleOptions) -> Result<SampleResult> {
    let plan = plan_sample(options)?;

    let mut reused = false;
    let status = if (options.resume || options.collect_only) && can_reuse(&plan) {
        reused = true;
        0
    } else if options.collect_only {
        return Err(missing_sampler_output(&plan));
    } else {
        fs::create_dir_all(&plan.workdir)?;
        // Samplers and bridge scripts still see a normal `input.xyz` inside
        // their work directory. User-facing task files may point at Gaussian or
        // ORCA inputs, but the external program boundary remains the same
        // canonical XYZ contract that older wrappers already expect.
        let input_frames = read_coordinate_frames(&plan.input_path)?;
        write_plain_xyz(&plan.input_copy, &input_frames)?;
        if let (Some(source), Some(destination)) = (
            plan.crest_input_path.as_ref(),
            plan.crest_input_copy.as_ref(),
        ) {
            copy_crest_input(source, destination)?;
        }
        write_crest_cinp(&plan)?;
        if let (Some(source), Some(destination)) =
            (plan.ase_script_path.as_ref(), plan.ase_script_copy.as_ref())
        {
            copy_required_file(source, destination, "ASE sample script")?;
        }
        for item in &plan.collect_paths {
            create_parent_dir(&item.path)?;
        }
        let (status, log_text) = run_shell_command(&plan.command, &plan.workdir)?;
        fs::write(plan.workdir.join("sample.log"), &log_text)?;
        if status != 0 {
            return Err(SayukiError::new(format!(
                "sample command failed with status {}; see {}",
                status,
                plan.workdir.join("sample.log").display()
            )));
        }
        status
    };

    let collected = collect_frames(&plan, options)?;
    create_parent_dir(&plan.output_path)?;
    write_plain_xyz(&plan.output_path, &collected.frames)?;
    for split in &plan.split_outputs {
        let frames = match split.kind {
            SampleOutputKind::Conformers => &collected.conformers,
            SampleOutputKind::Rotamers => &collected.rotamers,
        };
        create_parent_dir(&split.path)?;
        write_plain_xyz(&split.path, frames)?;
    }

    Ok(SampleResult {
        workdir: plan.workdir,
        output_path: plan.output_path,
        command: plan.command,
        status,
        reused,
        frame_count: collected.frames.len(),
        collected_paths: collected.paths,
        split_outputs: plan.split_outputs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_crest_command_with_structured_options() {
        let options = SampleOptions {
            threads: Some(8),
            charge: Some(-1),
            uhf: Some(2),
            keepdir: true,
            crest_args: "--gfn2 --gbsa h2o".to_string(),
            work_root: Some(PathBuf::from("work")),
            ..SampleOptions::default()
        };
        let plan = plan_sample(&options).unwrap();
        assert_eq!(
            plan.command,
            "crest input.xyz -T 8 --chrg -1 --uhf 2 --keepdir --gfn2 --gbsa h2o"
        );
        assert_eq!(plan.input_copy, PathBuf::from("work/input.xyz"));
        assert_eq!(
            plan.collect_paths,
            vec![SampleCollectPath {
                kind: SampleOutputKind::Conformers,
                path: PathBuf::from("work/crest_conformers.xyz")
            }]
        );
    }

    #[test]
    fn plans_crest_mtd_layout_with_nmtd_and_total_threads() {
        let options = SampleOptions {
            crest_mtd_routes: Some(12),
            crest_threads_per_route: Some(8),
            work_root: Some(PathBuf::from("work")),
            ..SampleOptions::default()
        };
        let plan = plan_sample(&options).unwrap();
        assert_eq!(
            plan.command,
            "SAYUKICLUS_CREST_MTD_ROUTES=12 SAYUKICLUS_CREST_THREADS_PER_ROUTE=8 SAYUKICLUS_CREST_TOTAL_THREADS=96 crest input.xyz -T 96 -nmtd 12"
        );
    }

    #[test]
    fn rejects_conflicting_crest_mtd_layout() {
        let err = plan_sample(&SampleOptions {
            threads: Some(24),
            crest_mtd_routes: Some(12),
            crest_threads_per_route: Some(8),
            ..SampleOptions::default()
        })
        .unwrap_err();
        assert!(err.to_string().contains("mtd_routes"));
        assert!(err.to_string().contains("threads_per_route"));
        assert!(err.to_string().contains("total threads"));
    }

    #[test]
    fn plans_crest_input_constraints_and_runtype() {
        let options = SampleOptions {
            crest_input: Some(PathBuf::from("crest.toml")),
            crest_cinp: Some(PathBuf::from("constraints.inp")),
            crest_runtype: Some(CrestRuntype::V4),
            work_root: Some(PathBuf::from("work")),
            ..SampleOptions::default()
        };
        let plan = plan_sample(&options).unwrap();
        assert_eq!(
            plan.command,
            "crest input.xyz --v4 --input crest-input.toml --cinp crest-constraints.inp"
        );
        assert_eq!(
            plan.crest_input_copy,
            Some(PathBuf::from("work/crest-input.toml"))
        );
        assert_eq!(
            plan.crest_cinp_copy,
            Some(PathBuf::from("work/crest-constraints.inp"))
        );
    }

    #[test]
    fn plans_generated_crest_constraints_and_wall() {
        let options = SampleOptions {
            crest_fix_atoms: Some("1-2".to_string()),
            crest_constrain_atoms: Some("3 4".to_string()),
            crest_constraint_force_constant: Some(0.7),
            crest_wall: Some("auto".to_string()),
            crest_wall_atoms: Some("1-4".to_string()),
            crest_cma: true,
            work_root: Some(PathBuf::from("work")),
            ..SampleOptions::default()
        };
        let plan = plan_sample(&options).unwrap();
        assert_eq!(plan.command, "crest input.xyz --cinp crest-constraints.inp");
        assert_eq!(
            plan.crest_cinp_copy,
            Some(PathBuf::from("work/crest-constraints.inp"))
        );
        let generated = plan.crest_cinp_generated.as_ref().unwrap();
        assert!(generated.contains("$fix\n   atoms: 1,2\n$end"));
        assert!(generated.contains("$constrain\n   force constant=0.7\n   atoms: 3,4\n$end"));
        assert!(generated.contains("$wall\n   potential=logfermi\n   sphere: auto, 1,2,3,4\n$end"));
        assert!(generated.contains("$cma\n$end"));
    }

    #[test]
    fn rejects_invalid_generated_crest_constraints() {
        let err = plan_sample(&SampleOptions {
            crest_fix_atoms: Some("0".to_string()),
            ..SampleOptions::default()
        })
        .unwrap_err();
        assert!(err.to_string().contains("1-based"));

        let err = plan_sample(&SampleOptions {
            crest_wall_atoms: Some("all".to_string()),
            ..SampleOptions::default()
        })
        .unwrap_err();
        assert!(err.to_string().contains("--crest-wall"));

        let err = plan_sample(&SampleOptions {
            crest_constrain_atoms: Some("1".to_string()),
            crest_constraint_force_constant: Some(0.0),
            ..SampleOptions::default()
        })
        .unwrap_err();
        assert!(err.to_string().contains("force constant"));

        let err = plan_sample(&SampleOptions {
            crest_wall: Some("NaN".to_string()),
            ..SampleOptions::default()
        })
        .unwrap_err();
        assert!(err.to_string().contains("positive and finite"));
    }

    #[test]
    fn plans_file_consuming_standalone_runtype() {
        let options = SampleOptions {
            crest_runtype: Some(CrestRuntype::Screen),
            ..SampleOptions::default()
        };
        let plan = plan_sample(&options).unwrap();
        assert_eq!(plan.command, "crest --screen input.xyz");
    }

    #[test]
    fn plans_ase_md_command_with_script_and_metadata() {
        let dir = std::env::temp_dir().join(format!("sayuki-sample-ase-{}", timestamp()));
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("ase sample.sh");
        fs::write(&script, "echo ok\n").unwrap();
        let options = SampleOptions {
            engine: SampleEngine::AseMd,
            ase_python: "sh".to_string(),
            ase_script: Some(script.clone()),
            ase_sample_output: "nested/ase sampled.xyz".to_string(),
            ase_args: "--steps 20".to_string(),
            ase_temperature_kelvin: Some(310.0),
            ase_timestep_fs: Some(0.5),
            ase_friction: Some(0.01),
            ase_model: Some("mace-small".to_string()),
            ase_seed: Some(7),
            ase_device: Some("cpu".to_string()),
            threads: Some(4),
            charge: Some(-1),
            uhf: Some(2),
            work_root: Some(PathBuf::from("work")),
            ..SampleOptions::default()
        };
        let plan = plan_sample(&options).unwrap();
        assert_eq!(plan.engine, SampleEngine::AseMd);
        assert_eq!(
            plan.ase_script_copy,
            Some(PathBuf::from("work/ase sample.sh"))
        );
        assert_eq!(
            plan.collect_paths,
            vec![SampleCollectPath {
                kind: SampleOutputKind::Conformers,
                path: PathBuf::from("work/nested/ase sampled.xyz")
            }]
        );
        assert!(plan.command.contains("SAYUKICLUS_ENGINE=ase-md"));
        assert!(plan.command.contains("SAYUKICLUS_INPUT=input.xyz"));
        assert!(plan
            .command
            .contains("SAYUKICLUS_OUTPUT='nested/ase sampled.xyz'"));
        assert!(plan.command.contains("SAYUKICLUS_THREADS=4"));
        assert!(plan.command.contains("SAYUKICLUS_CHARGE=-1"));
        assert!(plan.command.contains("SAYUKICLUS_UHF=2"));
        assert!(plan.command.contains("SAYUKICLUS_TEMPERATURE_K=310.000000"));
        assert!(plan.command.contains("SAYUKICLUS_TIMESTEP_FS=0.500000"));
        assert!(plan.command.contains("SAYUKICLUS_FRICTION=0.010000"));
        assert!(plan.command.contains("SAYUKICLUS_MODEL=mace-small"));
        assert!(plan.command.contains("SAYUKICLUS_SEED=7"));
        assert!(plan.command.contains("SAYUKICLUS_DEVICE=cpu"));
        assert!(plan.command.contains("sh 'ase sample.sh' --steps 20"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_zero_sample_stride() {
        let err = plan_sample(&SampleOptions {
            sample_stride: 0,
            ..SampleOptions::default()
        })
        .unwrap_err();
        assert!(err.to_string().contains("--sample-stride"));
    }

    #[test]
    fn rejects_zero_threads() {
        let options = SampleOptions {
            threads: Some(0),
            ..SampleOptions::default()
        };
        let err = plan_sample(&options).unwrap_err();
        assert!(err.to_string().contains("--threads"));
    }

    #[test]
    fn rejects_ase_md_rotamer_collection() {
        let dir = std::env::temp_dir().join(format!("sayuki-sample-ase-rot-{}", timestamp()));
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("sample.sh");
        fs::write(&script, "echo ok\n").unwrap();
        let err = plan_sample(&SampleOptions {
            engine: SampleEngine::AseMd,
            ase_python: "sh".to_string(),
            ase_script: Some(script.clone()),
            collect: SampleCollect::Both,
            ..SampleOptions::default()
        })
        .unwrap_err();
        assert!(err.to_string().contains("--collect conformers"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn plans_default_split_outputs_when_collecting_both() {
        let options = SampleOptions {
            output_path: PathBuf::from("out/sampled.xyz"),
            collect: SampleCollect::Both,
            ..SampleOptions::default()
        };
        let plan = plan_sample(&options).unwrap();
        assert_eq!(
            plan.split_outputs,
            vec![
                SampleSplitOutput {
                    kind: SampleOutputKind::Conformers,
                    path: PathBuf::from("out/sampled.conformers.xyz"),
                },
                SampleSplitOutput {
                    kind: SampleOutputKind::Rotamers,
                    path: PathBuf::from("out/sampled.rotamers.xyz"),
                },
            ]
        );
    }

    #[test]
    fn validates_requested_split_outputs() {
        let err = plan_sample(&SampleOptions {
            collect: SampleCollect::Conformers,
            rotamers_output_path: Some(PathBuf::from("rotamers.xyz")),
            ..SampleOptions::default()
        })
        .unwrap_err();
        assert!(err.to_string().contains("--rotamers-output"));

        let err = plan_sample(&SampleOptions {
            collect: SampleCollect::Both,
            conformers_output_path: Some(PathBuf::from("same.xyz")),
            rotamers_output_path: Some(PathBuf::from("same.xyz")),
            ..SampleOptions::default()
        })
        .unwrap_err();
        assert!(err.to_string().contains("must differ"));
    }
}
