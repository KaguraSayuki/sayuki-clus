use sayuki_clus::isostat::{run_isostat, summary_table, IsostatOptions};
use sayuki_clus::run::{inspect_run, inspect_table, run_batch, RunBackend, RunOptions};
use sayuki_clus::{Result, SayukiError};
use std::env;
use std::path::PathBuf;

fn print_help() {
    println!(
        "sayukiclus\n\nUSAGE:\n  sayukiclus <COMMAND> [OPTIONS]\n\nCOMMANDS:\n  isostat   Deduplicate and sort multi-frame XYZ structures\n  run       Split traj.xyz, run an external command per frame, collect isomers.xyz\n  workflow  Run frame jobs and then isostat in one step\n  inspect   Inspect a .sayukiclus run directory\n\nRun 'sayukiclus <COMMAND> --help' for command options."
    );
}

fn print_isostat_help() {
    println!(
        "USAGE:\n  sayukiclus isostat [OPTIONS]\n\nOPTIONS:\n  -i, --input <PATH>          Input multi-frame XYZ [default: isomers.xyz]\n  -o, --output <PATH>         Output clustered XYZ [default: cluster.xyz]\n      --geom-thresh <VALUE>   Geometry threshold in Angstrom [default: 0.1]\n      --energy-thresh <VALUE> Energy threshold in kcal/mol [default: 0.25]\n  -T <VALUE>                  Boltzmann temperature in K [default: 298.15]\n      --top <N>               Keep only first N clusters after energy sorting\n      --energy-key <KEYS>     Comma/space separated comment keys used as energy labels\n  -q, --quiet                 Suppress table output"
    );
}

fn print_run_help() {
    println!(
        "USAGE:\n  sayukiclus run [OPTIONS]\n\nOPTIONS:\n  -i, --input <PATH>          Input multi-frame XYZ [default: traj.xyz]\n  -o, --output <PATH>         Output multi-frame XYZ [default: isomers.xyz]\n      --command <COMMAND>     Shell command run in each frame directory\n      --backend <NAME>        Backend preset: generic, xtb [default: generic]\n      --xtb-bin <COMMAND>     xTB executable used by --backend xtb [default: xtb]\n      --xtb-args <ARGS>       Extra xTB arguments appended after --opt\n      --charge <N>            Override per-frame charge\n      --multiplicity <N>      Override per-frame multiplicity\n      --uhf <N>               Override unpaired electron count\n      --result-xyz <PATH>     XYZ file produced by each frame command [default: input.xyz]\n      --workdir <PATH>        Work root [default: .sayukiclus/run-<timestamp>]\n      --first <N>             Only process the first N frames\n      --jobs <N>              Number of frame jobs to run concurrently [default: 1]\n      --resume                Reuse successful frame directories in --workdir\n      --energy-regex <REGEX>  Regex with capture group extracting Hartree energy from run.log\n  -q, --quiet                 Suppress status output\n\nCOMMAND PLACEHOLDERS:\n  {{input}} {{output}} {{index}} {{frame}} {{workdir}} {{charge}} {{multiplicity}} {{mult}} {{uhf}}"
    );
}

