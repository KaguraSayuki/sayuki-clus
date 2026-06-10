use crate::taskfile::{write_executable_text_file, write_text_file};
use crate::{Result, SayukiError};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectTemplate {
    LabGaussianOrca,
}

impl ProjectTemplate {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.to_ascii_lowercase().replace('_', "-").as_str() {
            "lab-gaussian-orca" | "gaussian-orca" | "standard" | "standard-route"
            | "production" | "dopamine" => Ok(Self::LabGaussianOrca),
            _ => Err(SayukiError::new(format!(
                "unknown project template {}; supported templates: lab-gaussian-orca",
                raw
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::LabGaussianOrca => "lab-gaussian-orca",
        }
    }

    pub fn default_output_dir(self) -> &'static str {
        match self {
            Self::LabGaussianOrca => "sayuki-lab-gaussian-orca",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProjectInitOptions {
    pub template: ProjectTemplate,
    pub output_dir: PathBuf,
    pub force: bool,
    pub print_stdout: bool,
}

impl Default for ProjectInitOptions {
    fn default() -> Self {
        let template = ProjectTemplate::LabGaussianOrca;
        Self {
            template,
            output_dir: PathBuf::from(template.default_output_dir()),
            force: false,
            print_stdout: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProjectInitResult {
    pub template: ProjectTemplate,
    pub output_dir: PathBuf,
    pub files: Vec<PathBuf>,
    pub written: bool,
}

#[derive(Clone, Copy, Debug)]
struct ProjectFile {
    path: &'static str,
    contents: &'static str,
    executable: bool,
}

pub fn project_template_text(template: ProjectTemplate) -> &'static str {
    match template {
        ProjectTemplate::LabGaussianOrca => LAB_GAUSSIAN_ORCA_PROJECT,
    }
}

pub fn init_project_directory(options: &ProjectInitOptions) -> Result<ProjectInitResult> {
    if options.print_stdout {
        return Ok(ProjectInitResult {
            template: options.template,
            output_dir: options.output_dir.clone(),
            files: Vec::new(),
            written: false,
        });
    }

    let mut files = Vec::new();
    for file in project_files(options.template) {
        let output_path = options.output_dir.join(file.path);
        if file.executable {
            write_executable_text_file(&output_path, file.contents, options.force)?;
        } else {
            write_text_file(&output_path, file.contents, options.force)?;
        }
        files.push(output_path);
    }

    Ok(ProjectInitResult {
        template: options.template,
        output_dir: options.output_dir.clone(),
        files,
        written: true,
    })
}

fn project_files(template: ProjectTemplate) -> &'static [ProjectFile] {
    match template {
        ProjectTemplate::LabGaussianOrca => LAB_GAUSSIAN_ORCA_FILES,
    }
}

const LAB_GAUSSIAN_ORCA_FILES: &[ProjectFile] = &[
    ProjectFile {
        path: "sayuki.project.toml",
        contents: LAB_GAUSSIAN_ORCA_PROJECT,
        executable: false,
    },
    ProjectFile {
        path: "00-crest-100c.toml",
        contents: include_str!("../examples/lab-production/00-crest-100c.toml"),
        executable: false,
    },
    ProjectFile {
        path: "01-gaussian-optfreq.toml",
        contents: include_str!("../examples/lab-production/01-gaussian-optfreq.toml"),
        executable: false,
    },
    ProjectFile {
        path: "02-orca-final-sp.toml",
        contents: include_str!("../examples/lab-production/02-orca-final-sp.toml"),
        executable: false,
    },
    ProjectFile {
        path: "03-gaussian-thermo.toml",
        contents: include_str!("../examples/lab-production/03-gaussian-thermo.toml"),
        executable: false,
    },
    ProjectFile {
        path: "04-combine-free-energy.toml",
        contents: include_str!("../examples/lab-production/04-combine-free-energy.toml"),
        executable: false,
    },
    ProjectFile {
        path: "05-final-isostat.toml",
        contents: include_str!("../examples/lab-production/05-final-isostat.toml"),
        executable: false,
    },
    ProjectFile {
        path: "templates/crest-imtd-gc-100c.toml",
        contents: include_str!("../examples/lab-production/templates/crest-imtd-gc-100c.toml"),
        executable: false,
    },
    ProjectFile {
        path: "templates/gaussian-pbe0-631gdp-dcm.gjf",
        contents: include_str!("../examples/lab-production/templates/gaussian-pbe0-631gdp-dcm.gjf"),
        executable: false,
    },
    ProjectFile {
        path: "templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp",
        contents: include_str!(
            "../examples/lab-production/templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp"
        ),
        executable: false,
    },
    ProjectFile {
        path: "templates/xtb-preopt.xcontrol",
        contents: include_str!("../examples/lab-production/templates/xtb-preopt.xcontrol"),
        executable: false,
    },
    ProjectFile {
        path: "run-fast.sh",
        contents: include_str!("../examples/lab-production/run-fast.sh"),
        executable: true,
    },
    ProjectFile {
        path: "README.zh.md",
        contents: include_str!("../examples/lab-production/README.zh.md"),
        executable: false,
    },
];

const LAB_GAUSSIAN_ORCA_PROJECT: &str = r#"# SayukiClus project file.
# This indexes stage task files. The first implementation writes the project;
# the planned `sayukiclus stage` command will read this file as its entry point.

[project]
name = "lab-gaussian-orca"
template = "lab-gaussian-orca"
description = "CREST/GFN2-xTB sampling -> Gaussian optfreq -> ORCA high-level SP -> combined G"
default_input = "input.xyz"

[stage.crest]
command = "workflow"
config = "00-crest-100c.toml"
summary = "CREST/GFN2-xTB 100 C sampling and population cleanup"

[stage.gaussian-optfreq]
command = "workflow"
config = "01-gaussian-optfreq.toml"
summary = "Gaussian PBE0-D3(BJ) optfreq for selected conformers"
scheduler = "slurm"

[stage.orca-final-sp]
command = "workflow"
config = "02-orca-final-sp.toml"
summary = "ORCA wB97M-V/def2-TZVPP SMD single points"
scheduler = "slurm"

[stage.gaussian-thermo]
command = "thermo gaussian"
config = "03-gaussian-thermo.toml"
summary = "Read Gaussian frequency logs and write thermochemistry corrections"

[stage.combine-free-energy]
command = "thermo combine"
config = "04-combine-free-energy.toml"
summary = "Combine ORCA SP energies with Gaussian frequency corrections"

[stage.final-isostat]
command = "isostat"
config = "05-final-isostat.toml"
summary = "Final G-sorted ensemble cleanup"
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_project_template_aliases() {
        assert_eq!(
            ProjectTemplate::parse("gaussian-orca").unwrap(),
            ProjectTemplate::LabGaussianOrca
        );
        assert_eq!(
            ProjectTemplate::parse("standard-route").unwrap(),
            ProjectTemplate::LabGaussianOrca
        );
        assert!(ProjectTemplate::parse("unknown").is_err());
    }

    #[test]
    fn project_template_indexes_expected_stages() {
        let text = project_template_text(ProjectTemplate::LabGaussianOrca);
        assert!(text.contains("[project]"));
        assert!(text.contains("[stage.crest]"));
        assert!(text.contains("01-gaussian-optfreq.toml"));
        assert!(text.contains("thermo combine"));
    }
}
