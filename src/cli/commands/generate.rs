use crate::cli::output::format_one_based_atoms;
use crate::{parse_generate_args, GenerateCommand};
use sayuki_clus::generate::{
    genmer_report_text, gentor_report_text, run_genmer, run_gentor, GenmerDedupMode,
};
use sayuki_clus::Result;

// Generation algorithms live in the library so they can be tested without CLI
// output coupling. This wrapper preserves the current human-readable summaries,
// including 1-based atom/bond labels, because those messages double as smoke
// diagnostics for Molclus-style gentor/genmer parity work.
pub(crate) fn cmd_generate(args: &[String]) -> Result<()> {
    let (command, quiet) = parse_generate_args(args)?;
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
                    if result.report_path.is_some() {
                        print!("{}", gentor_report_text(&result));
                    }
                } else {
                    println!("Wrote {}", result.output_path.display());
                    if let Some(path) = result.report_path {
                        println!("Wrote report {}", path.display());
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
                {
                    println!("Dedup mode: {}", result.dedup_mode.as_str());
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
                    if result.report_path.is_some() {
                        print!("{}", genmer_report_text(&result));
                    }
                } else {
                    println!("Wrote {}", result.output_path.display());
                    if let Some(path) = result.report_path {
                        println!("Wrote report {}", path.display());
                    }
                }
            }
        }
    }
    Ok(())
}