fn print_workflow_help() {
    println!(
        "USAGE:\n  sayukiclus workflow [OPTIONS]\n\nOPTIONS:\n  -i, --input <PATH>          Input multi-frame XYZ [default: traj.xyz]\n  -o, --output <PATH>         Output clustered XYZ [default: cluster.xyz]\n      --isomers-output <PATH> Intermediate isomers XYZ [default: isomers.xyz]\n      --command <COMMAND>     Shell command run in each frame directory\n      --backend <NAME>        Backend preset: generic, xtb [default: generic]\n      --xtb-bin <COMMAND>     xTB executable used by --backend xtb [default: xtb]\n      --xtb-args <ARGS>       Extra xTB arguments appended after --opt\n      --charge <N>            Override per-frame charge\n      --multiplicity <N>      Override per-frame multiplicity\n      --uhf <N>               Override unpaired electron count\n      --result-xyz <PATH>     XYZ file produced by each frame command [default: input.xyz]\n      --workdir <PATH>        Work root [default: .sayukiclus/run-<timestamp>]\n      --first <N>             Only process the first N frames\n      --jobs <N>              Number of frame jobs to run concurrently [default: 1]\n      --resume                Reuse successful frame directories in --workdir\n      --energy-regex <REGEX>  Regex with capture group extracting Hartree energy from run.log\n      --geom-thresh <VALUE>   Geometry threshold in Angstrom [default: 0.1]\n      --energy-thresh <VALUE> Energy threshold in kcal/mol [default: 0.25]\n  -T <VALUE>                  Boltzmann temperature in K [default: 298.15]\n  -q, --quiet                 Suppress status output\n\nCOMMAND PLACEHOLDERS:\n  {{input}} {{output}} {{index}} {{frame}} {{workdir}} {{charge}} {{multiplicity}} {{mult}} {{uhf}}"
    );
}

fn print_inspect_help() {
    println!(
        "USAGE:\n  sayukiclus inspect [PATH] [OPTIONS]\n\nOPTIONS:\n  -w, --workdir <PATH>        Run root or .sayukiclus directory [default: .sayukiclus]\n      --failed                Show only failed frame jobs\n  -h, --help                  Show this help"
    );
}

fn parse_value(args: &[String], index: &mut usize, name: &str) -> Result<String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| SayukiError::new(format!("{} requires a value", name)))
}

fn parse_f64(raw: &str, name: &str) -> Result<f64> {
    raw.parse::<f64>()
        .map_err(|_| SayukiError::new(format!("{} expects a number, got {}", name, raw)))
}

fn parse_usize(raw: &str, name: &str) -> Result<usize> {
    raw.parse::<usize>()
        .map_err(|_| SayukiError::new(format!("{} expects an integer, got {}", name, raw)))
}

fn parse_i32(raw: &str, name: &str) -> Result<i32> {
    raw.parse::<i32>()
        .map_err(|_| SayukiError::new(format!("{} expects an integer, got {}", name, raw)))
}

fn parse_backend(raw: &str) -> Result<RunBackend> {
    match raw.to_ascii_lowercase().as_str() {
        "generic" => Ok(RunBackend::Generic),
        "xtb" => Ok(RunBackend::Xtb),
        other => Err(SayukiError::new(format!(
            "--backend expects generic or xtb, got {}",
            other
        ))),
    }
}

fn split_energy_keys(raw: &str) -> Vec<String> {
    raw.replace(',', " ")
        .split_whitespace()
        .map(|item| item.to_string())
        .collect()
}

fn parse_isostat_args(args: &[String]) -> Result<(PathBuf, PathBuf, IsostatOptions, bool)> {
    let mut input = PathBuf::from("isomers.xyz");
    let mut output = PathBuf::from("cluster.xyz");
    let mut options = IsostatOptions::default();
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_isostat_help();
                std::process::exit(0);
            }
            "-i" | "--input" => input = PathBuf::from(parse_value(args, &mut index, "--input")?),
            "-o" | "--output" => output = PathBuf::from(parse_value(args, &mut index, "--output")?),
            "--geom-thresh" => {
                options.geom_threshold = parse_f64(
                    &parse_value(args, &mut index, "--geom-thresh")?,
                    "--geom-thresh",
                )?
            }
            "--energy-thresh" => {
                options.energy_threshold_kcal = parse_f64(
                    &parse_value(args, &mut index, "--energy-thresh")?,
                    "--energy-thresh",
                )?
            }
            "-T" | "--temperature" => {
                options.temperature = parse_f64(&parse_value(args, &mut index, "-T")?, "-T")?
            }
            "--top" => {
                options.top = Some(parse_usize(
                    &parse_value(args, &mut index, "--top")?,
                    "--top",
                )?)
            }
            "--energy-key" => {
                let keys = split_energy_keys(&parse_value(args, &mut index, "--energy-key")?);
                if !keys.is_empty() {
                    options.energy_keys = Some(keys);
                }
            }
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown isostat option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((input, output, options, quiet))
}

