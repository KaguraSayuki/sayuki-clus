use crate::cli::help::{print_generate_help, print_genmer_help, print_gentor_help};
use crate::cli::input_resolver::{resolve_initial_input, InitialInputSection};
use crate::cli::output::format_one_based_atoms;
use crate::cli::parse::{
    config_path_arg, load_config_arg, parse_f64, parse_rotor_mode, parse_u64, parse_usize,
    parse_value,
};
use sayuki_core::{Result, SayukiError};
use sayuki_engine::generate::{
    genmer_report_text, gentor_report_text, parse_bond_spec, parse_genmer_acceptance_quota_spec,
    parse_genmer_centroid_region_spec, parse_genmer_distance_window_spec,
    parse_genmer_fixed_fragment_spec, parse_genmer_fragment_label_spec,
    parse_genmer_pair_distance_spec, parse_genmer_pair_distance_window_spec,
    parse_genmer_placement_center_spec, parse_genmer_placement_centers_spec,
    parse_genmer_region_label_spec, parse_genmer_region_requirement_spec, parse_gentor_atom_spec,
    parse_gentor_bond_pattern_spec, parse_torsion_spec, run_genmer, run_gentor, GenmerDedupMode,
    GenmerFragment, GenmerOptions, GenmerPlacementPreset, GenmerPlaneSide, GentorOptions,
    RotorMode,
};
use std::path::PathBuf;

// The generate flag parser stays beside the command wrapper while the actual
// geometry algorithms remain in the library. This keeps the long Molclus-style
// compatibility alias list out of the binary entrypoint and makes it easier to
// split gentor/genmer parsing further later without changing public CLI output.
pub(crate) enum GenerateCommand {
    Gentor(Box<GentorOptions>),
    Genmer(Box<GenmerOptions>),
}

fn parse_generate_gentor_args(args: &[String]) -> Result<(GentorOptions, bool)> {
    let mut options = GentorOptions::default();
    let config_path = config_path_arg(args)?;
    if let Some(config) = load_config_arg(args)? {
        config.apply_gentor(&mut options)?;
    }
    let mut quiet = false;
    let mut input_overridden = false;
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
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?);
                input_overridden = true;
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--torsion" | "--torsions" => {
                let mut parsed = parse_torsion_spec(&parse_value(args, &mut index, "--torsion")?)?;
                options.torsions.append(&mut parsed);
            }
            "--torsion-file" | "--torsion-files" | "--torsions-file" | "--rdkit-torsions" => {
                options.torsion_file_paths.push(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--torsion-file",
                )?));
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
            "--rdkit-like-rotors" | "--rdkit-rotors" | "--smarts-like-rotors" => {
                options.rotor_mode = RotorMode::RdkitLike
            }
            "--rdkit-strict-rotors" | "--strict-rdkit-rotors" => {
                options.rotor_mode = RotorMode::RdkitStrict
            }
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
            "--allow-partial" | "--partial" | "--allow-partial-output" => {
                options.allow_partial = true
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
            "--angle-table" | "--angle-table-output" | "--angles-output" | "--angle-output" => {
                options.angle_table_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--angle-table",
                )?))
            }
            "--rotor-audit"
            | "--rotor-audit-output"
            | "--auto-rotor-audit"
            | "--auto-rotor-audit-output" => {
                options.rotor_audit_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--rotor-audit",
                )?))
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
    resolve_initial_input(
        config_path.as_deref(),
        InitialInputSection::Gentor,
        &mut options.input_path,
        input_overridden,
    )?;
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
            "--placement-preset" | "--preset" | "--assembly-preset" => {
                options.placement_preset = Some(GenmerPlacementPreset::parse(&parse_value(
                    args,
                    &mut index,
                    "--placement-preset",
                )?)?)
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
            "--dedup-quantize"
            | "--dedup-quantum"
            | "--fingerprint-quantize"
            | "--fingerprint-quantum" => {
                options.dedup_quantize = Some(parse_f64(
                    &parse_value(args, &mut index, "--dedup-quantize")?,
                    "--dedup-quantize",
                )?)
            }
            "--dedup-audit"
            | "--dedup-audit-output"
            | "--duplicate-audit"
            | "--duplicate-audit-output" => {
                options.dedup_audit_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--dedup-audit",
                )?))
            }
            "--assembly-table"
            | "--assembly-table-output"
            | "--accepted-table"
            | "--accepted-table-output" => {
                options.assembly_table_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--assembly-table",
                )?))
            }
            "--rejection-audit"
            | "--rejection-audit-output"
            | "--reject-audit"
            | "--reject-audit-output" => {
                options.rejection_audit_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--rejection-audit",
                )?))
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

