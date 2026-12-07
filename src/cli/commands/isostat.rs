use crate::cli::help::print_isostat_help;
use crate::cli::output::{print_isostat_plan, print_isostat_summary, run_isostat_stage};
use crate::cli::parse::{
    load_config_arg, parse_energy_unit, parse_f64, parse_on_off, parse_topology_mode, parse_usize,
    parse_value, split_energy_keys,
};
use sayuki_core::{Result, SayukiError};
use sayuki_engine::isostat::{
    parse_atom_exclusion, parse_atom_selection, parse_dihedral_selection, parse_isostat_mode,
    IsostatOptions, IsostatOutputs, SweepRequest, TopologyMode,
};
use std::path::PathBuf;

// Extra result files are parsed in one place because `isostat` and `workflow`
// must accept the same flags: workflow's final stage is advertised as the same
// cleanup, and config-first tasks move between the two commands freely.
//
// Returns false for a flag this function does not own, so each command keeps
// its own "unknown option" error text. `--sweep-*` and `--sweep-output` turn the
// sweep on because asking for its grid or its file can only mean that. The last
// of `--sweep` and `--no-sweep` wins, which lets a CLI flag override a task file.
pub(crate) fn parse_isostat_output_arg(
    args: &[String],
    index: &mut usize,
    outputs: &mut IsostatOutputs,
) -> Result<bool> {
    match args[*index].as_str() {
        "--json" | "--json-output" => {
            outputs.json = Some(PathBuf::from(parse_value(args, index, "--json")?))
        }
        "--tsv" | "--tsv-output" => {
            outputs.tsv = Some(PathBuf::from(parse_value(args, index, "--tsv")?))
        }
        "--html" | "--html-output" => {
            outputs.html = Some(PathBuf::from(parse_value(args, index, "--html")?))
        }
        "--html-max-members" => {
            outputs.html_max_members = parse_usize(
                &parse_value(args, index, "--html-max-members")?,
                "--html-max-members",
            )?
        }
        "--sweep" => outputs.sweep.enabled = Some(true),
        "--no-sweep" => outputs.sweep.enabled = Some(false),
        "--sweep-energy" => {
            outputs.sweep.energy_kcal = Some(SweepRequest::parse_thresholds(
                &parse_value(args, index, "--sweep-energy")?,
                "--sweep-energy",
            )?);
            outputs.sweep.enabled = Some(true);
        }
        "--sweep-geom" | "--sweep-geometry" => {
            outputs.sweep.geometry_angstrom = Some(SweepRequest::parse_thresholds(
                &parse_value(args, index, "--sweep-geom")?,
                "--sweep-geom",
            )?);
            outputs.sweep.enabled = Some(true);
        }
        "--sweep-rmsd" => {
            outputs.sweep.rmsd_angstrom = Some(SweepRequest::parse_rmsd_thresholds(
                &parse_value(args, index, "--sweep-rmsd")?,
                "--sweep-rmsd",
            )?);
            outputs.sweep.enabled = Some(true);
        }
        "--sweep-output" => {
            outputs.sweep_output = Some(PathBuf::from(parse_value(args, index, "--sweep-output")?));
            outputs.sweep.enabled = Some(true);
        }
        "--extract-clusters" => {
            outputs.extract_clusters = Some(IsostatOutputs::parse_cluster_list(
                &parse_value(args, index, "--extract-clusters")?,
                "--extract-clusters",
            )?)
        }
        "--extract-output" => {
            outputs.extract_output =
                Some(PathBuf::from(parse_value(args, index, "--extract-output")?))
        }
        "--extract-align" => {
            outputs.extract_align = parse_on_off(
                &parse_value(args, index, "--extract-align")?,
                "--extract-align",
            )?
        }
        _ => return Ok(false),
    }
    Ok(true)
}

struct IsostatArgs {
    input: PathBuf,
    output: PathBuf,
    report_output: Option<PathBuf>,
    options: IsostatOptions,
    outputs: IsostatOutputs,
    quiet: bool,
    dry_run: bool,
}

