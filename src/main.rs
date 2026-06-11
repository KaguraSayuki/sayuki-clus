mod cli;

use crate::cli::commands::doctor::cmd_doctor;
use crate::cli::commands::generate::cmd_generate;
use crate::cli::commands::isostat::cmd_isostat;
use crate::cli::commands::run::cmd_run;
use crate::cli::commands::sample::cmd_sample;
use crate::cli::commands::stage::cmd_stage;
use crate::cli::commands::thermo::cmd_thermo;
use crate::cli::commands::utility::{cmd_inspect, cmd_run_worker};
use crate::cli::commands::workflow::{cmd_workflow, parse_workflow_args};
use crate::cli::commands::writers::{cmd_init, cmd_project, cmd_recipe, cmd_script};
use crate::cli::help::{
    print_doctor_help, print_generate_help, print_genmer_help, print_gentor_help, print_help,
    print_thermo_combine_help, print_thermo_ensemble_help, print_thermo_help,
    print_thermo_import_help, print_version,
};
use crate::cli::parse::{
    config_path_arg, load_config_arg, parse_f64, parse_rotor_mode, parse_u64, parse_usize,
    parse_value, WorkflowSource,
};
use sayuki_clus::doctor::DoctorOptions;
use sayuki_clus::generate::{
    parse_bond_spec, parse_genmer_acceptance_quota_spec, parse_genmer_centroid_region_spec,
    parse_genmer_distance_window_spec, parse_genmer_fixed_fragment_spec,
    parse_genmer_fragment_label_spec, parse_genmer_pair_distance_spec,
    parse_genmer_pair_distance_window_spec, parse_genmer_placement_center_spec,
    parse_genmer_placement_centers_spec, parse_genmer_region_label_spec,
    parse_genmer_region_requirement_spec, parse_gentor_atom_spec, parse_gentor_bond_pattern_spec,
    parse_torsion_spec, GenmerDedupMode, GenmerFragment, GenmerOptions, GenmerPlaneSide,
    GentorOptions, RotorMode,
};
use sayuki_clus::thermo::{
    parse_thermo_engine, parse_thermo_model, parse_thermo_standard_state_setting,
    ThermoCombineOptions, ThermoEnsembleOptions, ThermoImportOptions, ThermoOptions,
    ThermoStandardState,
};
use sayuki_clus::{Result, SayukiError};
use std::env;
use std::path::PathBuf;

pub(crate) enum GenerateCommand {
    Gentor(Box<GentorOptions>),
    Genmer(Box<GenmerOptions>),
}