fn parse_run_args(args: &[String]) -> Result<(RunOptions, bool)> {
    let mut options = RunOptions::default();
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_run_help();
                std::process::exit(0);
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--command" => options.command_template = parse_value(args, &mut index, "--command")?,
            "--backend" => {
                options.backend = parse_backend(&parse_value(args, &mut index, "--backend")?)?
            }
            "--xtb-bin" => options.xtb_bin = parse_value(args, &mut index, "--xtb-bin")?,
            "--xtb-args" => options.xtb_args = parse_value(args, &mut index, "--xtb-args")?,
            "--charge" => {
                options.charge = Some(parse_i32(
                    &parse_value(args, &mut index, "--charge")?,
                    "--charge",
                )?)
            }
            "--multiplicity" | "--mult" => {
                options.multiplicity = Some(parse_i32(
                    &parse_value(args, &mut index, "--multiplicity")?,
                    "--multiplicity",
                )?)
            }
            "--uhf" => {
                options.uhf = Some(parse_i32(
                    &parse_value(args, &mut index, "--uhf")?,
                    "--uhf",
                )?)
            }
            "--result-xyz" => options.result_xyz = parse_value(args, &mut index, "--result-xyz")?,
            "--workdir" => {
                options.work_root = Some(PathBuf::from(parse_value(args, &mut index, "--workdir")?))
            }
            "--first" => {
                options.first = Some(parse_usize(
                    &parse_value(args, &mut index, "--first")?,
                    "--first",
                )?)
            }
            "--jobs" => {
                options.jobs = parse_usize(&parse_value(args, &mut index, "--jobs")?, "--jobs")?
            }
            "--resume" => options.resume = true,
            "--energy-regex" => {
                options.energy_regex = Some(parse_value(args, &mut index, "--energy-regex")?)
            }
            "-q" | "--quiet" => quiet = true,
            other => return Err(SayukiError::new(format!("unknown run option: {}", other))),
        }
        index += 1;
    }
    Ok((options, quiet))
}

fn parse_workflow_args(args: &[String]) -> Result<(RunOptions, PathBuf, IsostatOptions, bool)> {
    let mut run_options = RunOptions::default();
    let mut cluster_output = PathBuf::from("cluster.xyz");
    let mut iso_options = IsostatOptions::default();
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_workflow_help();
                std::process::exit(0);
            }
            "-i" | "--input" => {
                run_options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                cluster_output = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--isomers-output" => {
                run_options.output_path =
                    PathBuf::from(parse_value(args, &mut index, "--isomers-output")?)
            }
            "--command" => {
                run_options.command_template = parse_value(args, &mut index, "--command")?
            }
            "--backend" => {
                run_options.backend = parse_backend(&parse_value(args, &mut index, "--backend")?)?
            }
            "--xtb-bin" => run_options.xtb_bin = parse_value(args, &mut index, "--xtb-bin")?,
            "--xtb-args" => run_options.xtb_args = parse_value(args, &mut index, "--xtb-args")?,
            "--charge" => {
                run_options.charge = Some(parse_i32(
                    &parse_value(args, &mut index, "--charge")?,
                    "--charge",
                )?)
            }
            "--multiplicity" | "--mult" => {
                run_options.multiplicity = Some(parse_i32(
                    &parse_value(args, &mut index, "--multiplicity")?,
                    "--multiplicity",
                )?)
            }
            "--uhf" => {
                run_options.uhf = Some(parse_i32(
                    &parse_value(args, &mut index, "--uhf")?,
                    "--uhf",
                )?)
            }
            "--result-xyz" => {
                run_options.result_xyz = parse_value(args, &mut index, "--result-xyz")?
            }
            "--workdir" => {
                run_options.work_root =
                    Some(PathBuf::from(parse_value(args, &mut index, "--workdir")?))
            }
            "--first" => {
                run_options.first = Some(parse_usize(
                    &parse_value(args, &mut index, "--first")?,
                    "--first",
                )?)
            }
            "--jobs" => {
                run_options.jobs = parse_usize(&parse_value(args, &mut index, "--jobs")?, "--jobs")?
            }
            "--resume" => run_options.resume = true,
            "--energy-regex" => {
                run_options.energy_regex = Some(parse_value(args, &mut index, "--energy-regex")?)
            }
            "--geom-thresh" => {
                iso_options.geom_threshold = parse_f64(
                    &parse_value(args, &mut index, "--geom-thresh")?,
                    "--geom-thresh",
                )?
            }
            "--energy-thresh" => {
                iso_options.energy_threshold_kcal = parse_f64(
                    &parse_value(args, &mut index, "--energy-thresh")?,
                    "--energy-thresh",
                )?
            }
            "-T" | "--temperature" => {
                iso_options.temperature = parse_f64(&parse_value(args, &mut index, "-T")?, "-T")?
            }
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown workflow option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((run_options, cluster_output, iso_options, quiet))
}

