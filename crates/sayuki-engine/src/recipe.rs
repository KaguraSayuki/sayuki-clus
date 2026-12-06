use crate::taskfile::write_text_file;
use sayuki_core::{Result, SayukiError};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recipe {
    XtbPreopt,
    GxtbRefine,
    CrestSample,
    OrcaOpt,
    OrcaSp,
    OrcaFreq,
    GaussianOptFreq,
    OrcaFinalSp,
    FinalFreeEnergy,
    StandardFreeEnergy,
}

impl Recipe {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.to_ascii_lowercase().replace('_', "-").as_str() {
            "xtb-preopt" | "xtb" | "preopt" | "xtb-prescreen" => Ok(Self::XtbPreopt),
            "gxtb-refine" | "g-xtb-refine" | "gxtb" | "g-xtb" => Ok(Self::GxtbRefine),
            "crest-sample" | "crest-sampling" | "crest" | "sample-crest" => Ok(Self::CrestSample),
            "orca-opt" | "orca-dft-opt" | "dft-opt" | "dft" => Ok(Self::OrcaOpt),
            "orca-sp" | "orca-single-point" | "orca-singlepoint" | "sp" | "single-point" => {
                Ok(Self::OrcaSp)
            }
            "orca-freq" | "orca-frequency" | "freq" | "frequency" => Ok(Self::OrcaFreq),
            "gaussian-optfreq" | "gaussian-opt-freq" | "gaussian-freq" | "g16-optfreq"
            | "g16-freq" | "optfreq" => Ok(Self::GaussianOptFreq),
            "orca-final-sp" | "orca-production-sp" | "orca-high-level-sp" | "final-sp"
            | "production-sp" => Ok(Self::OrcaFinalSp),
            "final-free-energy" | "free-energy" | "freeenergy" | "gibbs" | "shermo"
            | "final-isostat" => Ok(Self::FinalFreeEnergy),
            "standard-free-energy"
            | "standard-route"
            | "standard-gibbs"
            | "combine-free-energy"
            | "combined-free-energy" => Ok(Self::StandardFreeEnergy),
            _ => Err(SayukiError::new(format!(
                "unknown recipe {}; run 'sayukiclus recipe list'",
                raw
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::XtbPreopt => "xtb-preopt",
            Self::GxtbRefine => "gxtb-refine",
            Self::CrestSample => "crest-sample",
            Self::OrcaOpt => "orca-opt",
            Self::OrcaSp => "orca-sp",
            Self::OrcaFreq => "orca-freq",
            Self::GaussianOptFreq => "gaussian-optfreq",
            Self::OrcaFinalSp => "orca-final-sp",
            Self::FinalFreeEnergy => "final-free-energy",
            Self::StandardFreeEnergy => "standard-free-energy",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            Self::XtbPreopt => "xTB preoptimization followed by CREGEN-like isostat cleanup",
            Self::GxtbRefine => "Gas-phase g-xTB refinement and reranking of a sampled ensemble",
            Self::CrestSample => "CREST conformer sampling followed by CREGEN-like isostat cleanup",
            Self::OrcaOpt => "ORCA DFT optimization followed by CREGEN-like isostat cleanup",
            Self::OrcaSp => "ORCA high-level single points followed by CREGEN-like isostat cleanup",
            Self::OrcaFreq => "ORCA frequency checks with electronic-energy cleanup",
            Self::GaussianOptFreq => "Gaussian opt+freq stage for the standard free-energy route",
            Self::OrcaFinalSp => "ORCA high-level single points on Gaussian opt/freq geometries",
            Self::FinalFreeEnergy => "ORCA RRHO free-energy write-back followed by final cleanup",
            Self::StandardFreeEnergy => {
                "Final isostat template after Gaussian thermo plus ORCA SP combine"
            }
        }
    }

    pub fn default_output(self) -> &'static str {
        match self {
            Self::XtbPreopt => "xtb-preopt.toml",
            Self::GxtbRefine => "gxtb-refine.toml",
            Self::CrestSample => "crest-sample.toml",
            Self::OrcaOpt => "orca-opt.toml",
            Self::OrcaSp => "orca-sp.toml",
            Self::OrcaFreq => "orca-freq.toml",
            Self::GaussianOptFreq => "gaussian-optfreq.toml",
            Self::OrcaFinalSp => "orca-final-sp.toml",
            Self::FinalFreeEnergy => "final-free-energy.toml",
            Self::StandardFreeEnergy => "standard-free-energy.toml",
        }
    }
}

#[derive(Clone, Debug)]
pub struct RecipeWriteOptions {
    pub recipe: Recipe,
    pub output_path: PathBuf,
    pub force: bool,
    pub print_stdout: bool,
}

#[derive(Clone, Debug)]
pub struct RecipeWriteResult {
    pub recipe: Recipe,
    pub output_path: PathBuf,
    pub written: bool,
}

pub fn all_recipes() -> &'static [Recipe] {
    &[
        Recipe::XtbPreopt,
        Recipe::GxtbRefine,
        Recipe::CrestSample,
        Recipe::OrcaOpt,
        Recipe::OrcaSp,
        Recipe::OrcaFreq,
        Recipe::GaussianOptFreq,
        Recipe::OrcaFinalSp,
        Recipe::FinalFreeEnergy,
        Recipe::StandardFreeEnergy,
    ]
}