fn parse_generate_gentor_args(args: &[String]) -> Result<(GentorOptions, bool)> {
    let mut options = GentorOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_gentor(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_gentor_help();
                std::process::exit(0);
            }
            "--config" => {
                parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--torsion" | "--torsions" => {
                let mut parsed = parse_torsion_spec(&parse_value(args, &mut index, "--torsion")?)?;
                options.torsions.append(&mut parsed);
            }
            "--auto-torsions" | "--auto-torsion" | "--auto" | "--detect-torsions" => {
                options.auto_torsions = true
            }
            "--auto-include-bonds" | "--include-bonds" | "--auto-only-bonds" => {
                let mut bonds =
                    parse_bond_spec(&parse_value(args, &mut index, "--auto-include-bonds")?)?;
                options.auto_include_bonds.append(&mut bonds);
            }
            "--auto-exclude-bonds" | "--exclude-bonds" | "--auto-skip-bonds" => {
                let mut bonds =
                    parse_bond_spec(&parse_value(args, &mut index, "--auto-exclude-bonds")?)?;
                options.auto_exclude_bonds.append(&mut bonds);
            }
            "--auto-include-patterns"
            | "--auto-include-pattern"
            | "--include-patterns"
            | "--include-pattern"
            | "--auto-only-patterns"
            | "--auto-only-pattern" => {
                let mut patterns = parse_gentor_bond_pattern_spec(&parse_value(
                    args,
                    &mut index,
                    "--auto-include-patterns",
                )?)?;
                options.auto_include_patterns.append(&mut patterns);
            }
            "--auto-exclude-patterns"
            | "--auto-exclude-pattern"
            | "--exclude-patterns"
            | "--exclude-pattern"
            | "--auto-skip-patterns"
            | "--auto-skip-pattern" => {
                let mut patterns = parse_gentor_bond_pattern_spec(&parse_value(
                    args,
                    &mut index,
                    "--auto-exclude-patterns",
                )?)?;
                options.auto_exclude_patterns.append(&mut patterns);
            }
            "--auto-include-atoms" | "--include-atoms" | "--auto-only-atoms" => {
                let mut atoms = parse_gentor_atom_spec(&parse_value(
                    args,
                    &mut index,
                    "--auto-include-atoms",
                )?)?;
                options.auto_include_atoms.append(&mut atoms);
            }
            "--auto-exclude-atoms" | "--exclude-atoms" | "--auto-skip-atoms" | "--freeze-atoms" => {
                let mut atoms = parse_gentor_atom_spec(&parse_value(
                    args,
                    &mut index,
                    "--auto-exclude-atoms",
                )?)?;
                options.auto_exclude_atoms.append(&mut atoms);
            }
            "--rotor-mode" | "--auto-torsion-mode" | "--rotor-perception" => {
                options.rotor_mode =
                    parse_rotor_mode(&parse_value(args, &mut index, "--rotor-mode")?)?
            }
            "--chemical-rotors" | "--strict-rotors" => options.rotor_mode = RotorMode::Chemical,
            "--simple-rotors" | "--legacy-rotors" => options.rotor_mode = RotorMode::Simple,
            "--count" | "-n" | "--frames" => {
                options.count = parse_usize(&parse_value(args, &mut index, "--count")?, "--count")?
            }
            "--seed" => {
                options.seed = parse_u64(&parse_value(args, &mut index, "--seed")?, "--seed")?
            }
            "--angle-step" | "--step" | "--grid" => {
                options.angle_step_deg = parse_f64(
                    &parse_value(args, &mut index, "--angle-step")?,
                    "--angle-step",
                )?
            }
            "--collision-min-distance" | "--collision" | "--min-distance" => {
                options.collision_min_distance = parse_f64(
                    &parse_value(args, &mut index, "--collision-min-distance")?,
                    "--collision-min-distance",
                )?
            }
            "--dedup-thresh"
            | "--dedup-threshold"
            | "--fingerprint-thresh"
            | "--fingerprint-threshold" => {
                options.dedup_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--dedup-thresh")?,
                    "--dedup-thresh",
                )?)
            }
            "--max-attempts" | "--attempts" => {
                options.max_attempts = Some(parse_usize(
                    &parse_value(args, &mut index, "--max-attempts")?,
                    "--max-attempts",
                )?)
            }
            "--report" | "--report-output" => {
                options.report_path =
                    Some(PathBuf::from(parse_value(args, &mut index, "--report")?))
            }
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown generate gentor option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((options, quiet))
}

