use crate::taskfile::write_text_file;
use sayuki_core::{Result, SayukiError};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitTemplate {
    Xtb,
    Crest,
    Ase,
}

impl InitTemplate {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "xtb" | "preopt" | "xtb-preopt" => Ok(Self::Xtb),
            "crest" | "sample" | "sampling" => Ok(Self::Crest),
            "ase" | "mlff" | "ase-bridge" => Ok(Self::Ase),
            _ => Err(SayukiError::new(format!(
                "--template expects xtb, crest, or ase, got {}",
                raw
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Xtb => "xtb",
            Self::Crest => "crest",
            Self::Ase => "ase",
        }
    }
}

#[derive(Clone, Debug)]
pub struct InitOptions {
    pub template: InitTemplate,
    pub output_path: PathBuf,
    pub force: bool,
    pub print_stdout: bool,
}

impl Default for InitOptions {
    fn default() -> Self {
        Self {
            template: InitTemplate::Xtb,
            output_path: PathBuf::from("sayuki.toml"),
            force: false,
            print_stdout: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct InitResult {
    pub template: InitTemplate,
    pub output_path: PathBuf,
    pub written: bool,
}

pub fn template_text(template: InitTemplate) -> &'static str {
    match template {
        InitTemplate::Xtb => XTB_TEMPLATE,
        InitTemplate::Crest => CREST_TEMPLATE,
        InitTemplate::Ase => ASE_TEMPLATE,
    }
}

pub fn init_project(options: &InitOptions) -> Result<InitResult> {
    if options.print_stdout {
        return Ok(InitResult {
            template: options.template,
            output_path: options.output_path.clone(),
            written: false,
        });
    }

    write_text_file(
        &options.output_path,
        template_text(options.template),
        options.force,
    )?;
    Ok(InitResult {
        template: options.template,
        output_path: options.output_path.clone(),
        written: true,
    })
}

const XTB_TEMPLATE: &str = r#"# SayukiClus xTB prescreen task.
# Review with:
#   sayukiclus workflow --config sayuki.toml --dry-run

[workflow]
source = "run"
output = "cluster.xtb.xyz"
ensemble_output = "isomers.xtb.xyz"
report = "isostat.xtb.txt"

[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 32
walltime = "02:00:00"
memory_per_job = "8G"

[run]
input = "traj.xyz"
output = "isomers.xtb.xyz"
backend = "xtb"
work_dir = ".sayukiclus/xtb"
resume = true

[xtb]
# setup = '''
# export XTBHOME=/home/alice/Software/xtb
# export PATH="$XTBHOME/bin:$PATH"
# export XTBPATH="$XTBHOME/share/xtb"
# '''
# bin = "$XTBHOME/bin/xtb"
bin = "xtb"
gfn = "2"
opt_level = "tight"
# solvent = "water"
# solvent_model = "alpb"
# args = "--verbose"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_threshold = 0.25
report = "isostat.xtb.txt"

[scheduler]
kind = "local"
# kind = "slurm"
# queue = "cpu"
# prelude = "module load xtb"
"#;

const CREST_TEMPLATE: &str = r#"# SayukiClus CREST sampling task.
# CREST is a sample source, not a run backend.
# Review with:
#   sayukiclus workflow --config crest.toml --dry-run

[workflow]
source = "sample"
output = "cluster.crest.xyz"
sample_output = "sampled.crest.xyz"
report = "isostat.crest.txt"

[resources]
cores_per_job = 8

[sample]
input = "input.xyz"
output = "sampled.crest.xyz"
engine = "crest"
work_dir = ".sayukiclus/crest"
charge = 0
uhf = 0
collect = "conformers"
resume = true

[crest]
# setup = '''
# export CREST_HOME=/home/alice/Software/crest
# export PATH="$CREST_HOME/bin:$PATH"
# '''
bin = "crest"
runtype = "v3"
# Optional CREST MTD layout; mtd_routes is passed as -nmtd.
# mtd_routes = 1
# threads_per_route = 8
# input = "crest.toml"
# cinp = "constraints.inp"
# args = "--gfn2 --gbsa h2o"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_threshold = 0.25
report = "isostat.crest.txt"
"#;

const ASE_TEMPLATE: &str = r#"# SayukiClus ASE bridge task.
# Provide an ASE-compatible bridge script before running.
# Review with:
#   sayukiclus workflow --config ase.toml --dry-run

[workflow]
source = "run"
output = "cluster.ase.xyz"
ensemble_output = "isomers.ase.xyz"
report = "isostat.ase.txt"

[resources]
jobs = 4
cores_per_job = 1
max_queue_jobs = 16
walltime = "02:00:00"
memory_per_job = "8G"

[run]
input = "traj.xyz"
output = "isomers.ase.xyz"
backend = "ase"
work_dir = ".sayukiclus/ase"
resume = true

[ase]
# setup = '''
# source /home/alice/miniconda3/etc/profile.d/conda.sh
# conda activate ase-cpu
# '''
python = "python3"
script = "ase_runner.py"
result = "ase.xyz"
energy_regex = "ASE_ENERGY=([-+0-9.EeDd]+)"
energy_unit = "ev"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_threshold = 0.25
report = "isostat.ase.txt"

[scheduler]
kind = "local"
# kind = "slurm"
# prelude = "module load python"
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_template_aliases() {
        assert_eq!(
            InitTemplate::parse("xtb-preopt").unwrap(),
            InitTemplate::Xtb
        );
        assert_eq!(
            InitTemplate::parse("sampling").unwrap(),
            InitTemplate::Crest
        );
        assert_eq!(InitTemplate::parse("mlff").unwrap(), InitTemplate::Ase);
        assert!(InitTemplate::parse("maple").is_err());
    }

    #[test]
    fn templates_have_workflow_sections() {
        for template in [InitTemplate::Xtb, InitTemplate::Crest, InitTemplate::Ase] {
            let text = template_text(template);
            assert!(text.contains("[workflow]"));
            assert!(text.contains("[resources]"));
            assert!(text.contains("[isostat]"));
            assert!(!text.contains("parallel = "));
            assert!(!text.contains("pal = "));
            assert!(!text.contains("nprocshared = "));
        }
        assert!(template_text(InitTemplate::Crest).contains("source = \"sample\""));
        assert!(template_text(InitTemplate::Ase).contains("backend = \"ase\""));
    }
}
