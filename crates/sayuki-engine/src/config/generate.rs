use super::SayukiConfig;
use sayuki_core::generate::{
    parse_bond_spec, parse_genmer_acceptance_quota_spec, parse_genmer_centroid_region_spec,
    parse_genmer_distance_window_spec, parse_genmer_fixed_fragment_spec,
    parse_genmer_fragment_label_spec, parse_genmer_pair_distance_spec,
    parse_genmer_pair_distance_window_spec, parse_genmer_placement_center_spec,
    parse_genmer_placement_centers_spec, parse_genmer_region_label_spec,
    parse_genmer_region_requirement_spec, parse_gentor_atom_spec, parse_gentor_bond_pattern_spec,
    parse_torsion_spec, GenmerDedupMode, GenmerFragment, GenmerOptions, GenmerPlacementPreset,
    GenmerPlaneSide, GentorOptions, RotorMode,
};
use sayuki_core::{Result, SayukiError};
use std::path::PathBuf;

// Generator config is mostly alias plumbing into the dedicated generator
// parsers. Keep the parser calls here, not in the CLI layer, so config-first
// task files and long CLI forms continue to share the same spec syntax.
impl SayukiConfig {
    pub fn apply_gentor(&self, options: &mut GentorOptions) -> Result<()> {
        if let Some(value) = self.path("generate", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.path("generate", &["report", "report_output", "report_path"])? {
            options.report_path = Some(value);
        }
        if let Some(value) = self.usize("generate", &["count", "frames", "n"])? {
            options.count = value;
        }
        if let Some(value) = self.usize("generate", &["seed"])? {
            options.seed = value as u64;
        }
        if let Some(value) = self.bool("generate", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }

        if let Some(value) = self.path("gentor", &["input", "input_path"])? {
            options.input_path = value;
        }
        if let Some(value) = self.path("gentor", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.path("gentor", &["report", "report_output", "report_path"])? {
            options.report_path = Some(value);
        }
        if let Some(value) = self.path(
            "gentor",
            &[
                "angle_table",
                "angle_table_output",
                "angle_table_path",
                "angles_output",
                "angles_path",
            ],
        )? {
            options.angle_table_path = Some(value);
        }
        // `rotor_audit` is the preferred user-facing key; the longer aliases
        // are kept because generator output knobs have historically used both
        // noun-first (`angle_table_output`) and path-suffixed forms. Treating
        // them as one sink keeps TOML compatibility without creating parallel
        // behavior for the underlying rotor perception code.
        if let Some(value) = self.path(
            "gentor",
            &[
                "rotor_audit",
                "rotor_audit_output",
                "rotor_audit_path",
                "auto_rotor_audit",
                "auto_rotor_audit_output",
                "auto_rotor_audit_path",
            ],
        )? {
            options.rotor_audit_path = Some(value);
        }
        if let Some(values) = self.string_list("gentor", &["torsion", "torsions"])? {
            let mut torsions = Vec::new();
            for value in values {
                torsions.append(&mut parse_torsion_spec(&value)?);
            }
            options.torsions = torsions;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &[
                "torsion_files",
                "torsion_file",
                "torsions_files",
                "torsions_file",
                "rdkit_torsions",
                "rdkit_torsion_file",
            ],
        )? {
            options.torsion_file_paths = values.into_iter().map(PathBuf::from).collect();
        }
        if let Some(value) = self.bool(
            "gentor",
            &["auto_torsions", "auto_torsion", "auto", "detect_torsions"],
        )? {
            options.auto_torsions = value;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &[
                "auto_include_bonds",
                "include_bonds",
                "only_bonds",
                "auto_only_bonds",
            ],
        )? {
            let mut bonds = Vec::new();
            for value in values {
                bonds.append(&mut parse_bond_spec(&value)?);
            }
            options.auto_include_bonds = bonds;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &[
                "auto_exclude_bonds",
                "exclude_bonds",
                "skip_bonds",
                "auto_skip_bonds",
            ],
        )? {
            let mut bonds = Vec::new();
            for value in values {
                bonds.append(&mut parse_bond_spec(&value)?);
            }
            options.auto_exclude_bonds = bonds;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &[
                "auto_include_patterns",
                "auto_include_pattern",
                "include_patterns",
                "include_pattern",
                "only_patterns",
                "only_pattern",
            ],
        )? {
            let mut patterns = Vec::new();
            for value in values {
                patterns.append(&mut parse_gentor_bond_pattern_spec(&value)?);
            }
            options.auto_include_patterns = patterns;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &[
                "auto_exclude_patterns",
                "auto_exclude_pattern",
                "exclude_patterns",
                "exclude_pattern",
                "skip_patterns",
                "skip_pattern",
            ],
        )? {
            let mut patterns = Vec::new();
            for value in values {
                patterns.append(&mut parse_gentor_bond_pattern_spec(&value)?);
            }
            options.auto_exclude_patterns = patterns;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &["auto_include_atoms", "include_atoms", "only_atoms"],
        )? {
            options.auto_include_atoms = parse_gentor_atom_spec(&values.join(","))?;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &[
                "auto_exclude_atoms",
                "exclude_atoms",
                "skip_atoms",
                "freeze_atoms",
                "frozen_atoms",
            ],
        )? {
            options.auto_exclude_atoms = parse_gentor_atom_spec(&values.join(","))?;
        }
        if let Some(value) = self.string(
            "gentor",
            &["rotor_mode", "auto_torsion_mode", "rotor_perception"],
        )? {
            options.rotor_mode = parse_config_rotor_mode(&value)?;
        }
        if let Some(value) = self.usize("gentor", &["count", "frames", "n"])? {
            options.count = value;
        }
        if let Some(value) = self.usize("gentor", &["seed"])? {
            options.seed = value as u64;
        }
        if let Some(value) = self.f64("gentor", &["angle_step", "step", "grid"])? {
            options.angle_step_deg = value;
        }
        if let Some(value) = self.f64(
            "gentor",
            &["collision_min_distance", "collision", "min_distance"],
        )? {
            options.collision_min_distance = value;
        }
        if let Some(value) = self.f64(
            "gentor",
            &[
                "dedup_thresh",
                "dedup_threshold",
                "fingerprint_thresh",
                "fingerprint_threshold",
            ],
        )? {
            options.dedup_threshold = Some(value);
        }
        if let Some(value) = self.bool(
            "gentor",
            &["allow_partial", "partial", "allow_partial_output"],
        )? {
            options.allow_partial = value;
        }
        if let Some(value) = self.usize("gentor", &["max_attempts", "attempts"])? {
            options.max_attempts = Some(value);
        }
        if let Some(value) = self.bool("gentor", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }
        Ok(())
    }

    pub fn apply_genmer(&self, options: &mut GenmerOptions) -> Result<()> {
        if let Some(value) = self.path("generate", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.path("generate", &["report", "report_output", "report_path"])? {
            options.report_path = Some(value);
        }
        if let Some(value) = self.usize("generate", &["count", "frames", "n"])? {
            options.count = value;
        }
        if let Some(value) = self.usize("generate", &["seed"])? {
            options.seed = value as u64;
        }
        if let Some(value) = self.bool("generate", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }

        if let Some(value) = self.path("genmer", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.path("genmer", &["report", "report_output", "report_path"])? {
            options.report_path = Some(value);
        }
        if let Some(value) = self.path(
            "genmer",
            &[
                "dedup_audit",
                "dedup_audit_output",
                "dedup_audit_path",
                "duplicate_audit",
                "duplicate_audit_output",
                "duplicate_audit_path",
            ],
        )? {
            options.dedup_audit_path = Some(value);
        }
        if let Some(value) = self.path(
            "genmer",
            &[
                "assembly_table",
                "assembly_table_output",
                "assembly_table_path",
                "accepted_table",
                "accepted_table_output",
                "accepted_table_path",
            ],
        )? {
            options.assembly_table_path = Some(value);
        }
        if let Some(value) = self.path(
            "genmer",
            &[
                "rejection_audit",
                "rejection_audit_output",
                "rejection_audit_path",
                "reject_audit",
                "reject_audit_output",
                "reject_audit_path",
            ],
        )? {
            options.rejection_audit_path = Some(value);
        }
        if let Some(fragment_paths) =
            self.string_list("genmer", &["fragments", "fragment", "frag"])?
        {
            let copies = self
                .string_list("genmer", &["copies", "copy", "fragment_copies"])?
                .unwrap_or_default();
            if !copies.is_empty() && copies.len() != fragment_paths.len() {
                return Err(SayukiError::new(format!(
                    "[genmer].copies has {} value(s), but [genmer].fragments has {}",
                    copies.len(),
                    fragment_paths.len()
                )));
            }
            options.fragments = fragment_paths
                .iter()
                .enumerate()
                .map(|(idx, path)| {
                    let copy_count = copies
                        .get(idx)
                        .map(|raw| {
                            raw.parse::<usize>().map_err(|_| {
                                SayukiError::new(format!(
                                    "[genmer].copies expects positive integers, got {}",
                                    raw
                                ))
                            })
                        })
                        .transpose()?
                        .unwrap_or(1);
                    Ok(GenmerFragment {
                        path: PathBuf::from(path),
                        copies: copy_count,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
        }
        if let Some(value) = self.string(
            "genmer",
            &[
                "placement_preset",
                "preset",
                "assembly_preset",
                "placement_mode",
            ],
        )? {
            options.placement_preset = Some(GenmerPlacementPreset::parse(&value)?);
        }
        if let Some(value) = self.usize("genmer", &["count", "frames", "n"])? {
            options.count = value;
        }
        if let Some(value) = self.usize("genmer", &["seed"])? {
            options.seed = value as u64;
        }
        if let Some(value) = self.f64("genmer", &["box_size", "box"])? {
            options.box_size = value;
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "min_distance",
                "min_dist",
                "collision_min_distance",
                "collision",
            ],
        )? {
            options.min_distance = value;
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "dedup_thresh",
                "dedup_threshold",
                "duplicate_thresh",
                "duplicate_threshold",
            ],
        )? {
            options.dedup_threshold = Some(value);
        }
        if let Some(value) = self.string("genmer", &["dedup_mode", "dedup", "dedup_perception"])? {
            options.dedup_mode = GenmerDedupMode::parse(&value)?;
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "dedup_quantize",
                "dedup_quantum",
                "fingerprint_quantize",
                "fingerprint_quantum",
            ],
        )? {
            options.dedup_quantize = Some(value);
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "fragment_labels",
                "fragment_label",
                "fragment_symmetry_labels",
                "fragment_symmetry_label",
                "symmetry_labels",
                "symmetry_label",
            ],
        )? {
            options.fragment_labels = values
                .iter()
                .map(|value| parse_genmer_fragment_label_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "acceptance_quotas",
                "acceptance_quota",
                "accepted_quotas",
                "accepted_quota",
                "quotas",
                "quota",
            ],
        )? {
            options.acceptance_quotas = values
                .iter()
                .map(|value| parse_genmer_acceptance_quota_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(value) = self.usize(
            "genmer",
            &[
                "fixed_fragment",
                "fixed_fragment_index",
                "host_fragment",
                "host",
            ],
        )? {
            options.fixed_fragment = Some(value);
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "fixed_fragments",
                "fixed_fragment_list",
                "host_fragments",
                "hosts",
                "fixed_hosts",
            ],
        )? {
            options.fixed_fragments = parse_genmer_fixed_fragment_spec(&values.join(","))?;
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "placement_center",
                "center",
                "origin",
                "placement_origin",
                "shell_center",
            ],
        )? {
            options.placement_center = Some(parse_genmer_placement_center_spec(&values.join(","))?);
        }
        if let Some(value) = self.f64(
            "genmer",
            &["min_radius", "placement_min_radius", "shell_min_radius"],
        )? {
            options.placement_min_radius = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &["max_radius", "placement_max_radius", "shell_max_radius"],
        )? {
            options.placement_max_radius = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_min_distance",
                "host_guest_min_dist",
                "host_guest_min",
                "host_min_distance",
                "guest_min_distance",
            ],
        )? {
            options.host_guest_min_distance = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_max_distance",
                "host_guest_max_dist",
                "host_guest_max",
                "host_max_distance",
                "guest_max_distance",
            ],
        )? {
            options.host_guest_max_distance = Some(value);
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_distance_windows",
                "host_guest_distance_window",
                "host_guest_windows",
                "host_guest_window",
                "host_windows",
                "host_window",
                "guest_windows",
                "guest_window",
            ],
        )? {
            options.host_guest_distance_windows = values
                .iter()
                .map(|value| parse_genmer_distance_window_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_centroid_min_distance",
                "host_guest_centroid_min_dist",
                "host_guest_centroid_min",
                "host_centroid_min_distance",
                "guest_centroid_min_distance",
            ],
        )? {
            options.host_guest_centroid_min_distance = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_centroid_max_distance",
                "host_guest_centroid_max_dist",
                "host_guest_centroid_max",
                "host_centroid_max_distance",
                "guest_centroid_max_distance",
            ],
        )? {
            options.host_guest_centroid_max_distance = Some(value);
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_centroid_distance_windows",
                "host_guest_centroid_distance_window",
                "host_guest_centroid_windows",
                "host_guest_centroid_window",
                "host_centroid_windows",
                "host_centroid_window",
                "guest_centroid_windows",
                "guest_centroid_window",
            ],
        )? {
            options.host_guest_centroid_distance_windows = values
                .iter()
                .map(|value| parse_genmer_distance_window_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_centers",
                "host_guest_center",
                "host_guest_region_centers",
                "host_guest_region_center",
                "guest_centers",
                "guest_center",
                "region_centers",
                "region_center",
            ],
        )? {
            options.host_guest_centers = parse_genmer_placement_centers_spec(&values.join(","))?;
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_regions",
                "host_guest_region",
                "host_guest_centroid_regions",
                "host_guest_centroid_region",
                "guest_regions",
                "guest_region",
                "region_windows",
                "region_window",
            ],
        )? {
            options.host_guest_regions = values
                .iter()
                .map(|value| parse_genmer_centroid_region_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_region_labels",
                "host_guest_region_label",
                "binding_site_labels",
                "binding_site_label",
                "site_labels",
                "site_label",
                "region_labels",
                "region_label",
            ],
        )? {
            options.host_guest_region_labels = values
                .iter()
                .map(|value| parse_genmer_region_label_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_region_requirements",
                "host_guest_region_requirement",
                "host_guest_region_requires",
                "host_guest_region_require",
                "region_requirements",
                "region_requirement",
                "site_requirements",
                "site_requirement",
                "binding_site_requirements",
                "binding_site_requirement",
            ],
        )? {
            options.host_guest_region_requirements = values
                .iter()
                .map(|value| parse_genmer_region_requirement_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_axis",
                "host_guest_region_axis",
                "guest_axis",
                "region_axis",
            ],
        )? {
            options.host_guest_axis = Some(parse_genmer_placement_center_spec(&values.join(","))?);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_axis_min_projection",
                "host_guest_axis_projection_min",
                "guest_axis_min_projection",
                "axis_min_projection",
            ],
        )? {
            options.host_guest_axis_min_projection = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_axis_max_projection",
                "host_guest_axis_projection_max",
                "guest_axis_max_projection",
                "axis_max_projection",
            ],
        )? {
            options.host_guest_axis_max_projection = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_axis_min_radius",
                "host_guest_axis_radius_min",
                "guest_axis_min_radius",
                "axis_min_radius",
            ],
        )? {
            options.host_guest_axis_min_radius = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_axis_max_radius",
                "host_guest_axis_radius_max",
                "guest_axis_max_radius",
                "axis_max_radius",
            ],
        )? {
            options.host_guest_axis_max_radius = Some(value);
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_plane_normal",
                "host_guest_plane",
                "guest_plane_normal",
                "region_plane_normal",
                "plane_normal",
            ],
        )? {
            options.host_guest_plane_normal =
                Some(parse_genmer_placement_center_spec(&values.join(","))?);
        }
        if let Some(value) = self.string(
            "genmer",
            &[
                "host_guest_plane_side",
                "guest_plane_side",
                "region_plane_side",
                "plane_side",
            ],
        )? {
            options.host_guest_plane_side = Some(GenmerPlaneSide::parse(&value)?);
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_hosts",
                "host_guest_host",
                "host_guest_host_fragments",
                "host_guest_host_fragment",
            ],
        )? {
            options.host_guest_host_fragments =
                parse_genmer_fixed_fragment_spec(&values.join(","))?;
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_guests",
                "host_guest_guest",
                "host_guest_guest_fragments",
                "host_guest_guest_fragment",
            ],
        )? {
            options.host_guest_guest_fragments =
                parse_genmer_fixed_fragment_spec(&values.join(","))?;
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_min_distances",
                "pair_min_distance",
                "fragment_pair_min_distances",
                "fragment_pair_min_distance",
            ],
        )? {
            options.pair_min_distances = values
                .iter()
                .map(|value| parse_genmer_pair_distance_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_max_distances",
                "pair_max_distance",
                "fragment_pair_max_distances",
                "fragment_pair_max_distance",
            ],
        )? {
            options.pair_max_distances = values
                .iter()
                .map(|value| parse_genmer_pair_distance_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_centroid_min_distances",
                "pair_centroid_min_distance",
                "pair_center_min_distances",
                "pair_center_min_distance",
                "fragment_pair_centroid_min_distances",
                "fragment_pair_centroid_min_distance",
            ],
        )? {
            options.pair_centroid_min_distances = values
                .iter()
                .map(|value| parse_genmer_pair_distance_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_centroid_max_distances",
                "pair_centroid_max_distance",
                "pair_center_max_distances",
                "pair_center_max_distance",
                "fragment_pair_centroid_max_distances",
                "fragment_pair_centroid_max_distance",
            ],
        )? {
            options.pair_centroid_max_distances = values
                .iter()
                .map(|value| parse_genmer_pair_distance_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_distance_windows",
                "pair_distance_window",
                "pair_windows",
                "pair_window",
                "fragment_pair_distance_windows",
                "fragment_pair_distance_window",
            ],
        )? {
            options.pair_distance_windows = values
                .iter()
                .map(|value| parse_genmer_pair_distance_window_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_centroid_distance_windows",
                "pair_centroid_distance_window",
                "pair_centroid_windows",
                "pair_centroid_window",
                "pair_center_distance_windows",
                "pair_center_distance_window",
                "pair_center_windows",
                "pair_center_window",
                "fragment_pair_centroid_distance_windows",
                "fragment_pair_centroid_distance_window",
            ],
        )? {
            options.pair_centroid_distance_windows = values
                .iter()
                .map(|value| parse_genmer_pair_distance_window_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(value) = self.usize("genmer", &["max_attempts", "attempts"])? {
            options.max_attempts = Some(value);
        }
        if let Some(value) = self.bool(
            "genmer",
            &["allow_partial", "partial", "allow_partial_output"],
        )? {
            options.allow_partial = value;
        }
        if let Some(value) = self.bool("genmer", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }
        Ok(())
    }
}

fn parse_config_rotor_mode(raw: &str) -> Result<RotorMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "simple" | "legacy" | "loose" => Ok(RotorMode::Simple),
        "rdkit-like" | "rdkit" | "rdkitlike" | "smarts-like" | "smartslike" => {
            Ok(RotorMode::RdkitLike)
        }
        "rdkit-strict" | "rdkitstrict" | "strict-rdkit" | "strict-rdkit-like"
        | "rdkit-strict-like" => Ok(RotorMode::RdkitStrict),
        "chemical" | "chem" | "strict" => Ok(RotorMode::Chemical),
        other => Err(SayukiError::new(format!(
            "rotor_mode expects simple, rdkit-like, rdkit-strict, or chemical, got {}",
            other
        ))),
    }
}