fn parse_generate_genmer_args(args: &[String]) -> Result<(GenmerOptions, bool)> {
    let mut options = GenmerOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_genmer(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_genmer_help();
                std::process::exit(0);
            }
            "--config" => {
                parse_value(args, &mut index, "--config")?;
            }
            "--fragment" | "--frag" => {
                options.fragments.push(GenmerFragment {
                    path: PathBuf::from(parse_value(args, &mut index, "--fragment")?),
                    copies: 1,
                });
            }
            "--copies" | "--copy" | "--fragment-count" | "--fragment-copies" => {
                let copies = parse_usize(&parse_value(args, &mut index, "--copies")?, "--copies")?;
                let fragment = options.fragments.last_mut().ok_or_else(|| {
                    SayukiError::new("--copies must follow a --fragment <PATH> entry")
                })?;
                fragment.copies = copies;
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--count" | "-n" | "--frames" => {
                options.count = parse_usize(&parse_value(args, &mut index, "--count")?, "--count")?
            }
            "--seed" => {
                options.seed = parse_u64(&parse_value(args, &mut index, "--seed")?, "--seed")?
            }
            "--box-size" | "--box" => {
                options.box_size =
                    parse_f64(&parse_value(args, &mut index, "--box-size")?, "--box-size")?
            }
            "--min-distance" | "--min-dist" | "--collision-min-distance" | "--collision" => {
                options.min_distance = parse_f64(
                    &parse_value(args, &mut index, "--min-distance")?,
                    "--min-distance",
                )?
            }
            "--dedup-thresh"
            | "--dedup-threshold"
            | "--duplicate-thresh"
            | "--duplicate-threshold" => {
                options.dedup_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--dedup-thresh")?,
                    "--dedup-thresh",
                )?)
            }
            "--dedup-mode" | "--dedup-perception" => {
                options.dedup_mode =
                    GenmerDedupMode::parse(&parse_value(args, &mut index, "--dedup-mode")?)?
            }
            "--fragment-label"
            | "--fragment-labels"
            | "--fragment-symmetry-label"
            | "--fragment-symmetry-labels"
            | "--symmetry-label"
            | "--symmetry-labels" => {
                options
                    .fragment_labels
                    .extend(parse_genmer_fragment_label_spec(&parse_value(
                        args,
                        &mut index,
                        "--fragment-label",
                    )?)?)
            }
            "--acceptance-quota"
            | "--acceptance-quotas"
            | "--accepted-quota"
            | "--accepted-quotas"
            | "--quota"
            | "--quotas" => options
                .acceptance_quotas
                .extend(parse_genmer_acceptance_quota_spec(&parse_value(
                    args,
                    &mut index,
                    "--acceptance-quota",
                )?)?),
            "--fixed-fragment" | "--host-fragment" | "--fixed-host" => {
                options.fixed_fragment = Some(parse_usize(
                    &parse_value(args, &mut index, "--fixed-fragment")?,
                    "--fixed-fragment",
                )?)
            }
            "--fixed-fragments" | "--host-fragments" | "--fixed-hosts" => options
                .fixed_fragments
                .extend(parse_genmer_fixed_fragment_spec(&parse_value(
                    args,
                    &mut index,
                    "--fixed-fragments",
                )?)?),
            "--placement-center" | "--center" | "--origin" => {
                options.placement_center = Some(parse_genmer_placement_center_spec(&parse_value(
                    args,
                    &mut index,
                    "--placement-center",
                )?)?)
            }
            "--min-radius" | "--placement-min-radius" | "--shell-min-radius" => {
                options.placement_min_radius = Some(parse_f64(
                    &parse_value(args, &mut index, "--min-radius")?,
                    "--min-radius",
                )?)
            }
            "--max-radius" | "--placement-max-radius" | "--shell-max-radius" => {
                options.placement_max_radius = Some(parse_f64(
                    &parse_value(args, &mut index, "--max-radius")?,
                    "--max-radius",
                )?)
            }
            "--host-guest-min-distance"
            | "--host-guest-min-dist"
            | "--host-guest-min"
            | "--host-min-distance"
            | "--guest-min-distance" => {
                options.host_guest_min_distance = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-min-distance")?,
                    "--host-guest-min-distance",
                )?)
            }
            "--host-guest-max-distance"
            | "--host-guest-max-dist"
            | "--host-guest-max"
            | "--host-max-distance"
            | "--guest-max-distance" => {
                options.host_guest_max_distance = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-max-distance")?,
                    "--host-guest-max-distance",
                )?)
            }
            "--host-guest-distance-window"
            | "--host-guest-distance-windows"
            | "--host-guest-window"
            | "--host-guest-windows"
            | "--host-window"
            | "--host-windows"
            | "--guest-window"
            | "--guest-windows" => {
                options
                    .host_guest_distance_windows
                    .extend(parse_genmer_distance_window_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-distance-window",
                    )?)?)
            }
            "--host-guest-centroid-min-distance"
            | "--host-guest-centroid-min-dist"
            | "--host-guest-centroid-min"
            | "--host-centroid-min-distance"
            | "--guest-centroid-min-distance" => {
                options.host_guest_centroid_min_distance = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-centroid-min-distance")?,
                    "--host-guest-centroid-min-distance",
                )?)
            }
            "--host-guest-centroid-max-distance"
            | "--host-guest-centroid-max-dist"
            | "--host-guest-centroid-max"
            | "--host-centroid-max-distance"
            | "--guest-centroid-max-distance" => {
                options.host_guest_centroid_max_distance = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-centroid-max-distance")?,
                    "--host-guest-centroid-max-distance",
                )?)
            }
            "--host-guest-centroid-distance-window"
            | "--host-guest-centroid-distance-windows"
            | "--host-guest-centroid-window"
            | "--host-guest-centroid-windows"
            | "--host-centroid-window"
            | "--host-centroid-windows"
            | "--guest-centroid-window"
            | "--guest-centroid-windows" => options.host_guest_centroid_distance_windows.extend(
                parse_genmer_distance_window_spec(&parse_value(
                    args,
                    &mut index,
                    "--host-guest-centroid-window",
                )?)?,
            ),
            "--host-guest-center"
            | "--host-guest-centers"
            | "--host-guest-region-center"
            | "--host-guest-region-centers"
            | "--guest-center"
            | "--guest-centers"
            | "--region-center"
            | "--region-centers" => {
                options
                    .host_guest_centers
                    .extend(parse_genmer_placement_centers_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-center",
                    )?)?)
            }
            "--host-guest-region"
            | "--host-guest-regions"
            | "--host-guest-centroid-region"
            | "--host-guest-centroid-regions"
            | "--guest-region"
            | "--guest-regions"
            | "--region-window"
            | "--region-windows" => {
                options
                    .host_guest_regions
                    .extend(parse_genmer_centroid_region_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-region",
                    )?)?)
            }
            "--host-guest-region-label"
            | "--host-guest-region-labels"
            | "--binding-site-label"
            | "--binding-site-labels"
            | "--site-label"
            | "--site-labels"
            | "--region-label"
            | "--region-labels" => {
                options
                    .host_guest_region_labels
                    .extend(parse_genmer_region_label_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-region-label",
                    )?)?)
            }
            "--host-guest-region-requirement"
            | "--host-guest-region-requirements"
            | "--host-guest-region-require"
            | "--host-guest-region-requires"
            | "--region-requirement"
            | "--region-requirements"
            | "--site-requirement"
            | "--site-requirements"
            | "--binding-site-requirement"
            | "--binding-site-requirements" => {
                options
                    .host_guest_region_requirements
                    .extend(parse_genmer_region_requirement_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-region-requirement",
                    )?)?)
            }
            "--host-guest-axis" | "--host-guest-region-axis" | "--guest-axis" | "--region-axis" => {
                options.host_guest_axis = Some(parse_genmer_placement_center_spec(&parse_value(
                    args,
                    &mut index,
                    "--host-guest-axis",
                )?)?)
            }
            "--host-guest-axis-min-projection"
            | "--host-guest-axis-projection-min"
            | "--guest-axis-min-projection"
            | "--axis-min-projection" => {
                options.host_guest_axis_min_projection = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-axis-min-projection")?,
                    "--host-guest-axis-min-projection",
                )?)
            }
            "--host-guest-axis-max-projection"
            | "--host-guest-axis-projection-max"
            | "--guest-axis-max-projection"
            | "--axis-max-projection" => {
                options.host_guest_axis_max_projection = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-axis-max-projection")?,
                    "--host-guest-axis-max-projection",
                )?)
            }
            "--host-guest-axis-min-radius"
            | "--host-guest-axis-radius-min"
            | "--guest-axis-min-radius"
            | "--axis-min-radius" => {
                options.host_guest_axis_min_radius = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-axis-min-radius")?,
                    "--host-guest-axis-min-radius",
                )?)
            }
            "--host-guest-axis-max-radius"
            | "--host-guest-axis-radius-max"
            | "--guest-axis-max-radius"
            | "--axis-max-radius" => {
                options.host_guest_axis_max_radius = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-axis-max-radius")?,
                    "--host-guest-axis-max-radius",
                )?)
            }
            "--host-guest-plane-normal"
            | "--host-guest-plane"
            | "--guest-plane-normal"
            | "--region-plane-normal"
            | "--plane-normal" => {
                options.host_guest_plane_normal = Some(parse_genmer_placement_center_spec(
                    &parse_value(args, &mut index, "--host-guest-plane-normal")?,
                )?)
            }
            "--host-guest-plane-side"
            | "--guest-plane-side"
            | "--region-plane-side"
            | "--plane-side" => {
                options.host_guest_plane_side = Some(GenmerPlaneSide::parse(&parse_value(
                    args,
                    &mut index,
                    "--host-guest-plane-side",
                )?)?)
            }
            "--host-guest-hosts"
            | "--host-guest-host"
            | "--host-guest-host-fragments"
            | "--host-guest-host-fragment" => {
                options
                    .host_guest_host_fragments
                    .extend(parse_genmer_fixed_fragment_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-hosts",
                    )?)?)
            }
            "--host-guest-guests"
            | "--host-guest-guest"
            | "--host-guest-guest-fragments"
            | "--host-guest-guest-fragment" => {
                options
                    .host_guest_guest_fragments
                    .extend(parse_genmer_fixed_fragment_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-guests",
                    )?)?)
            }
            "--pair-min-distance"
            | "--pair-min-dist"
            | "--fragment-pair-min-distance"
            | "--fragment-pair-min-dist" => {
                options
                    .pair_min_distances
                    .extend(parse_genmer_pair_distance_spec(&parse_value(
                        args,
                        &mut index,
                        "--pair-min-distance",
                    )?)?)
            }
            "--pair-max-distance"
            | "--pair-max-dist"
            | "--fragment-pair-max-distance"
            | "--fragment-pair-max-dist" => {
                options
                    .pair_max_distances
                    .extend(parse_genmer_pair_distance_spec(&parse_value(
                        args,
                        &mut index,
                        "--pair-max-distance",
                    )?)?)
            }
            "--pair-centroid-min-distance"
            | "--pair-centroid-min-dist"
            | "--pair-center-min-distance"
            | "--pair-center-min-dist"
            | "--fragment-pair-centroid-min-distance"
            | "--fragment-pair-centroid-min-dist" => {
                options
                    .pair_centroid_min_distances
                    .extend(parse_genmer_pair_distance_spec(&parse_value(
                        args,
                        &mut index,
                        "--pair-centroid-min-distance",
                    )?)?)
            }
            "--pair-centroid-max-distance"
            | "--pair-centroid-max-dist"
            | "--pair-center-max-distance"
            | "--pair-center-max-dist"
            | "--fragment-pair-centroid-max-distance"
            | "--fragment-pair-centroid-max-dist" => {
                options
                    .pair_centroid_max_distances
                    .extend(parse_genmer_pair_distance_spec(&parse_value(
                        args,
                        &mut index,
                        "--pair-centroid-max-distance",
                    )?)?)
            }
            "--pair-distance-window"
            | "--pair-distance-windows"
            | "--pair-window"
            | "--pair-windows"
            | "--fragment-pair-distance-window"
            | "--fragment-pair-distance-windows" => {
                options
                    .pair_distance_windows
                    .extend(parse_genmer_pair_distance_window_spec(&parse_value(
                        args,
                        &mut index,
                        "--pair-distance-window",
                    )?)?)
            }
            "--pair-centroid-window"
            | "--pair-centroid-windows"
            | "--pair-centroid-distance-window"
            | "--pair-centroid-distance-windows"
            | "--pair-center-window"
            | "--pair-center-windows"
            | "--pair-center-distance-window"
            | "--pair-center-distance-windows"
            | "--fragment-pair-centroid-window"
            | "--fragment-pair-centroid-windows"
            | "--fragment-pair-centroid-distance-window"
            | "--fragment-pair-centroid-distance-windows" => options
                .pair_centroid_distance_windows
                .extend(parse_genmer_pair_distance_window_spec(&parse_value(
                    args,
                    &mut index,
                    "--pair-centroid-window",
                )?)?),
            "--max-attempts" | "--attempts" => {
                options.max_attempts = Some(parse_usize(
                    &parse_value(args, &mut index, "--max-attempts")?,
                    "--max-attempts",
                )?)
            }
            "--allow-partial" | "--partial" | "--allow-partial-output" => {
                options.allow_partial = true
            }
            "--report" | "--report-output" => {
                options.report_path =
                    Some(PathBuf::from(parse_value(args, &mut index, "--report")?))
            }
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown generate genmer option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((options, quiet))
}