pub fn recipe_text(recipe: Recipe) -> &'static str {
    match recipe {
        Recipe::XtbPreopt => XTB_PREOPT_RECIPE,
        Recipe::GxtbRefine => GXTB_REFINE_RECIPE,
        Recipe::CrestSample => CREST_SAMPLE_RECIPE,
        Recipe::OrcaOpt => ORCA_OPT_RECIPE,
        Recipe::OrcaSp => ORCA_SP_RECIPE,
        Recipe::OrcaFreq => ORCA_FREQ_RECIPE,
        Recipe::GaussianOptFreq => GAUSSIAN_OPTFREQ_RECIPE,
        Recipe::OrcaFinalSp => ORCA_FINAL_SP_RECIPE,
        Recipe::FinalFreeEnergy => FINAL_FREE_ENERGY_RECIPE,
        Recipe::StandardFreeEnergy => STANDARD_FREE_ENERGY_RECIPE,
    }
}

pub fn recipe_list_table() -> String {
    let mut out = String::new();
    out.push_str("NAME DEFAULT_OUTPUT SUMMARY\n");
    for recipe in all_recipes() {
        out.push_str(&format!(
            "{} {} {}\n",
            recipe.name(),
            recipe.default_output(),
            recipe.summary()
        ));
    }
    out
}

pub fn write_recipe(options: &RecipeWriteOptions) -> Result<RecipeWriteResult> {
    if options.print_stdout {
        return Ok(RecipeWriteResult {
            recipe: options.recipe,
            output_path: options.output_path.clone(),
            written: false,
        });
    }

    write_text_file(
        &options.output_path,
        recipe_text(options.recipe),
        options.force,
    )?;
    Ok(RecipeWriteResult {
        recipe: options.recipe,
        output_path: options.output_path.clone(),
        written: true,
    })
}

const XTB_PREOPT_RECIPE: &str = r#"# SayukiClus recipe: xtb-preopt
# Purpose: optimize candidate structures with xTB, then perform CREGEN-like
# ensemble cleanup into outputs/cluster.xtb.xyz.
#
# Review with:
#   sayukiclus workflow --config xtb-preopt.toml --dry-run

[workflow]
source = "run"
output = "outputs/cluster.xtb.xyz"
ensemble_output = "outputs/isomers.xtb.xyz"
report = "outputs/isostat.xtb.txt"