fn parse_inspect_args(args: &[String]) -> Result<(PathBuf, bool)> {
    let mut path = PathBuf::from(".sayukiclus");
    let mut path_was_set = false;
    let mut failed_only = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_inspect_help();
                std::process::exit(0);
            }
            "-w" | "--workdir" => {
                path = PathBuf::from(parse_value(args, &mut index, "--workdir")?);
                path_was_set = true;
            }
            "--failed" => failed_only = true,
            other if !other.starts_with('-') && !path_was_set => {
                path = PathBuf::from(other);
                path_was_set = true;
            }
            other => {
                return Err(SayukiError::new(format!(
                    "unknown inspect option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((path, failed_only))
}

fn cmd_isostat(args: &[String]) -> Result<()> {
    let (input, output, options, quiet) = parse_isostat_args(args)?;
    let result = run_isostat(&input, &output, &options)?;
    if !quiet {
        print!("{}", summary_table(&result));
        println!("\nWrote {}", output.display());
    }
    Ok(())
}

fn cmd_run(args: &[String]) -> Result<()> {
    let (options, quiet) = parse_run_args(args)?;
    let runs = run_batch(&options)?;
    if !quiet {
        let reused = runs.iter().filter(|run| run.reused).count();
        println!("Completed {} frame job(s)", runs.len());
        if reused > 0 {
            println!("Reused {} completed frame job(s)", reused);
        }
        println!("Wrote {}", options.output_path.display());
    }
    Ok(())
}

fn cmd_workflow(args: &[String]) -> Result<()> {
    let (run_options, cluster_output, iso_options, quiet) = parse_workflow_args(args)?;
    let runs = run_batch(&run_options)?;
    let result = run_isostat(&run_options.output_path, &cluster_output, &iso_options)?;
    if !quiet {
        let reused = runs.iter().filter(|run| run.reused).count();
        println!("Completed {} frame job(s)", runs.len());
        if reused > 0 {
            println!("Reused {} completed frame job(s)", reused);
        }
        println!("Wrote {}", run_options.output_path.display());
        print!("{}", summary_table(&result));
        println!("\nWrote {}", cluster_output.display());
    }
    Ok(())
}

fn cmd_inspect(args: &[String]) -> Result<()> {
    let (path, failed_only) = parse_inspect_args(args)?;
    let summary = inspect_run(path)?;
    print!("{}", inspect_table(&summary, failed_only));
    Ok(())
}

fn run() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_help();
        return Ok(());
    }
    match args[0].as_str() {
        "isostat" => cmd_isostat(&args[1..]),
        "run" => cmd_run(&args[1..]),
        "workflow" => cmd_workflow(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        other => Err(SayukiError::new(format!("unknown command: {}", other))),
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("sayukiclus: {}", err);
        std::process::exit(1);
    }
}