pub(crate) fn parse_generate_args(args: &[String]) -> Result<(GenerateCommand, bool)> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_generate_help();
        std::process::exit(0);
    }
    match args[0].as_str() {
        "gentor" | "torsion" | "torsions" => {
            let (options, quiet) = parse_generate_gentor_args(&args[1..])?;
            Ok((GenerateCommand::Gentor(Box::new(options)), quiet))
        }
        "genmer" | "cluster" | "assemble" => {
            let (options, quiet) = parse_generate_genmer_args(&args[1..])?;
            Ok((GenerateCommand::Genmer(Box::new(options)), quiet))
        }
        other => Err(SayukiError::new(format!(
            "unknown generate subcommand: {}",
            other
        ))),
    }
}

pub(crate) enum ThermoCommand {
    Compute(ThermoOptions),
    Import(ThermoImportOptions),
    Combine(ThermoCombineOptions),
    Ensemble(ThermoEnsembleOptions),
}

fn parse_thermo_import_args(args: &[String]) -> Result<(ThermoImportOptions, bool)> {
    let mut options = ThermoImportOptions::default();
    let mut quiet = false;
    let mut saw_table = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_import_help();
                std::process::exit(0);
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--table" | "--csv" | "--tsv" => {
                options.table_path = PathBuf::from(parse_value(args, &mut index, "--table")?);
                saw_table = true;
            }
            "--energy-key" | "--key" => {
                options.energy_key = parse_value(args, &mut index, "--energy-key")?
            }
            "--align-by" | "--align-key" | "--match-key" => {
                options.align_by = Some(parse_value(args, &mut index, "--align-by")?)
            }
            "--source-frame" => options.align_by = Some("source_frame".to_string()),
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo import option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    if !saw_table {
        return Err(SayukiError::new(
            "thermo import requires --table <CSV-or-TSV>",
        ));
    }
    Ok((options, quiet))
}