[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 32
walltime = "02:00:00"
memory_per_job = "8G"

[run]
input = "traj.xyz"
output = "outputs/isomers.xtb.xyz"
backend = "xtb"
work_dir = ".sayukiclus/xtb-preopt"
resume = true
# For failed-frame recovery after `sayukiclus inspect --failed`:
# frames = "5,9-12"
# append = true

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
acc = "0.5"
# solvent = "water"
# solvent_model = "alpb"
# args = "--verbose"

[isostat]
mode = "cregen"
# Drop frames whose bond graph changed during optimization.
topology_check = "filter"
energy_window = 6.0
rmsd_threshold = 0.25
report = "outputs/isostat.xtb.txt"
pca = true
pca_components = 2

[scheduler]
kind = "local"
# kind = "slurm"
# queue = "cpu"
# account = "project"
# prelude = "module load xtb"
# bin = "/path/to/sayukiclus"
"#;

const GXTB_REFINE_RECIPE: &str = r#"# SayukiClus recipe: gxtb-refine
# Purpose: refine and rerank a CREST-selected ensemble with the preliminary
# gas-phase g-xTB method, then perform CREGEN-like cleanup.
#
# Review with:
#   sayukiclus workflow --config gxtb-refine.toml --dry-run

[workflow]
source = "run"
output = "outputs/cluster.gxtb.xyz"
ensemble_output = "outputs/isomers.gxtb.xyz"
report = "outputs/isostat.gxtb.txt"

[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 32
walltime = "04:00:00"
memory_per_job = "8G"

[run]
input = "outputs/cluster.crest.xyz"
output = "outputs/isomers.gxtb.xyz"
backend = "xtb"
work_dir = ".sayukiclus/gxtb-refine"
resume = true

[xtb]
# Point this at the g-xTB-enabled xTB binary. `doctor --strict` verifies that
# its help output advertises --gxtb; the ordinary xTB 6.7.1 binary is not enough.
bin = "xtb"
method = "gxtb"
opt_level = "tight"
acc = "0.2"
# Structured solvent settings are intentionally unsupported for g-xTB while
# its upstream solvent models remain preliminary.

[isostat]
mode = "cregen"
# Drop frames whose bond graph changed during optimization.
topology_check = "filter"
energy_window = 4.0
rmsd_threshold = 0.20
report = "outputs/isostat.gxtb.txt"
pca = true
pca_components = 2

[scheduler]
kind = "local"
# kind = "slurm"
# queue = "cpu"
# account = "project"
# prelude = "module load gxtb"
# bin = "/path/to/sayukiclus"
"#;

const CREST_SAMPLE_RECIPE: &str = r#"# SayukiClus recipe: crest-sample
# Purpose: run CREST conformer sampling, then perform CREGEN-like ensemble
# cleanup into outputs/cluster.crest.xyz.
#
# Review with:
#   sayukiclus workflow --config crest-sample.toml --dry-run

[workflow]
source = "sample"
output = "outputs/cluster.crest.xyz"
sample_output = "outputs/sampled.crest.xyz"
report = "outputs/isostat.crest.txt"

[resources]
cores_per_job = 8

[sample]
input = "input.xyz"
output = "outputs/sampled.crest.xyz"
engine = "crest"
work_dir = ".sayukiclus/crest-sample"
charge = 0
uhf = 0
collect = "conformers"
resume = true
# collect = "both"
# conformers_output = "outputs/sampled.crest.conformers.xyz"
# rotamers_output = "outputs/sampled.crest.rotamers.xyz"

[crest]
# setup = '''
# export CREST_HOME=/home/alice/Software/crest
# export PATH="$CREST_HOME/bin:$PATH"
# '''
bin = "crest"
runtype = "v3"
# Optional CREST MTD layout. mtd_routes is passed as -nmtd; threads_per_route
# derives or validates the total -T value against [resources].cores_per_job.
# mtd_routes = 1
# threads_per_route = 8
# input = "crest.toml"
# cinp = "constraints.inp"
# args = "--gfn2 --gbsa h2o"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_threshold = 0.25
report = "outputs/isostat.crest.txt"
pca = true
pca_components = 2
"#;

const ORCA_OPT_RECIPE: &str = r#"# SayukiClus recipe: orca-opt
# Purpose: refine xTB-selected structures with ORCA DFT optimization, then
# perform CREGEN-like ensemble cleanup into outputs/cluster.orca.xyz.
#
# Review with:
#   sayukiclus workflow --config orca-opt.toml --dry-run

[workflow]
source = "run"
output = "outputs/cluster.orca.xyz"
ensemble_output = "outputs/isomers.orca.xyz"
report = "outputs/isostat.orca.txt"

[resources]
jobs = 4
cores_per_job = 4
max_queue_jobs = 16
walltime = "08:00:00"
memory_per_job = "12G"

[run]
input = "outputs/cluster.xtb.xyz"
output = "outputs/isomers.orca.xyz"
backend = "orca"
work_dir = ".sayukiclus/orca-opt"
resume = true
# For failed-frame recovery after `sayukiclus inspect --failed`:
# frames = "2,4-6"
# append = true

[orca]
# setup = '''
# export ORCA_HOME=/home/alice/Software/orca_6_1_1
# export PATH="$ORCA_HOME:$PATH"
# export LD_LIBRARY_PATH="$ORCA_HOME:$LD_LIBRARY_PATH"
# '''
# bin = "$ORCA_HOME/orca"
bin = "orca"
input = "orca.inp"
keywords = "B97-3c Opt XYZFILE"
# blocks = "%maxcore 2000"

[isostat]
mode = "cregen"
# Drop frames whose bond graph changed during optimization.
topology_check = "filter"
energy_window = 3.0
rmsd_threshold = 0.20
report = "outputs/isostat.orca.txt"
pca = true
pca_components = 2

[scheduler]
kind = "local"
# kind = "slurm"
# queue = "cpu"
# account = "project"
# prelude = "module load orca"
# bin = "/path/to/sayukiclus"
"#;

const ORCA_SP_RECIPE: &str = r#"# SayukiClus recipe: orca-sp
# Purpose: recompute energies for ORCA-optimized structures with higher-level
# ORCA single points, then perform CREGEN-like cleanup into
# outputs/cluster.orca-sp.xyz.
#
# Review with:
#   sayukiclus workflow --config orca-sp.toml --dry-run

[workflow]
source = "run"
output = "outputs/cluster.orca-sp.xyz"
ensemble_output = "outputs/isomers.orca-sp.xyz"
report = "outputs/isostat.orca-sp.txt"

[resources]
jobs = 4
cores_per_job = 4
max_queue_jobs = 16
walltime = "04:00:00"
memory_per_job = "12G"

[run]
input = "outputs/cluster.orca.xyz"
output = "outputs/isomers.orca-sp.xyz"
backend = "orca"
work_dir = ".sayukiclus/orca-sp"
resume = true
# Single-point ORCA jobs may not write a geometry file; SayukiClus falls back
# to the input geometry and writes the parsed ORCA energy into the XYZ comment.

[orca]
# setup = '''
# export ORCA_HOME=/home/alice/Software/orca_6_1_1
# export PATH="$ORCA_HOME:$PATH"
# export LD_LIBRARY_PATH="$ORCA_HOME:$LD_LIBRARY_PATH"
# '''
# bin = "$ORCA_HOME/orca"
bin = "orca"
input = "orca-sp.inp"
keywords = "PBE0 def2-TZVP D4 TightSCF XYZFILE"
# blocks = "%maxcore 2000"

[isostat]
mode = "cregen"
energy_window = 3.0
rmsd_threshold = 0.20
report = "outputs/isostat.orca-sp.txt"
pca = true
pca_components = 2

[scheduler]
kind = "local"
# kind = "slurm"
# queue = "cpu"
# account = "project"
# prelude = "module load orca"
# bin = "/path/to/sayukiclus"
"#;

const ORCA_FREQ_RECIPE: &str = r#"# SayukiClus recipe: orca-freq
# Purpose: run ORCA harmonic frequency checks on ORCA-optimized structures,
# collect successful jobs, and keep a staged XYZ for downstream thermochemistry
# write-back.
#
# Review with:
#   sayukiclus workflow --config orca-freq.toml --dry-run
#
# Note: this stage keeps the parsed ORCA electronic energy. Use the
# final-free-energy recipe afterward to compute ORCA RRHO G= labels.

[workflow]
source = "run"
output = "outputs/cluster.orca-freq.xyz"
ensemble_output = "outputs/isomers.orca-freq.xyz"
report = "outputs/isostat.orca-freq.txt"

[resources]
jobs = 2
cores_per_job = 4
max_queue_jobs = 8
walltime = "12:00:00"
memory_per_job = "16G"

[run]
input = "outputs/cluster.orca.xyz"
output = "outputs/isomers.orca-freq.xyz"
backend = "orca"
work_dir = ".sayukiclus/orca-freq"
resume = true
# Frequency jobs normally do not need a new geometry file; SayukiClus falls
# back to the input geometry when ORCA exits successfully without orca.xyz.

[orca]
# setup = '''
# export ORCA_HOME=/home/alice/Software/orca_6_1_1
# export PATH="$ORCA_HOME:$PATH"
# export LD_LIBRARY_PATH="$ORCA_HOME:$LD_LIBRARY_PATH"
# '''
# bin = "$ORCA_HOME/orca"
bin = "orca"
input = "orca-freq.inp"
keywords = "PBE0 def2-TZVP D4 TightSCF Freq XYZFILE"
# blocks = "%maxcore 2000"

[isostat]
mode = "cregen"
energy_window = 3.0
rmsd_threshold = 0.20
report = "outputs/isostat.orca-freq.txt"
pca = true
pca_components = 2

[scheduler]
kind = "local"
# kind = "slurm"
# queue = "cpu"
# account = "project"
# prelude = "module load orca"
# bin = "/path/to/sayukiclus"
"#;

const GAUSSIAN_OPTFREQ_RECIPE: &str = r#"# SayukiClus recipe: gaussian-optfreq
# Purpose: run the normal production-route Gaussian Opt Freq stage on
# prescreened structures, collect optimized geometries/frequency logs, and keep
# a staged XYZ for `thermo gaussian`.
#
# Typical standard route:
#   1. sayukiclus workflow --config gaussian-optfreq.toml
#   2. sayukiclus workflow --config orca-final-sp.toml
#   3. sayukiclus thermo gaussian -i outputs/isomers.gaussian-optfreq.xyz \
#        -o outputs/isomers.gaussian-thermo.xyz \
#        --workdir .sayukiclus/gaussian-optfreq --thermo-model qrrho
#   4. sayukiclus thermo combine -i outputs/isomers.orca-final-sp.xyz \
#        --corrections outputs/isomers.gaussian-thermo.xyz \
#        -o outputs/isomers.final-free-energy.xyz --source-frame
#   5. sayukiclus workflow --config standard-free-energy.toml
#
# Review with:
#   sayukiclus workflow --config gaussian-optfreq.toml --dry-run

[workflow]
source = "run"
output = "outputs/cluster.gaussian-optfreq.xyz"
ensemble_output = "outputs/isomers.gaussian-optfreq.xyz"
report = "outputs/isostat.gaussian-optfreq.txt"

[resources]
jobs = 2
cores_per_job = 8
max_queue_jobs = 6
walltime = "12:00:00"
memory_per_job = "12G"

[run]
input = "outputs/cluster.xtb.xyz"
output = "outputs/isomers.gaussian-optfreq.xyz"
backend = "gaussian"
work_dir = ".sayukiclus/gaussian-optfreq"
resume = true
# For failed-frame recovery after `sayukiclus inspect --failed`:
# frames = "2,4-6"
# append = true

[gaussian]
# setup = '''
# export GAUSSIAN_HOME=/home/alice/Software/gaussian/g16
# source "$GAUSSIAN_HOME/bsd/g16.profile"
# '''
bin = "g16"
input = "gaussian-optfreq.gjf"
route = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ Opt Freq"
title = "SayukiClus Gaussian optfreq"
mem = "8GB"
chk = "gaussian.chk"
# extra_sections = ""

[isostat]
mode = "cregen"
# Drop frames whose bond graph changed during optimization.
topology_check = "filter"
energy_key = "E"
energy_window = 3.0
rmsd_threshold = 0.20
report = "outputs/isostat.gaussian-optfreq.txt"
pca = true
pca_components = 2

[scheduler]
kind = "local"
# kind = "slurm"
# queue = "cpu"
# account = "project"
# prelude = "module load gaussian"
# bin = "/path/to/sayukiclus"
"#;

const ORCA_FINAL_SP_RECIPE: &str = r#"# SayukiClus recipe: orca-final-sp
# Purpose: run high-level ORCA single points on Gaussian Opt Freq geometries.
# The output is intended for:
#   sayukiclus thermo combine -i outputs/isomers.orca-final-sp.xyz \
#     --corrections outputs/isomers.gaussian-thermo.xyz \
#     -o outputs/isomers.final-free-energy.xyz --source-frame
#
# Review with:
#   sayukiclus workflow --config orca-final-sp.toml --dry-run

[workflow]
source = "run"
output = "outputs/cluster.orca-final-sp.xyz"
ensemble_output = "outputs/isomers.orca-final-sp.xyz"
report = "outputs/isostat.orca-final-sp.txt"

[resources]
jobs = 4
cores_per_job = 8
max_queue_jobs = 6
walltime = "04:00:00"
memory_per_job = "16G"

[run]
input = "outputs/cluster.gaussian-optfreq.xyz"
output = "outputs/isomers.orca-final-sp.xyz"
backend = "orca"
work_dir = ".sayukiclus/orca-final-sp"
resume = true
# Single-point ORCA jobs may not write a geometry file; SayukiClus falls back
# to the input geometry and writes the parsed ORCA energy into the XYZ comment.

[orca]
# setup = '''
# export ORCA_HOME=/home/alice/Software/orca_6_1_1
# export PATH="$ORCA_HOME:$PATH"
# export LD_LIBRARY_PATH="$ORCA_HOME:$LD_LIBRARY_PATH"
# '''
# bin = "$ORCA_HOME/orca"
bin = "orca"
input = "orca-final-sp.inp"
keywords = "r2SCAN-3c TightSCF XYZFILE"
# blocks = "%maxcore 2000"

[isostat]
mode = "cregen"
energy_key = "E"
energy_window = 3.0
rmsd_threshold = 0.20
report = "outputs/isostat.orca-final-sp.txt"
pca = true
pca_components = 2

[scheduler]
kind = "local"
# kind = "slurm"
# queue = "cpu"
# account = "project"
# prelude = "module load orca"
# bin = "/path/to/sayukiclus"
"#;

const FINAL_FREE_ENERGY_RECIPE: &str = r#"# SayukiClus recipe: final-free-energy
# Purpose: compute Shermo-like RRHO/qRRHO thermochemistry from ORCA frequency
# logs, write G= free-energy labels, then perform final CREGEN-like cleanup.
#
# Before running this recipe, prepare:
#   outputs/isomers.orca-freq.xyz
#   .sayukiclus/orca-freq/frame_*/run.log
#
# The thermo stage writes comment labels such as:
#   G=-123.456789 Gcorr=0.012345 imag_freqs=0 thermo_model=rrho
#
# Review with:
#   sayukiclus workflow --config final-free-energy.toml --dry-run

[workflow]
source = "thermo"
output = "outputs/cluster.free-energy.xyz"
ensemble_output = "outputs/isomers.free-energy.xyz"
report = "outputs/isostat.free-energy.txt"

[thermo]
input = "outputs/isomers.orca-freq.xyz"
output = "outputs/isomers.free-energy.xyz"
work_dir = ".sayukiclus/orca-freq"
temperature = 298.15
pressure = 1.0
# standard_state = "molar"
# concentration = 1.0
freq_scale = 1.0
# zpe_scale = 1.0
# heat_scale = 1.0
# entropy_scale = 1.0
# cv_scale = 1.0
# model = "qrrho"
# qrrho_cutoff = 100.0
# qrrho_alpha = 4.0
# freq_floor = 100.0
# symmetry = 1

[isostat]
input = "outputs/isomers.free-energy.xyz"
output = "outputs/cluster.free-energy.xyz"
report = "outputs/isostat.free-energy.txt"
mode = "cregen"
energy_key = "G"
energy_window = 3.0
rmsd_threshold = 0.20
temperature = 298.15
pca = true
pca_components = 2
"#;

const STANDARD_FREE_ENERGY_RECIPE: &str = r#"# SayukiClus recipe: standard-free-energy
# Purpose: final CREGEN-like cleanup after the standard production route:
# Gaussian Opt Freq -> thermo gaussian -> ORCA high-level SP -> thermo combine.
#
# This recipe expects the combined XYZ to already exist:
#   outputs/isomers.final-free-energy.xyz
#
# Prepare it with:
#   sayukiclus thermo gaussian \
#     -i outputs/isomers.gaussian-optfreq.xyz \
#     -o outputs/isomers.gaussian-thermo.xyz \
#     --workdir .sayukiclus/gaussian-optfreq \
#     --thermo-model qrrho
#
#   sayukiclus thermo combine \
#     -i outputs/isomers.orca-final-sp.xyz \
#     --corrections outputs/isomers.gaussian-thermo.xyz \
#     -o outputs/isomers.final-free-energy.xyz \
#     --source-frame
#
# Review with:
#   sayukiclus workflow --config standard-free-energy.toml --dry-run

[workflow]
source = "isostat"
output = "outputs/cluster.final-free-energy.xyz"
report = "outputs/isostat.final-free-energy.txt"

[isostat]
input = "outputs/isomers.final-free-energy.xyz"
output = "outputs/cluster.final-free-energy.xyz"
report = "outputs/isostat.final-free-energy.txt"
mode = "cregen"
energy_key = "G"
energy_window = 3.0
rmsd_threshold = 0.20
temperature = 298.15
pca = true
pca_components = 2
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_recipe_aliases() {
        assert_eq!(Recipe::parse("xtb").unwrap(), Recipe::XtbPreopt);
        assert_eq!(Recipe::parse("xtb-prescreen").unwrap(), Recipe::XtbPreopt);
        assert_eq!(Recipe::parse("crest").unwrap(), Recipe::CrestSample);
        assert_eq!(
            Recipe::parse("crest_sampling").unwrap(),
            Recipe::CrestSample
        );
        assert_eq!(Recipe::parse("dft-opt").unwrap(), Recipe::OrcaOpt);
        assert_eq!(Recipe::parse("orca-dft-opt").unwrap(), Recipe::OrcaOpt);
        assert_eq!(Recipe::parse("sp").unwrap(), Recipe::OrcaSp);
        assert_eq!(Recipe::parse("orca-single_point").unwrap(), Recipe::OrcaSp);
        assert_eq!(Recipe::parse("freq").unwrap(), Recipe::OrcaFreq);
        assert_eq!(Recipe::parse("orca-frequency").unwrap(), Recipe::OrcaFreq);
        assert_eq!(
            Recipe::parse("gaussian-optfreq").unwrap(),
            Recipe::GaussianOptFreq
        );
        assert_eq!(Recipe::parse("optfreq").unwrap(), Recipe::GaussianOptFreq);
        assert_eq!(Recipe::parse("orca-final-sp").unwrap(), Recipe::OrcaFinalSp);
        assert_eq!(Recipe::parse("final-sp").unwrap(), Recipe::OrcaFinalSp);
        assert_eq!(
            Recipe::parse("free-energy").unwrap(),
            Recipe::FinalFreeEnergy
        );
        assert_eq!(Recipe::parse("shermo").unwrap(), Recipe::FinalFreeEnergy);
        assert_eq!(
            Recipe::parse("standard-route").unwrap(),
            Recipe::StandardFreeEnergy
        );
        assert_eq!(
            Recipe::parse("combine-free-energy").unwrap(),
            Recipe::StandardFreeEnergy
        );
        assert!(Recipe::parse("gaussian-opt-only").is_err());
    }

    #[test]
    fn list_includes_named_recipes() {
        let table = recipe_list_table();
        assert!(table.contains("xtb-preopt"));
        assert!(table.contains("xtb-preopt.toml"));
        assert!(table.contains("crest-sample"));
        assert!(table.contains("crest-sample.toml"));
        assert!(table.contains("orca-opt"));
        assert!(table.contains("orca-opt.toml"));
        assert!(table.contains("orca-sp"));
        assert!(table.contains("orca-sp.toml"));
        assert!(table.contains("orca-freq"));
        assert!(table.contains("orca-freq.toml"));
        assert!(table.contains("gaussian-optfreq"));
        assert!(table.contains("gaussian-optfreq.toml"));
        assert!(table.contains("orca-final-sp"));
        assert!(table.contains("orca-final-sp.toml"));
        assert!(table.contains("final-free-energy"));
        assert!(table.contains("final-free-energy.toml"));
        assert!(table.contains("standard-free-energy"));
        assert!(table.contains("standard-free-energy.toml"));
    }

    #[test]
    fn recipes_have_expected_sections() {
        for recipe in all_recipes() {
            let text = recipe_text(*recipe);
            assert!(text.contains("[workflow]"));
            assert!(text.contains("[isostat]"));
        }
        assert!(recipe_text(Recipe::XtbPreopt).contains("[run]"));
        assert!(recipe_text(Recipe::XtbPreopt).contains("[xtb]"));
        assert!(recipe_text(Recipe::XtbPreopt).contains("[resources]"));
        assert!(!recipe_text(Recipe::XtbPreopt).contains("parallel = "));
        assert!(recipe_text(Recipe::XtbPreopt).contains("[scheduler]"));
        assert!(recipe_text(Recipe::CrestSample).contains("source = \"sample\""));
        assert!(recipe_text(Recipe::CrestSample).contains("[crest]"));
        assert!(recipe_text(Recipe::CrestSample).contains("[resources]"));
        assert!(!recipe_text(Recipe::CrestSample).contains("threads = "));
        assert!(recipe_text(Recipe::OrcaOpt).contains("backend = \"orca\""));
        assert!(recipe_text(Recipe::OrcaOpt).contains("[orca]"));
        assert!(recipe_text(Recipe::OrcaOpt).contains("[resources]"));
        assert!(!recipe_text(Recipe::OrcaOpt).contains("pal = "));
        assert!(recipe_text(Recipe::OrcaOpt).contains("[scheduler]"));
        assert!(recipe_text(Recipe::OrcaSp).contains("backend = \"orca\""));
        assert!(recipe_text(Recipe::OrcaSp).contains("orca-sp.inp"));
        assert!(recipe_text(Recipe::OrcaSp).contains("[scheduler]"));
        assert!(recipe_text(Recipe::OrcaFreq).contains("backend = \"orca\""));
        assert!(recipe_text(Recipe::OrcaFreq).contains("orca-freq.inp"));
        assert!(recipe_text(Recipe::OrcaFreq).contains("Freq XYZFILE"));
        assert!(recipe_text(Recipe::OrcaFreq).contains("[scheduler]"));
        assert!(recipe_text(Recipe::GaussianOptFreq).contains("backend = \"gaussian\""));
        assert!(recipe_text(Recipe::GaussianOptFreq).contains("gaussian-optfreq.gjf"));
        assert!(recipe_text(Recipe::GaussianOptFreq).contains("Opt Freq"));
        assert!(recipe_text(Recipe::GaussianOptFreq).contains("[resources]"));
        assert!(!recipe_text(Recipe::GaussianOptFreq).contains("nprocshared = "));
        assert!(recipe_text(Recipe::GaussianOptFreq).contains("[scheduler]"));
        assert!(recipe_text(Recipe::OrcaFinalSp).contains("backend = \"orca\""));
        assert!(recipe_text(Recipe::OrcaFinalSp).contains("orca-final-sp.inp"));
        assert!(recipe_text(Recipe::OrcaFinalSp).contains("outputs/cluster.gaussian-optfreq.xyz"));
        assert!(recipe_text(Recipe::OrcaFinalSp).contains("[scheduler]"));
        assert!(recipe_text(Recipe::FinalFreeEnergy).contains("source = \"thermo\""));
        assert!(recipe_text(Recipe::FinalFreeEnergy).contains("[thermo]"));
        assert!(recipe_text(Recipe::FinalFreeEnergy).contains("energy_key = \"G\""));
        assert!(recipe_text(Recipe::FinalFreeEnergy).contains("outputs/isomers.free-energy.xyz"));
        assert!(recipe_text(Recipe::StandardFreeEnergy).contains("source = \"isostat\""));
        assert!(recipe_text(Recipe::StandardFreeEnergy).contains("thermo combine"));
        assert!(recipe_text(Recipe::StandardFreeEnergy)
            .contains("outputs/isomers.final-free-energy.xyz"));
    }
}
