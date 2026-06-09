use crate::{Result, SayukiError};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recipe {
    XtbPreopt,
}

impl Recipe {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "xtb-preopt" | "xtb" | "preopt" | "xtb-prescreen" => Ok(Self::XtbPreopt),
            _ => Err(SayukiError::new(format!(
                "unknown recipe {}; run 'sayukiclus recipe list'",
                raw
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::XtbPreopt => "xtb-preopt",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            Self::XtbPreopt => "xTB preoptimization followed by CREGEN-like isostat cleanup",
        }
    }

    pub fn default_output(self) -> &'static str {
        match self {
            Self::XtbPreopt => "xtb-preopt.toml",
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
    &[Recipe::XtbPreopt]
}

pub fn recipe_text(recipe: Recipe) -> &'static str {
    match recipe {
        Recipe::XtbPreopt => XTB_PREOPT_RECIPE,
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

    write_recipe_file(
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

fn write_recipe_file(path: &Path, contents: &str, force: bool) -> Result<()> {
    if path.exists() && !force {
        return Err(SayukiError::new(format!(
            "{} already exists; pass --force to overwrite",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, contents)?;
    Ok(())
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
isomers_output = "outputs/isomers.xtb.xyz"
report = "outputs/isostat.xtb.txt"

[run]
input = "traj.xyz"
output = "outputs/isomers.xtb.xyz"
backend = "xtb"
workdir = ".sayukiclus/xtb-preopt"
jobs = 8
resume = true
# For failed-frame recovery after `sayukiclus inspect --failed`:
# frames = "5,9-12"
# append = true

[xtb]
bin = "xtb"
gfn = "2"
opt_level = "tight"
acc = "0.5"
parallel = 4
# solvent = "water"
# solvent_model = "alpb"
# args = "--verbose"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_thresh = 0.25
report = "outputs/isostat.xtb.txt"
pca = true
pca_components = 2

[scheduler]
kind = "local"
# kind = "slurm"
# array_throttle = 32
# queue = "cpu"
# account = "project"
# time = "02:00:00"
# mem = "8G"
# cpus_per_task = 4
# prelude = "module load xtb"
# bin = "/path/to/sayukiclus"
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_recipe_aliases() {
        assert_eq!(Recipe::parse("xtb").unwrap(), Recipe::XtbPreopt);
        assert_eq!(Recipe::parse("xtb-prescreen").unwrap(), Recipe::XtbPreopt);
        assert!(Recipe::parse("dft-opt").is_err());
    }

    #[test]
    fn list_includes_xtb_preopt() {
        let table = recipe_list_table();
        assert!(table.contains("xtb-preopt"));
        assert!(table.contains("xtb-preopt.toml"));
    }

    #[test]
    fn xtb_preopt_recipe_has_expected_sections() {
        let text = recipe_text(Recipe::XtbPreopt);
        assert!(text.contains("[workflow]"));
        assert!(text.contains("[run]"));
        assert!(text.contains("[xtb]"));
        assert!(text.contains("[scheduler]"));
    }
}