fn parse_thermo_combine_args(args: &[String]) -> Result<(ThermoCombineOptions, bool)> {
    let mut options = ThermoCombineOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_thermo_combine(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_combine_help();
                std::process::exit(0);
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "--corrections" | "--thermo" | "--correction-file" => {
                options.correction_path =
                    PathBuf::from(parse_value(args, &mut index, "--corrections")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--sp-energy-key" | "--energy-key" => {
                options.sp_energy_key = parse_value(args, &mut index, "--sp-energy-key")?
            }
            "--correction-key" | "--thermal-key" => {
                options.correction_key = parse_value(args, &mut index, "--correction-key")?
            }
            "--output-key" | "--free-energy-key" => {
                options.output_key = parse_value(args, &mut index, "--output-key")?
            }
            "--sp-method-label" | "--sp-label" | "--sp-method" => {
                options.sp_method_label = Some(parse_value(args, &mut index, "--sp-method-label")?)
            }
            "--correction-method-label" | "--correction-label" | "--freq-method-label" => {
                options.correction_method_label =
                    Some(parse_value(args, &mut index, "--correction-method-label")?)
            }
            "--align-by" | "--align-key" | "--match-key" => {
                options.align_by = Some(parse_value(args, &mut index, "--align-by")?)
            }
            "--source-frame" => options.align_by = Some("source_frame".to_string()),
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo combine option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((options, quiet))
}

fn parse_thermo_ensemble_args(args: &[String]) -> Result<(ThermoEnsembleOptions, bool)> {
    let mut options = ThermoEnsembleOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_thermo_ensemble(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_ensemble_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "--energy-key" | "--key" => {
                options.energy_key = parse_value(args, &mut index, "--energy-key")?
            }
            "-T" | "--temperature" => {
                options.temperature =
                    parse_f64(&parse_value(args, &mut index, "-T")?, "--temperature")?
            }
            "--report" | "--report-output" => {
                options.report_path =
                    Some(PathBuf::from(parse_value(args, &mut index, "--report")?))
            }
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo ensemble option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((options, quiet))
}

pub(crate) fn parse_thermo_args(args: &[String]) -> Result<(ThermoCommand, bool)> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_thermo_help();
        std::process::exit(0);
    }
    if args[0].eq_ignore_ascii_case("import") {
        let (options, quiet) = parse_thermo_import_args(&args[1..])?;
        return Ok((ThermoCommand::Import(options), quiet));
    }
    if args[0].eq_ignore_ascii_case("combine") {
        let (options, quiet) = parse_thermo_combine_args(&args[1..])?;
        return Ok((ThermoCommand::Combine(options), quiet));
    }
    if args[0].eq_ignore_ascii_case("ensemble") || args[0].eq_ignore_ascii_case("boltzmann") {
        let (options, quiet) = parse_thermo_ensemble_args(&args[1..])?;
        return Ok((ThermoCommand::Ensemble(options), quiet));
    }
    let positional_engine = parse_thermo_engine(&args[0])?;
    let mut options = ThermoOptions {
        engine: positional_engine,
        ..ThermoOptions::default()
    };
    if let Some(config) = load_config_arg(&args[1..])? {
        config.apply_thermo(&mut options)?;
        options.engine = positional_engine;
    }
    let mut quiet = false;
    let mut index = 1usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--workdir" => {
                options.work_root = PathBuf::from(parse_value(args, &mut index, "--workdir")?)
            }
            "--log-pattern" => {
                options.log_pattern = Some(parse_value(args, &mut index, "--log-pattern")?)
            }
            "--thermo-engine" | "--thermo-program" => {
                options.engine =
                    parse_thermo_engine(&parse_value(args, &mut index, "--thermo-engine")?)?
            }
            "--thermo-model" | "--model" | "--low-freq-model" => {
                options.model =
                    parse_thermo_model(&parse_value(args, &mut index, "--thermo-model")?)?
            }
            "--standard-state" | "--thermo-standard-state" => {
                let (standard_state, concentration) = parse_thermo_standard_state_setting(
                    &parse_value(args, &mut index, "--standard-state")?,
                )?;
                options.standard_state = standard_state;
                if let Some(concentration) = concentration {
                    options.concentration_molar = concentration;
                }
            }
            "--concentration" | "--concentration-molar" | "--standard-concentration" => {
                options.concentration_molar = parse_f64(
                    &parse_value(args, &mut index, "--concentration")?,
                    "--concentration",
                )?;
                options.standard_state = ThermoStandardState::Molar;
            }
            "-T" | "--temperature" => {
                options.temperature =
                    parse_f64(&parse_value(args, &mut index, "-T")?, "--temperature")?
            }
            "--pressure" => {
                options.pressure_atm =
                    parse_f64(&parse_value(args, &mut index, "--pressure")?, "--pressure")?
            }
            "--freq-scale" | "--frequency-scale" => {
                let scale = parse_f64(
                    &parse_value(args, &mut index, "--freq-scale")?,
                    "--freq-scale",
                )?;
                options.set_frequency_scale(scale);
            }
            "--zpe-scale" | "--sclZPE" | "--scl-zpe" => {
                options.zpe_scale = parse_f64(
                    &parse_value(args, &mut index, "--zpe-scale")?,
                    "--zpe-scale",
                )?
            }
            "--heat-scale" | "--sclheat" | "--scl-heat" => {
                options.heat_scale = parse_f64(
                    &parse_value(args, &mut index, "--heat-scale")?,
                    "--heat-scale",
                )?
            }
            "--entropy-scale" | "--sclS" | "--scl-s" => {
                options.entropy_scale = parse_f64(
                    &parse_value(args, &mut index, "--entropy-scale")?,
                    "--entropy-scale",
                )?
            }
            "--cv-scale" | "--sclCV" | "--scl-cv" => {
                options.cv_scale =
                    parse_f64(&parse_value(args, &mut index, "--cv-scale")?, "--cv-scale")?
            }
            "--freq-floor" | "--frequency-floor" | "--low-freq" => {
                options.frequency_floor_cm = parse_f64(
                    &parse_value(args, &mut index, "--freq-floor")?,
                    "--freq-floor",
                )?
            }
            "--qrrho-cutoff" | "--qrrho-threshold" | "--interp-cutoff" => {
                options.qrrho_cutoff_cm = parse_f64(
                    &parse_value(args, &mut index, "--qrrho-cutoff")?,
                    "--qrrho-cutoff",
                )?
            }
            "--qrrho-alpha" | "--qrrho-exponent" => {
                options.qrrho_alpha = parse_f64(
                    &parse_value(args, &mut index, "--qrrho-alpha")?,
                    "--qrrho-alpha",
                )?
            }
            "--symmetry" | "--symmetry-number" => {
                options.symmetry_number =
                    parse_usize(&parse_value(args, &mut index, "--symmetry")?, "--symmetry")?
            }
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((ThermoCommand::Compute(options), quiet))
}