// Isostat is the config-first cleanup command: task files establish paths and
// thresholds, then CLI flags override them for quick experiments. Keep this
// precedence identical to workflow's embedded isostat stage so dry-run plans
// and standalone cleanup stay interchangeable.
fn parse_isostat_args(args: &[String]) -> Result<IsostatArgs> {
    let mut input = PathBuf::from("isomers.xyz");
    let mut output = PathBuf::from("cluster.xyz");
    let mut report_output = None;
    let mut options = IsostatOptions::default();
    let mut outputs = IsostatOutputs::default();
    if let Some(config) = load_config_arg(args)? {
        if let Some(value) = config.isostat_input()? {
            input = value;
        }
        if let Some(value) = config.isostat_output()? {
            output = value;
        }
        if let Some(value) = config.isostat_report_output()? {
            report_output = Some(value);
        }
        config.apply_isostat(&mut options)?;
        config.apply_isostat_outputs(&mut outputs)?;
    }
    let mut quiet = false;
    let mut dry_run = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_isostat_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => input = PathBuf::from(parse_value(args, &mut index, "--input")?),
            "-o" | "--output" => output = PathBuf::from(parse_value(args, &mut index, "--output")?),
            "--report" | "--report-output" => {
                report_output = Some(PathBuf::from(parse_value(args, &mut index, "--report")?))
            }
            "--dry-run" => dry_run = true,
            "--mode" => {
                options.mode = parse_isostat_mode(&parse_value(args, &mut index, "--mode")?)?
            }
            "--geom-thresh" => {
                options.geom_threshold = parse_f64(
                    &parse_value(args, &mut index, "--geom-thresh")?,
                    "--geom-thresh",
                )?
            }
            "--energy-thresh" => {
                options.energy_threshold_kcal = Some(parse_f64(
                    &parse_value(args, &mut index, "--energy-thresh")?,
                    "--energy-thresh",
                )?)
            }
            "--energy-window" | "--ewin" => {
                options.energy_window_kcal = Some(parse_f64(
                    &parse_value(args, &mut index, "--energy-window")?,
                    "--energy-window",
                )?)
            }
            "--rmsd-thresh" | "--rmsd-threshold" | "--rmsd" => {
                options.rmsd_threshold_angstrom = Some(parse_f64(
                    &parse_value(args, &mut index, "--rmsd-thresh")?,
                    "--rmsd-thresh",
                )?)
            }
            "--subrmsd-atoms" | "--subrmsd" => {
                options.subrmsd_atoms = Some(parse_atom_selection(&parse_value(
                    args,
                    &mut index,
                    "--subrmsd-atoms",
                )?)?)
            }
            "--pca" | "--cluster-analysis" => options.pca = true,
            "--pca-components" | "--pccap" | "--pc-cap" => {
                options.pca_components = parse_usize(
                    &parse_value(args, &mut index, "--pca-components")?,
                    "--pca-components",
                )?
            }
            "--pca-exclude-atoms" | "--pcaex" | "--pca-exclude" => {
                options.pca_exclude_atoms = Some(parse_atom_exclusion(&parse_value(
                    args,
                    &mut index,
                    "--pca-exclude-atoms",
                )?)?)
            }
            "--dihedral-pca" | "--dihedral-pca-dihedrals" | "--dihedrals" => {
                options.dihedral_pca = Some(parse_dihedral_selection(&parse_value(
                    args,
                    &mut index,
                    "--dihedral-pca",
                )?)?)
            }
            "--kmeans" | "--k-means" | "--dihedral-kmeans" | "--dihedral-k-means" => {
                options.dihedral_kmeans = Some(parse_usize(
                    &parse_value(args, &mut index, "--kmeans")?,
                    "--kmeans",
                )?)
            }
            "--rot-thresh" | "--rot-threshold" | "--bthr" => {
                options.rotational_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--rot-thresh")?,
                    "--rot-thresh",
                )?)
            }
            "--boltzmann-thresh" | "--boltzmann-threshold" | "--min-weight" => {
                options.boltzmann_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--boltzmann-thresh")?,
                    "--boltzmann-thresh",
                )?)
            }
            "--cumulative-population" | "--cum-pop" => {
                options.cumulative_population = Some(parse_f64(
                    &parse_value(args, &mut index, "--cumulative-population")?,
                    "--cumulative-population",
                )?)
            }
            "--mirror-degeneracy" => {
                options.mirror_degeneracy = parse_on_off(
                    &parse_value(args, &mut index, "--mirror-degeneracy")?,
                    "--mirror-degeneracy",
                )?
            }
            "--topology-check" | "--topology" => {
                options.topology_mode =
                    parse_topology_mode(&parse_value(args, &mut index, "--topology-check")?)?
            }
            "--topology-scale" | "--bond-scale" => {
                options.topology_scale = parse_f64(
                    &parse_value(args, &mut index, "--topology-scale")?,
                    "--topology-scale",
                )?
            }
            "--topology-reference" | "--reference" | "--origin" => {
                options.topology_reference_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--topology-reference",
                )?));
                // A reference structure is only meaningful when filtering is on.
                // Keep this implicit enablement for older commands that passed
                // --topology-reference without also spelling out --topology-check.
                if options.topology_mode == TopologyMode::Off {
                    options.topology_mode = TopologyMode::Filter;
                }
            }
            "-T" | "--temperature" => {
                options.temperature = Some(parse_f64(&parse_value(args, &mut index, "-T")?, "-T")?)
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
            "--energy-unit" => {
                options.energy_unit = Some(parse_energy_unit(&parse_value(
                    args,
                    &mut index,
                    "--energy-unit",
                )?)?)
            }
            "-q" | "--quiet" => quiet = true,
            other => {
                if !parse_isostat_output_arg(args, &mut index, &mut outputs)? {
                    return Err(SayukiError::new(format!(
                        "unknown isostat option: {}",
                        other
                    )));
                }
            }
        }
        index += 1;
    }
    Ok(IsostatArgs {
        input,
        output,
        report_output,
        options,
        outputs,
        quiet,
        dry_run,
    })
}

pub(crate) fn cmd_isostat(args: &[String]) -> Result<()> {
    let IsostatArgs {
        input,
        output,
        report_output,
        options,
        outputs,
        quiet,
        dry_run,
    } = parse_isostat_args(args).map_err(SayukiError::into_usage)?;
    if dry_run {
        if !quiet {
            print_isostat_plan(
                &input,
                &output,
                report_output.as_deref(),
                &options,
                &outputs,
            )?;
            println!("Dry run only; no isostat output was written.");
        }
        return Ok(());
    }
    let run = run_isostat_stage(&input, &output, &report_output, &options, &outputs, quiet)?;
    if !quiet {
        print_isostat_summary(&run, &output);
    }
    Ok(())
}
