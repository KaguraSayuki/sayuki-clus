use crate::config::SayukiConfig;
use crate::taskfile::{write_executable_text_file, write_text_file};
use sayuki_core::{Result, SayukiError};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectTemplate {
    LabGaussianOrca,
    LabQuick,
}

impl ProjectTemplate {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.to_ascii_lowercase().replace('_', "-").as_str() {
            "lab-gaussian-orca" | "gaussian-orca" | "standard" | "standard-route"
            | "production" | "dopamine" => Ok(Self::LabGaussianOrca),
            "lab-quick" | "quick" | "fast" | "crest-xtb" | "crest" | "xtb" => Ok(Self::LabQuick),
            _ => Err(SayukiError::new(format!(
                "unknown project template {}; supported templates: lab-gaussian-orca, lab-quick",
                raw
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::LabGaussianOrca => "lab-gaussian-orca",
            Self::LabQuick => "lab-quick",
        }
    }

    pub fn default_output_dir(self) -> &'static str {
        match self {
            Self::LabGaussianOrca => "sayuki-lab-gaussian-orca",
            Self::LabQuick => "sayuki-lab-quick",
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
struct ProjectScaffoldFile {
    path: &'static str,
    contents: &'static str,
    executable: bool,
}

#[derive(Clone, Debug)]
pub struct ProjectDefinition {
    pub path: PathBuf,
    pub root_dir: PathBuf,
    pub stages: Vec<ProjectStage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectStage {
    pub name: String,
    pub command: String,
    pub config_path: PathBuf,
    pub summary: String,
    pub scheduler: Option<String>,
    pub order: Option<usize>,
}

pub fn project_template_text(template: ProjectTemplate) -> &'static str {
    match template {
        ProjectTemplate::LabGaussianOrca => LAB_GAUSSIAN_ORCA_PROJECT,
        ProjectTemplate::LabQuick => LAB_QUICK_PROJECT,
    }
}

pub fn load_project(path: impl AsRef<Path>) -> Result<ProjectDefinition> {
    let path = path.as_ref();
    let config = SayukiConfig::load(path)?;
    let root_dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let mut stages = Vec::new();
    for section in config.section_names() {
        let Some(name) = section.strip_prefix("stage.") else {
            continue;
        };
        let command = config
            .get_string_value(&section, &["command"])?
            .unwrap_or_else(|| "workflow".to_string());
        let config_path = config
            .get_string_value(&section, &["config", "task", "taskfile"])?
            .ok_or_else(|| SayukiError::new(format!("[{}].config is required", section)))?;
        let summary = config
            .get_string_value(&section, &["summary", "description"])?
            .unwrap_or_default();
        let scheduler = config.get_string_value(&section, &["scheduler"])?;
        let order = config.get_usize_value(&section, &["order"])?;
        stages.push(ProjectStage {
            name: name.to_string(),
            command,
            config_path: PathBuf::from(config_path),
            summary,
            scheduler,
            order,
        });
    }
    stages.sort_by(|a, b| {
        a.order
            .unwrap_or(usize::MAX)
            .cmp(&b.order.unwrap_or(usize::MAX))
            .then_with(|| a.config_path.cmp(&b.config_path))
            .then_with(|| a.name.cmp(&b.name))
    });
    if stages.is_empty() {
        return Err(SayukiError::new(format!(
            "{} has no [stage.<name>] sections",
            path.display()
        )));
    }
    Ok(ProjectDefinition {
        path: path.to_path_buf(),
        root_dir,
        stages,
    })
}

impl ProjectDefinition {
    pub fn stage(&self, name: &str) -> Result<&ProjectStage> {
        self.stages
            .iter()
            .find(|stage| stage.name == name)
            .ok_or_else(|| {
                SayukiError::new(format!(
                    "unknown stage {}; run 'sayukiclus stage list'",
                    name
                ))
            })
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

fn project_files(template: ProjectTemplate) -> &'static [ProjectScaffoldFile] {
    match template {
        ProjectTemplate::LabGaussianOrca => LAB_GAUSSIAN_ORCA_FILES,
        ProjectTemplate::LabQuick => LAB_QUICK_FILES,
    }
}

const LAB_GAUSSIAN_ORCA_FILES: &[ProjectScaffoldFile] = &[
    ProjectScaffoldFile {
        path: "sayuki.project.toml",
        contents: LAB_GAUSSIAN_ORCA_PROJECT,
        executable: false,
    },
    ProjectScaffoldFile {
        path: "00-crest-100c.toml",
        contents: include_str!("../../../examples/lab-production/00-crest-100c.toml"),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "01-gaussian-optfreq.toml",
        contents: include_str!("../../../examples/lab-production/01-gaussian-optfreq.toml"),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "02-orca-final-sp.toml",
        contents: include_str!("../../../examples/lab-production/02-orca-final-sp.toml"),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "03-gaussian-thermo.toml",
        contents: include_str!("../../../examples/lab-production/03-gaussian-thermo.toml"),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "04-combine-free-energy.toml",
        contents: include_str!("../../../examples/lab-production/04-combine-free-energy.toml"),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "05-final-isostat.toml",
        contents: include_str!("../../../examples/lab-production/05-final-isostat.toml"),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "templates/crest-imtd-gc-100c.toml",
        contents: include_str!(
            "../../../examples/lab-production/templates/crest-imtd-gc-100c.toml"
        ),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "templates/gaussian-pbe0-631gdp-dcm.gjf",
        contents: include_str!(
            "../../../examples/lab-production/templates/gaussian-pbe0-631gdp-dcm.gjf"
        ),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp",
        contents: include_str!(
            "../../../examples/lab-production/templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp"
        ),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "templates/xtb-preopt.xcontrol",
        contents: include_str!("../../../examples/lab-production/templates/xtb-preopt.xcontrol"),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "run-fast.sh",
        contents: include_str!("../../../examples/lab-production/run-fast.sh"),
        executable: true,
    },
    ProjectScaffoldFile {
        path: "README.zh.md",
        contents: include_str!("../../../examples/lab-production/README.zh.md"),
        executable: false,
    },
];

const LAB_QUICK_FILES: &[ProjectScaffoldFile] = &[
    ProjectScaffoldFile {
        path: "sayuki.project.toml",
        contents: LAB_QUICK_PROJECT,
        executable: false,
    },
    ProjectScaffoldFile {
        path: "00-crest-xtb.toml",
        contents: include_str!("../../../examples/lab-quick/00-crest-xtb.toml"),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "templates/crest-imtd-gc-100c.toml",
        contents: include_str!("../../../examples/lab-quick/templates/crest-imtd-gc-100c.toml"),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "templates/xtb-preopt.xcontrol",
        contents: include_str!("../../../examples/lab-quick/templates/xtb-preopt.xcontrol"),
        executable: false,
    },
    ProjectScaffoldFile {
        path: "run-quick.sh",
        contents: include_str!("../../../examples/lab-quick/run-quick.sh"),
        executable: true,
    },
    ProjectScaffoldFile {
        path: "README.zh.md",
        contents: include_str!("../../../examples/lab-quick/README.zh.md"),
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
order = 10
command = "workflow"
config = "00-crest-100c.toml"
summary = "CREST/GFN2-xTB 100 C sampling and population cleanup"

[stage.gaussian-optfreq]
order = 20
command = "workflow"
config = "01-gaussian-optfreq.toml"
summary = "Gaussian PBE0-D3(BJ) optfreq for selected conformers"
scheduler = "slurm"

[stage.orca-final-sp]
order = 30
command = "workflow"
config = "02-orca-final-sp.toml"
summary = "ORCA wB97M-V/def2-TZVPP SMD single points"
scheduler = "slurm"

[stage.gaussian-thermo]
order = 40
command = "workflow"
config = "03-gaussian-thermo.toml"
summary = "Read Gaussian frequency logs and sort by thermochemistry"

[stage.combine-free-energy]
order = 50
command = "thermo combine"
config = "04-combine-free-energy.toml"
summary = "Combine ORCA SP energies with Gaussian frequency corrections"

[stage.final-isostat]
order = 60
command = "isostat"
config = "05-final-isostat.toml"
summary = "Final G-sorted ensemble cleanup"
"#;

const LAB_QUICK_PROJECT: &str = r#"# SayukiClus quick project file.
# CREST/GFN2-xTB only. Use lab-gaussian-orca when you want Gaussian/ORCA follow-up.

[project]
name = "lab-quick"
template = "lab-quick"
description = "CREST/GFN2-xTB sampling and population cleanup only"
default_input = "input.xyz"

[stage.crest-xtb]
order = 10
command = "workflow"
config = "00-crest-xtb.toml"
summary = "CREST/GFN2-xTB 100 C sampling and population cleanup"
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
        assert_eq!(
            ProjectTemplate::parse("quick").unwrap(),
            ProjectTemplate::LabQuick
        );
        assert_eq!(
            ProjectTemplate::parse("crest-xtb").unwrap(),
            ProjectTemplate::LabQuick
        );
        assert!(ProjectTemplate::parse("unknown").is_err());
    }

    #[test]
    fn project_template_indexes_expected_stages() {
        let text = project_template_text(ProjectTemplate::LabGaussianOrca);
        assert!(text.contains("[project]"));
        assert!(text.contains("[stage.crest]"));
        assert!(text.contains("order = 10"));
        assert!(text.contains("01-gaussian-optfreq.toml"));
        assert!(text.contains("thermo combine"));
    }

    #[test]
    fn quick_project_template_indexes_crest_xtb_only() {
        let text = project_template_text(ProjectTemplate::LabQuick);
        assert!(text.contains("[stage.crest-xtb]"));
        assert!(text.contains("00-crest-xtb.toml"));
        assert!(!text.contains("[stage.gaussian"));
        assert!(!text.contains("[stage.orca"));
    }
}
