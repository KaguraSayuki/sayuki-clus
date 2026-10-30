use crate::cli::help::print_isostat_help;
use crate::cli::output::{print_isostat_plan, write_optional_report};
use crate::cli::parse::{
    load_config_arg, parse_energy_unit, parse_f64, parse_on_off, parse_topology_mode, parse_usize,
    parse_value, split_energy_keys,
};
use sayuki_clus::isostat::{
    parse_atom_exclusion, parse_atom_selection, parse_dihedral_selection, parse_isostat_mode,
    run_isostat, summary_table, IsostatOptions, TopologyMode,
};
use sayuki_clus::{Result, SayukiError};
use std::path::PathBuf;

// Isostat is the config-first cleanup command: task files establish paths and
// thresholds, then CLI flags override them for quick experiments. Keep this
// precedence identical to workflow's embedded isostat stage so dry-run plans
// and standalone cleanup stay interchangeable.
fn parse_isostat_args(
    args: &[String],
) -> Result<(
    PathBuf,
    PathBuf,
    Option<PathBuf>,
    IsostatOptions,
    bool,
    bool,
)> {
    let mut input = PathBuf::from("isomers.xyz");
    let mut output = PathBuf::from("cluster.xyz");
    let mut report_output = None;
    let mut options = IsostatOptions::default();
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
                options.mirror_degeneracy =
                    parse_on_off(&parse_value(args, &mut index, "--mirror-degeneracy")?)?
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
                return Err(SayukiError::new(format!(
                    "unknown isostat option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((input, output, report_output, options, quiet, dry_run))
}

pub(crate) fn cmd_isostat(args: &[String]) -> Result<()> {
    let (input, output, report_output, options, quiet, dry_run) = parse_isostat_args(args)?;
    if dry_run {
        if !quiet {
            print_isostat_plan(&input, &output, report_output.as_deref(), &options);
            println!("Dry run only; no isostat output was written.");
        }
        return Ok(());
    }
    let result = run_isostat(&input, &output, &options)?;
    write_optional_report(&report_output, &result, &input, &output, quiet)?;
    if !quiet {
        print!("{}", summary_table(&result));
        println!("\nWrote {}", output.display());
    }
    Ok(())
}
