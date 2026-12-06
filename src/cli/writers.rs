use crate::cli::help::{print_init_help, print_project_help, print_recipe_help, print_script_help};
use crate::cli::parse::parse_value;
use sayuki_core::{Result, SayukiError};
use sayuki_engine::init::{InitOptions, InitTemplate};
use sayuki_engine::project::{ProjectInitOptions, ProjectTemplate};
use sayuki_engine::recipe::{Recipe, RecipeWriteOptions};
use sayuki_engine::script::ScriptWriteOptions;
use std::path::PathBuf;

// Init, project-init, recipe, and script write commands share a "write a
// starter artifact" UX: positional names are accepted for speed, explicit flags
// are preferred in docs, existing files are protected by default, and
// --print/--stdout must not create files. Keep those parser conventions
// together while the command execution paths are still being split out of
// main.rs.
pub(crate) fn parse_init_args(args: &[String]) -> Result<InitOptions> {
    let mut options = InitOptions::default();
    let mut template_was_set = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_init_help();
                std::process::exit(0);
            }
            "--template" => {
                options.template =
                    InitTemplate::parse(&parse_value(args, &mut index, "--template")?)?;
                template_was_set = true;
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--force" => options.force = true,
            "--print" | "--stdout" => options.print_stdout = true,
            other if !other.starts_with('-') && !template_was_set => {
                options.template = InitTemplate::parse(other)?;
                template_was_set = true;
            }
            other => {
                return Err(SayukiError::new(format!("unknown init option: {}", other)));
            }
        }
        index += 1;
    }
    Ok(options)
}

pub(crate) fn parse_project_init_args(args: &[String]) -> Result<ProjectInitOptions> {
    let mut options = ProjectInitOptions::default();
    let mut template_was_set = false;
    let mut output_was_set = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_project_help();
                std::process::exit(0);
            }
            "--template" => {
                options.template =
                    ProjectTemplate::parse(&parse_value(args, &mut index, "--template")?)?;
                if !output_was_set {
                    options.output_dir = PathBuf::from(options.template.default_output_dir());
                }
                template_was_set = true;
            }
            "-o" | "--output" => {
                options.output_dir = PathBuf::from(parse_value(args, &mut index, "--output")?);
                output_was_set = true;
            }
            "--force" => options.force = true,
            "--print" | "--stdout" => options.print_stdout = true,
            other if !other.starts_with('-') && !template_was_set => {
                options.template = ProjectTemplate::parse(other)?;
                if !output_was_set {
                    options.output_dir = PathBuf::from(options.template.default_output_dir());
                }
                template_was_set = true;
            }
            other => {
                return Err(SayukiError::new(format!(
                    "unknown project init option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok(options)
}

pub(crate) fn parse_recipe_write_args(args: &[String]) -> Result<RecipeWriteOptions> {
    let mut recipe = None;
    let mut output_path = None;
    let mut force = false;
    let mut print_stdout = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_recipe_help();
                std::process::exit(0);
            }
            "--recipe" => {
                recipe = Some(Recipe::parse(&parse_value(args, &mut index, "--recipe")?)?)
            }
            "-o" | "--output" => {
                output_path = Some(PathBuf::from(parse_value(args, &mut index, "--output")?))
            }
            "--force" => force = true,
            "--print" | "--stdout" => print_stdout = true,
            other if !other.starts_with('-') && recipe.is_none() => {
                recipe = Some(Recipe::parse(other)?)
            }
            other => {
                return Err(SayukiError::new(format!(
                    "unknown recipe write option: {}",
                    other
                )));
            }
        }
        index += 1;
    }

    let recipe = recipe.ok_or_else(|| {
        SayukiError::new("recipe write requires a recipe name; run 'sayukiclus recipe list'")
    })?;
    let output_path = output_path.unwrap_or_else(|| PathBuf::from(recipe.default_output()));
    Ok(RecipeWriteOptions {
        recipe,
        output_path,
        force,
        print_stdout,
    })
}

pub(crate) fn parse_script_write_args(args: &[String]) -> Result<ScriptWriteOptions> {
    let mut options = ScriptWriteOptions::default();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_script_help();
                std::process::exit(0);
            }
            "--config" => {
                options.config_path = PathBuf::from(parse_value(args, &mut index, "--config")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--force" => options.force = true,
            "--print" | "--stdout" => options.print_stdout = true,
            "--no-doctor" => options.doctor = false,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown script write option: {}",
                    other
                )));
            }
        }
        index += 1;
    }
    Ok(options)
}