// Generation algorithms live in the library so they can be tested without CLI
// output coupling. This wrapper preserves the current human-readable summaries,
// including 1-based atom/bond labels, because those messages double as smoke
// diagnostics for Molclus-style gentor/genmer parity work.
pub(crate) fn cmd_generate(args: &[String]) -> Result<()> {
    let (command, quiet) = parse_generate_args(args).map_err(SayukiError::into_usage)?;
    match command {
        GenerateCommand::Gentor(options) => {
            let result = run_gentor(&options)?;
            if !quiet {
                let torsions = result
                    .torsions
                    .iter()
                    .map(|torsion| torsion.one_based_label())
                    .collect::<Vec<_>>()
                    .join(", ");
                println!(
                    "Gentor generated {} frame(s) from {}",
                    result.frame_count,
                    result.input_path.display()
                );
                println!("Torsions: {}", torsions);
                if !result.torsion_file_paths.is_empty() {
                    println!(
                        "Torsion files: {}",
                        result
                            .torsion_file_paths
                            .iter()
                            .map(|path| path.display().to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                if result.auto_torsions {
                    println!("Auto torsions: enabled");
                }
                if !result.auto_include_bonds.is_empty() {
                    println!(
                        "Auto include bonds: {}",
                        result
                            .auto_include_bonds
                            .iter()
                            .map(|bond| bond.one_based_label())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                if !result.auto_exclude_bonds.is_empty() {
                    println!(
                        "Auto exclude bonds: {}",
                        result
                            .auto_exclude_bonds
                            .iter()
                            .map(|bond| bond.one_based_label())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                if !result.auto_include_patterns.is_empty() {
                    println!(
                        "Auto include patterns: {}",
                        result
                            .auto_include_patterns
                            .iter()
                            .map(|pattern| pattern.label())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                if !result.auto_exclude_patterns.is_empty() {
                    println!(
                        "Auto exclude patterns: {}",
                        result
                            .auto_exclude_patterns
                            .iter()
                            .map(|pattern| pattern.label())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                if !result.auto_include_atoms.is_empty() {
                    println!(
                        "Auto include atoms: {}",
                        format_one_based_atoms(&result.auto_include_atoms)
                    );
                }
                if !result.auto_exclude_atoms.is_empty() {
                    println!(
                        "Auto exclude atoms: {}",
                        format_one_based_atoms(&result.auto_exclude_atoms)
                    );
                }
                println!("Rotor mode: {}", result.rotor_mode.as_str());
                println!(
                    "Seed: {}, angle_step={} deg, collision_min_distance={} Angstrom",
                    result.seed, result.angle_step_deg, result.collision_min_distance
                );
                if let Some(threshold) = result.dedup_threshold {
                    println!("Dedup threshold: {} Angstrom", threshold);
                }
                println!(
                    "Attempts: {}, rejected_collision={}, rejected_duplicate={}, rejected_geometry_duplicate={}",
                    result.attempts,
                    result.rejected_collisions,
                    result.rejected_duplicates,
                    result.rejected_geometry_duplicates
                );
                if result.dry_run {
                    println!(
                        "Dry run only; gentor output would write {}",
                        result.output_path.display()
                    );
                    if let Some(path) = &result.angle_table_path {
                        println!("Dry run only; angle table would write {}", path.display());
                    }
                    if let Some(path) = &result.rotor_audit_path {
                        println!("Dry run only; rotor audit would write {}", path.display());
                    }
                    if result.report_path.is_some() {
                        print!("{}", gentor_report_text(&result));
                    }
                } else {
                    println!("Wrote {}", result.output_path.display());
                    if let Some(path) = result.report_path {
                        println!("Wrote report {}", path.display());
                    }
                    if let Some(path) = result.angle_table_path {
                        println!("Wrote angle table {}", path.display());
                    }
                    if let Some(path) = result.rotor_audit_path {
                        println!("Wrote rotor audit {}", path.display());
                    }
                }
            }
        }
        GenerateCommand::Genmer(options) => {
            let result = run_genmer(&options)?;
            if !quiet {
                println!("Genmer generated {} assembly frame(s)", result.frame_count);
                println!(
                    "Fragments: {} type(s), {} total copies",
                    result.fragments.len(),
                    result
                        .fragments
                        .iter()
                        .map(|fragment| fragment.copies)
                        .sum::<usize>()
                );
                println!(
                    "Seed: {}, box_size={} Angstrom, min_distance={} Angstrom",
                    result.seed, result.box_size, result.min_distance
                );
                if let Some(preset) = result.placement_preset {
                    println!("Placement preset: {}", preset.as_str());
                }
                if result.fixed_fragments.len() > 1 {
                    println!(
                        "Fixed fragments: {}",
                        result
                            .fixed_fragments
                            .iter()
                            .map(usize::to_string)
                            .collect::<Vec<_>>()
                            .join(",")
                    );
                } else if let Some(fixed_fragment) = result.fixed_fragment {
                    println!("Fixed fragment: {}", fixed_fragment);
                }
                if let Some(center) = result.placement_center {
                    println!(
                        "Placement center: {:.6},{:.6},{:.6}",
                        center[0], center[1], center[2]
                    );
                }
                if result.dedup_threshold.is_some()
                    || result.dedup_mode != GenmerDedupMode::Distance
                    || result.dedup_quantize.is_some()
                {
                    println!("Dedup mode: {}", result.dedup_mode.as_str());
                }
                if let Some(quantize) = result.dedup_quantize {
                    println!("Dedup quantize: {}", quantize);
                }
                if !result.fragment_labels.is_empty() {
                    println!("Fragment labels: {}", result.fragment_labels.len());
                }
                if !result.host_guest_region_labels.is_empty() {
                    println!(
                        "Host-guest region labels: {}",
                        result.host_guest_region_labels.len()
                    );
                }
                if !result.host_guest_region_requirements.is_empty() {
                    println!(
                        "Host-guest region requirements: {}",
                        result.host_guest_region_requirements.len()
                    );
                }
                if !result.acceptance_quotas.is_empty() {
                    println!("Acceptance quotas: {}", result.acceptance_quotas.len());
                }
                if result.placement_min_radius.is_some() || result.placement_max_radius.is_some() {
                    println!(
                        "Placement radius: min={}, max={}",
                        result
                            .placement_min_radius
                            .map(|radius| radius.to_string())
                            .unwrap_or_else(|| "0".to_string()),
                        result
                            .placement_max_radius
                            .map(|radius| radius.to_string())
                            .unwrap_or_else(|| (result.box_size / 2.0).to_string())
                    );
                }
                if result.host_guest_min_distance.is_some()
                    || result.host_guest_max_distance.is_some()
                    || !result.host_guest_distance_windows.is_empty()
                {
                    println!(
                        "Host-guest distance: min={}, max={}, windows={}",
                        result
                            .host_guest_min_distance
                            .map(|distance| distance.to_string())
                            .unwrap_or_else(|| "off".to_string()),
                        result
                            .host_guest_max_distance
                            .map(|distance| distance.to_string())
                            .unwrap_or_else(|| "off".to_string()),
                        result.host_guest_distance_windows.len()
                    );
                }
                if result.host_guest_centroid_min_distance.is_some()
                    || result.host_guest_centroid_max_distance.is_some()
                    || !result.host_guest_centroid_distance_windows.is_empty()
                    || !result.host_guest_centers.is_empty()
                    || !result.host_guest_regions.is_empty()
                {
                    println!(
                        "Host-guest centroid distance: min={}, max={}, windows={}, centers={}, regions={}",
                        result
                            .host_guest_centroid_min_distance
                            .map(|distance| distance.to_string())
                            .unwrap_or_else(|| "off".to_string()),
                        result
                            .host_guest_centroid_max_distance
                            .map(|distance| distance.to_string())
                            .unwrap_or_else(|| "off".to_string()),
                        result.host_guest_centroid_distance_windows.len(),
                        result.host_guest_centers.len(),
                        result.host_guest_regions.len()
                    );
                }
                if result.host_guest_axis.is_some() || result.host_guest_plane_normal.is_some() {
                    println!(
                        "Host-guest region: centers={}, regions={}, axis={}, plane={}",
                        result.host_guest_centers.len(),
                        result.host_guest_regions.len(),
                        if result.host_guest_axis.is_some() {
                            "on"
                        } else {
                            "off"
                        },
                        result
                            .host_guest_plane_side
                            .map(|side| side.as_str().to_string())
                            .unwrap_or_else(|| {
                                if result.host_guest_plane_normal.is_some() {
                                    "positive".to_string()
                                } else {
                                    "off".to_string()
                                }
                            })
                    );
                }
                if !result.host_guest_host_fragments.is_empty()
                    || !result.host_guest_guest_fragments.is_empty()
                {
                    let hosts = if result.host_guest_host_fragments.is_empty() {
                        "all".to_string()
                    } else {
                        result
                            .host_guest_host_fragments
                            .iter()
                            .map(usize::to_string)
                            .collect::<Vec<_>>()
                            .join(",")
                    };
                    let guests = if result.host_guest_guest_fragments.is_empty() {
                        "all".to_string()
                    } else {
                        result
                            .host_guest_guest_fragments
                            .iter()
                            .map(usize::to_string)
                            .collect::<Vec<_>>()
                            .join(",")
                    };
                    println!("Host-guest selector: hosts={}, guests={}", hosts, guests);
                }
                if !result.pair_min_distances.is_empty() || !result.pair_max_distances.is_empty() {
                    println!(
                        "Pair distance rules: min={}, max={}",
                        result.pair_min_distances.len(),
                        result.pair_max_distances.len()
                    );
                }
                if !result.pair_centroid_min_distances.is_empty()
                    || !result.pair_centroid_max_distances.is_empty()
                {
                    println!(
                        "Pair centroid distance rules: min={}, max={}",
                        result.pair_centroid_min_distances.len(),
                        result.pair_centroid_max_distances.len()
                    );
                }
                if !result.pair_distance_windows.is_empty() {
                    println!(
                        "Pair distance windows: {}",
                        result.pair_distance_windows.len()
                    );
                }
                if !result.pair_centroid_distance_windows.is_empty() {
                    println!(
                        "Pair centroid distance windows: {}",
                        result.pair_centroid_distance_windows.len()
                    );
                }
                println!(
                    "Attempts: {}, rejected_collision={}, rejected_distance_constraint={}, rejected_pair_distance_constraint={}, rejected_pair_centroid_distance_constraint={}, rejected_geometry_duplicate={}",
                    result.attempts,
                    result.rejected_collisions,
                    result.rejected_distance_constraints,
                    result.rejected_pair_distance_constraints,
                    result.rejected_pair_centroid_distance_constraints,
                    result.rejected_geometry_duplicates
                );
                if result.partial {
                    println!(
                        "Partial output: accepted {} of {} requested frame(s)",
                        result.frame_count, result.requested_count
                    );
                }
                if result.dry_run {
                    println!(
                        "Dry run only; genmer output would write {}",
                        result.output_path.display()
                    );
                    if let Some(path) = &result.dedup_audit_path {
                        println!(
                            "Dry run only; duplicate audit would write {}",
                            path.display()
                        );
                    }
                    if let Some(path) = &result.assembly_table_path {
                        println!(
                            "Dry run only; assembly table would write {}",
                            path.display()
                        );
                    }
                    if let Some(path) = &result.rejection_audit_path {
                        println!(
                            "Dry run only; rejection audit would write {}",
                            path.display()
                        );
                    }
                    if result.report_path.is_some() {
                        print!("{}", genmer_report_text(&result));
                    }
                } else {
                    println!("Wrote {}", result.output_path.display());
                    if let Some(path) = result.report_path {
                        println!("Wrote report {}", path.display());
                    }
                    if let Some(path) = result.dedup_audit_path {
                        println!("Wrote duplicate audit {}", path.display());
                    }
                    if let Some(path) = result.assembly_table_path {
                        println!("Wrote assembly table {}", path.display());
                    }
                    if let Some(path) = result.rejection_audit_path {
                        println!("Wrote rejection audit {}", path.display());
                    }
                }
            }
        }
    }
    Ok(())
}