pub(crate) fn parse_doctor_args(args: &[String]) -> Result<DoctorOptions> {
    let mut options = DoctorOptions {
        config_path: config_path_arg(args)?,
        ..DoctorOptions::default()
    };
    let mut no_plan = false;
    let mut passthrough = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_doctor_help();
                std::process::exit(0);
            }
            "--crest" => options.check_crest = true,
            "--ase" => options.check_ase = true,
            "--maple" => options.check_maple = true,
            "--strict" => options.strict = true,
            "--no-plan" => no_plan = true,
            "--project" => {
                let next_is_value = args
                    .get(index + 1)
                    .map(|value| !value.starts_with('-'))
                    .unwrap_or(false);
                if next_is_value {
                    index += 1;
                    options.project_path = Some(PathBuf::from(args[index].clone()));
                } else {
                    options.project_path = Some(PathBuf::from("sayuki.project.toml"));
                }
            }
            "--config" => {
                passthrough.push(args[index].clone());
                passthrough.push(parse_value(args, &mut index, "--config")?);
            }
            _ => passthrough.push(args[index].clone()),
        }
        index += 1;
    }
    let project_only = options.project_path.is_some() && options.config_path.is_none();
    if !(no_plan || project_only)
        && options
            .config_path
            .as_ref()
            .map(|path| path.exists())
            .unwrap_or(true)
    {
        let workflow = parse_workflow_args(&passthrough)?;
        match workflow.source {
            WorkflowSource::Run => {
                let mut run_options = workflow.run_options;
                run_options.dry_run = true;
                options.run_options = Some(run_options);
            }
            WorkflowSource::Sample => {
                let mut sample_options = workflow.sample_options;
                sample_options.dry_run = true;
                options.sample_options = Some(sample_options);
            }
            WorkflowSource::Isostat => {}
            WorkflowSource::Thermo => {}
        }
    }
    Ok(options)
}

fn run() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_help();
        return Ok(());
    }
    if matches!(args[0].as_str(), "-V" | "--version" | "version") {
        print_version();
        return Ok(());
    }
    match args[0].as_str() {
        "project" => cmd_project(&args[1..]),
        "stage" => cmd_stage(&args[1..]),
        "init" => cmd_init(&args[1..]),
        "recipe" => cmd_recipe(&args[1..]),
        "script" => cmd_script(&args[1..]),
        "generate" | "gen" => cmd_generate(&args[1..]),
        "isostat" => cmd_isostat(&args[1..]),
        "thermo" | "shermo" => cmd_thermo(&args[1..]),
        "run" => cmd_run(&args[1..]),
        "sample" => cmd_sample(&args[1..]),
        "workflow" => cmd_workflow(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "doctor" => cmd_doctor(&args[1..]),
        "run-worker" => cmd_run_worker(&args[1..]),
        other => Err(SayukiError::new(format!("unknown command: {}", other))),
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("sayukiclus: {}", err);
        std::process::exit(1);
    }
}
