use crate::cli::help::{print_project_help, print_recipe_help, print_script_help};
use crate::cli::writers::{
    parse_init_args, parse_project_init_args, parse_recipe_write_args, parse_script_write_args,
};
use sayuki_clus::init::{init_project, template_text};
use sayuki_clus::project::{init_project_directory, project_template_text, ProjectTemplate};
use sayuki_clus::recipe::{recipe_list_table, recipe_text, write_recipe};
use sayuki_clus::script::{script_text, write_script};
use sayuki_clus::{Result, SayukiError};

// Writer commands are still CLI-layer code even though the library owns the
// actual file generation. They decide when --print bypasses filesystem writes,
// which review command to show next, and how no-overwrite-by-default behavior
// is reported to users.
pub(crate) fn cmd_init(args: &[String]) -> Result<()> {
    let options = parse_init_args(args)?;
    if options.print_stdout {
        print!("{}", template_text(options.template));
        return Ok(());
    }
    let result = init_project(&options)?;
    if result.written {
        println!(
            "Wrote {} template to {}",
            result.template.as_str(),
            result.output_path.display()
        );
        println!(
            "Review with: sayukiclus workflow --config {} --dry-run",
            result.output_path.display()
        );
    }
    Ok(())
}

pub(crate) fn cmd_project(args: &[String]) -> Result<()> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_project_help();
        return Ok(());
    }

    match args[0].as_str() {
        "init" | "new" => {
            let options = parse_project_init_args(&args[1..])?;
            if options.print_stdout {
                print!("{}", project_template_text(options.template));
                return Ok(());
            }
            let result = init_project_directory(&options)?;
            if result.written {
                println!(
                    "Wrote {} project to {}",
                    result.template.name(),
                    result.output_dir.display()
                );
                println!("Wrote {} file(s)", result.files.len());
                let first_config = match result.template {
                    ProjectTemplate::LabGaussianOrca => "00-crest-100c.toml",
                    ProjectTemplate::LabQuick => "00-crest-xtb.toml",
                };
                println!(
                    "Next: cd {} && sayukiclus workflow --config {} --dry-run",
                    result.output_dir.display(),
                    first_config
                );
            }
            Ok(())
        }
        other => Err(SayukiError::new(format!(
            "unknown project subcommand: {}",
            other
        ))),
    }
}

pub(crate) fn cmd_recipe(args: &[String]) -> Result<()> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_recipe_help();
        return Ok(());
    }

    match args[0].as_str() {
        "list" => {
            if args.len() > 1 {
                return Err(SayukiError::new(format!(
                    "unknown recipe list option: {}",
                    args[1]
                )));
            }
            print!("{}", recipe_list_table());
            Ok(())
        }
        "write" => {
            let options = parse_recipe_write_args(&args[1..])?;
            if options.print_stdout {
                print!("{}", recipe_text(options.recipe));
                return Ok(());
            }
            let result = write_recipe(&options)?;
            if result.written {
                println!(
                    "Wrote {} recipe to {}",
                    result.recipe.name(),
                    result.output_path.display()
                );
                println!(
                    "Review with: sayukiclus workflow --config {} --dry-run",
                    result.output_path.display()
                );
            }
            Ok(())
        }
        other => Err(SayukiError::new(format!(
            "unknown recipe subcommand: {}",
            other
        ))),
    }
}

pub(crate) fn cmd_script(args: &[String]) -> Result<()> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_script_help();
        return Ok(());
    }

    match args[0].as_str() {
        "write" => {
            let options = parse_script_write_args(&args[1..])?;
            if options.print_stdout {
                print!("{}", script_text(&options));
                return Ok(());
            }
            let result = write_script(&options)?;
            if result.written {
                println!("Wrote script {}", result.output_path.display());
                println!("Run with: {} --dry-run", result.output_path.display());
            }
            Ok(())
        }
        other => Err(SayukiError::new(format!(
            "unknown script subcommand: {}",
            other
        ))),
    }
}
