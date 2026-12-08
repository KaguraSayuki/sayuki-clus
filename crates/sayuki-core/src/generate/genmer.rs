// Genmer owns fragment assembly: rigid-fragment placement, host/guest
// distance regions, fragment-pair constraints, acceptance quotas, dedup
// fingerprints, diagnostics, and report rendering. Types remain in the parent
// module for API stability while this implementation becomes independently
// maintainable.
use super::*;

const GENMER_DUPLICATE_DIAGNOSTIC_LIMIT: usize = 20;

impl GenmerRegionDiagnostics {
    pub fn host_guest_distance_rejected(&self) -> usize {
        self.host_guest_distance_min_rejected
            + self.host_guest_distance_max_rejected
            + self.host_guest_distance_window_rejected
    }

    pub fn host_guest_centroid_rejected(&self) -> usize {
        self.host_guest_centroid_min_rejected
            + self.host_guest_centroid_max_rejected
            + self.host_guest_centroid_window_rejected
            + self.host_guest_centroid_region_rejected
            + self.host_guest_region_requirement_rejected
    }

    pub fn host_guest_region_rejected(&self) -> usize {
        self.host_guest_region_axis_min_projection_rejected
            + self.host_guest_region_axis_max_projection_rejected
            + self.host_guest_region_axis_min_radius_rejected
            + self.host_guest_region_axis_max_radius_rejected
            + self.host_guest_region_plane_side_rejected
    }

    fn record_host_guest_distance_reject(&mut self, reason: GenmerHostGuestDistanceReject) {
        match reason {
            GenmerHostGuestDistanceReject::Minimum => {
                self.host_guest_distance_min_rejected += 1;
            }
            GenmerHostGuestDistanceReject::Maximum => {
                self.host_guest_distance_max_rejected += 1;
            }
            GenmerHostGuestDistanceReject::Window => {
                self.host_guest_distance_window_rejected += 1;
            }
            GenmerHostGuestDistanceReject::RegionWindow => {
                self.host_guest_distance_window_rejected += 1;
            }
            GenmerHostGuestDistanceReject::RegionRequirement => {
                self.host_guest_distance_window_rejected += 1;
            }
        }
    }

    fn record_host_guest_centroid_reject(&mut self, reason: GenmerHostGuestDistanceReject) {
        match reason {
            GenmerHostGuestDistanceReject::Minimum => {
                self.host_guest_centroid_min_rejected += 1;
            }
            GenmerHostGuestDistanceReject::Maximum => {
                self.host_guest_centroid_max_rejected += 1;
            }
            GenmerHostGuestDistanceReject::Window => {
                self.host_guest_centroid_window_rejected += 1;
            }
            GenmerHostGuestDistanceReject::RegionWindow => {
                self.host_guest_centroid_region_rejected += 1;
            }
            GenmerHostGuestDistanceReject::RegionRequirement => {
                self.host_guest_region_requirement_rejected += 1;
            }
        }
    }

    fn record_host_guest_region_reject(&mut self, reason: GenmerHostGuestRegionReject) {
        match reason {
            GenmerHostGuestRegionReject::AxisMinProjection => {
                self.host_guest_region_axis_min_projection_rejected += 1;
            }
            GenmerHostGuestRegionReject::AxisMaxProjection => {
                self.host_guest_region_axis_max_projection_rejected += 1;
            }
            GenmerHostGuestRegionReject::AxisMinRadius => {
                self.host_guest_region_axis_min_radius_rejected += 1;
            }
            GenmerHostGuestRegionReject::AxisMaxRadius => {
                self.host_guest_region_axis_max_radius_rejected += 1;
            }
            GenmerHostGuestRegionReject::PlaneSide => {
                self.host_guest_region_plane_side_rejected += 1;
            }
        }
    }
}

impl GenmerRejectionDiagnostics {
    pub fn pair_distance_rejected(&self) -> usize {
        self.pair_distance_min_rejected
            + self.pair_distance_max_rejected
            + self.pair_distance_window_rejected
    }

    pub fn pair_centroid_rejected(&self) -> usize {
        self.pair_centroid_min_rejected
            + self.pair_centroid_max_rejected
            + self.pair_centroid_window_rejected
    }

    fn record_pair_distance_reject(&mut self, reason: GenmerPairDistanceReject) {
        match reason {
            GenmerPairDistanceReject::Minimum => self.pair_distance_min_rejected += 1,
            GenmerPairDistanceReject::Maximum => self.pair_distance_max_rejected += 1,
            GenmerPairDistanceReject::Window => self.pair_distance_window_rejected += 1,
        }
    }

    fn record_pair_centroid_reject(&mut self, reason: GenmerPairDistanceReject) {
        match reason {
            GenmerPairDistanceReject::Minimum => self.pair_centroid_min_rejected += 1,
            GenmerPairDistanceReject::Maximum => self.pair_centroid_max_rejected += 1,
            GenmerPairDistanceReject::Window => self.pair_centroid_window_rejected += 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GenmerHostGuestDistanceReject {
    Minimum,
    Maximum,
    Window,
    RegionWindow,
    RegionRequirement,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GenmerHostGuestRegionReject {
    AxisMinProjection,
    AxisMaxProjection,
    AxisMinRadius,
    AxisMaxRadius,
    PlaneSide,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GenmerPairDistanceReject {
    Minimum,
    Maximum,
    Window,
}

/// Assemble fragment copies into clusters. `files` does every read and write;
/// see `GeneratorFiles`.
pub fn generate_genmer(
    options: &GenmerOptions,
    files: &dyn GeneratorFiles,
) -> Result<GenmerResult> {
    let options = genmer_options_with_placement_preset(options)?;
    validate_genmer_options(&options)?;
    validate_genmer_paths(&options, files)?;
    let loaded = load_genmer_fragments(&options, files)?;
    check_genmer_assembly_size(&loaded)?;
    let options = &options;
    let fragment_records = loaded
        .iter()
        .map(|fragment| GenmerFragmentRecord {
            path: fragment.path.clone(),
            copies: fragment.copies,
            atoms: fragment.frame.atoms.len(),
        })
        .collect::<Vec<_>>();
    let max_attempts = generator_max_attempts(options.count, options.max_attempts)?;
    let mut rng = DeterministicRng::new(options.seed);
    let mut accepted_fingerprints = Vec::<Vec<f64>>::new();
    let mut frames_out = Vec::new();
    let mut records = Vec::new();
    let mut rejected_collisions = 0usize;
    let mut rejected_distance_constraints = 0usize;
    let mut rejected_quota_constraints = 0usize;
    let mut rejected_pair_distance_constraints = 0usize;
    let mut rejected_pair_centroid_distance_constraints = 0usize;
    let mut rejected_geometry_duplicates = 0usize;
    let mut region_diagnostics = GenmerRegionDiagnostics::default();
    let mut rejection_diagnostics = GenmerRejectionDiagnostics::default();
    let mut duplicate_records = Vec::<GenmerDuplicateRecord>::new();
    let mut rejection_records = Vec::<GenmerRejectionRecord>::new();
    let mut quota_counts = HashMap::<String, usize>::new();
    let mut attempts = 0usize;

    while frames_out.len() < options.count && attempts < max_attempts {
        attempts += 1;
        let candidate = assemble_genmer_frame(&loaded, options, &mut rng);
        if has_genmer_collision(
            &candidate.fragment_ids,
            &candidate.frame,
            options.min_distance,
        ) {
            rejected_collisions += 1;
            record_genmer_rejection(
                &mut rejection_records,
                attempts,
                "collision",
                "inter_fragment_min_distance",
                Some(format!("min_distance={:.6}", options.min_distance)),
            );
            continue;
        }
        if genmer_host_guest_constraints_active(options) {
            region_diagnostics.host_guest_distance_checked += 1;
            if let Some(reason) = genmer_host_guest_distance_reject(&candidate, options) {
                region_diagnostics.record_host_guest_distance_reject(reason);
                rejected_distance_constraints += 1;
                record_genmer_rejection(
                    &mut rejection_records,
                    attempts,
                    "distance_constraint",
                    genmer_host_guest_distance_rejection_reason(reason),
                    None,
                );
                continue;
            }
            region_diagnostics.host_guest_distance_passed += 1;
        }
        if genmer_host_guest_centroid_constraints_active(options) {
            region_diagnostics.host_guest_centroid_checked += 1;
            if let Some(reason) = genmer_host_guest_centroid_distance_reject(&candidate, options) {
                region_diagnostics.record_host_guest_centroid_reject(reason);
                rejected_distance_constraints += 1;
                record_genmer_rejection(
                    &mut rejection_records,
                    attempts,
                    "distance_constraint",
                    genmer_host_guest_centroid_rejection_reason(reason),
                    None,
                );
                continue;
            }
            region_diagnostics.host_guest_centroid_passed += 1;
        }
        if genmer_host_guest_region_constraints_active(options) {
            region_diagnostics.host_guest_region_checked += 1;
            if let Some(reason) = genmer_host_guest_region_reject(&candidate, options) {
                region_diagnostics.record_host_guest_region_reject(reason);
                rejected_distance_constraints += 1;
                record_genmer_rejection(
                    &mut rejection_records,
                    attempts,
                    "distance_constraint",
                    genmer_host_guest_region_rejection_reason(reason),
                    None,
                );
                continue;
            }
            region_diagnostics.host_guest_region_passed += 1;
        }
        if let Some(reason) = genmer_pair_distance_reject(&candidate, options) {
            rejection_diagnostics.record_pair_distance_reject(reason);
            rejected_pair_distance_constraints += 1;
            record_genmer_rejection(
                &mut rejection_records,
                attempts,
                "pair_distance_constraint",
                genmer_pair_distance_rejection_reason(reason),
                None,
            );
            continue;
        }
        if let Some(reason) = genmer_pair_centroid_distance_reject(&candidate, options) {
            rejection_diagnostics.record_pair_centroid_reject(reason);
            rejected_pair_centroid_distance_constraints += 1;
            record_genmer_rejection(
                &mut rejection_records,
                attempts,
                "pair_centroid_distance_constraint",
                genmer_pair_centroid_rejection_reason(reason),
                None,
            );
            continue;
        }
        let quota_keys = genmer_acceptance_quota_keys(&candidate, options);
        if violates_genmer_acceptance_quotas(&quota_keys, &quota_counts, &options.acceptance_quotas)
        {
            rejected_quota_constraints += 1;
            record_genmer_rejection(
                &mut rejection_records,
                attempts,
                "quota_constraint",
                "acceptance_quota",
                Some(format!("keys={}", quota_keys.join(","))),
            );
            continue;
        }
        let fingerprint = genmer_distance_fingerprint(&candidate, options);
        if let Some(threshold) = options.dedup_threshold {
            if let Some(duplicate) =
                nearest_geometry_duplicate(&fingerprint, &accepted_fingerprints, threshold)
            {
                rejected_geometry_duplicates += 1;
                let duplicate_detail = format!(
                    "accepted_frame={};rms_delta={:.6};threshold={:.6};mode={};fingerprint_len={}",
                    duplicate.accepted_index + 1,
                    duplicate.rms_delta,
                    threshold,
                    options.dedup_mode.as_str(),
                    fingerprint.len()
                );
                record_genmer_duplicate(
                    &mut duplicate_records,
                    attempts,
                    duplicate,
                    threshold,
                    options.dedup_mode,
                    fingerprint.len(),
                );
                record_genmer_rejection(
                    &mut rejection_records,
                    attempts,
                    "geometry_duplicate",
                    "distance_fingerprint",
                    Some(duplicate_detail),
                );
                continue;
            }
        }
        let output_index = frames_out.len() + 1;
        let mut frame = candidate.frame;
        frame.comment = genmer_comment(output_index, attempts, options, &loaded, &frame);
        accepted_fingerprints.push(fingerprint);
        record_genmer_acceptance_quota_keys(
            &quota_keys,
            &mut quota_counts,
            &options.acceptance_quotas,
        );
        records.push(GenmerFrameRecord {
            output_index,
            attempt: attempts,
            atom_count: frame.atoms.len(),
        });
        frames_out.push(frame);
    }

    let partial = frames_out.len() != options.count;
    if partial && (!options.allow_partial || frames_out.is_empty()) {
        let adaptive_hints = genmer_adaptive_attempt_hints(GenmerAttemptStats {
            requested_count: options.count,
            accepted_count: frames_out.len(),
            attempts,
            rejected_collisions,
            rejected_distance_constraints,
            rejected_quota_constraints,
            rejected_pair_distance_constraints,
            rejected_pair_centroid_distance_constraints,
            rejected_geometry_duplicates,
        });
        let report_suffix = write_genmer_failure_report(
            options,
            files,
            &fragment_records,
            &records,
            frames_out.len(),
            attempts,
            rejected_collisions,
            rejected_distance_constraints,
            rejected_quota_constraints,
            rejected_pair_distance_constraints,
            rejected_pair_centroid_distance_constraints,
            rejected_geometry_duplicates,
            &region_diagnostics,
            &rejection_diagnostics,
            &duplicate_records,
            &rejection_records,
        )?;
        return Err(SayukiError::new(format!(
            "generate genmer accepted {} of {} requested frame(s) after {} attempt(s); rejected_collision={}, rejected_distance_constraint={}, rejected_quota_constraint={}, rejected_pair_distance_constraint={}, rejected_pair_centroid_distance_constraint={}, rejected_geometry_duplicate={}; region_diagnostics={}; rejection_diagnostics={}; adaptive_hints={}{}",
            frames_out.len(),
            options.count,
            attempts,
            rejected_collisions,
            rejected_distance_constraints,
            rejected_quota_constraints,
            rejected_pair_distance_constraints,
            rejected_pair_centroid_distance_constraints,
            rejected_geometry_duplicates,
            genmer_region_diagnostics_label(&region_diagnostics),
            genmer_rejection_diagnostics_label(&rejection_diagnostics),
            genmer_adaptive_attempt_hints_label(&adaptive_hints),
            report_suffix
        )));
    }

    let fixed_fragments = genmer_fixed_fragments(options);
    let host_guest_host_fragments =
        normalize_genmer_fragment_selector(&options.host_guest_host_fragments);
    let host_guest_guest_fragments =
        normalize_genmer_fragment_selector(&options.host_guest_guest_fragments);
    let result = GenmerResult {
        output_path: options.output_path.clone(),
        report_path: options.report_path.clone(),
        dedup_audit_path: options.dedup_audit_path.clone(),
        assembly_table_path: options.assembly_table_path.clone(),
        rejection_audit_path: options.rejection_audit_path.clone(),
        placement_preset: options.placement_preset,
        requested_count: options.count,
        frame_count: frames_out.len(),
        attempts,
        rejected_collisions,
        rejected_distance_constraints,
        rejected_quota_constraints,
        rejected_pair_distance_constraints,
        rejected_pair_centroid_distance_constraints,
        rejected_geometry_duplicates,
        region_diagnostics,
        rejection_diagnostics,
        seed: options.seed,
        box_size: options.box_size,
        min_distance: options.min_distance,
        dedup_threshold: options.dedup_threshold,
        dedup_mode: options.dedup_mode,
        dedup_quantize: options.dedup_quantize,
        fragment_labels: options.fragment_labels.clone(),
        acceptance_quotas: options.acceptance_quotas.clone(),
        fixed_fragment: genmer_fixed_fragment_primary(&fixed_fragments),
        fixed_fragments,
        placement_center: options.placement_center,
        placement_min_radius: options.placement_min_radius,
        placement_max_radius: options.placement_max_radius,
        host_guest_min_distance: options.host_guest_min_distance,
        host_guest_max_distance: options.host_guest_max_distance,
        host_guest_distance_windows: options.host_guest_distance_windows.clone(),
        host_guest_centroid_min_distance: options.host_guest_centroid_min_distance,
        host_guest_centroid_max_distance: options.host_guest_centroid_max_distance,
        host_guest_centroid_distance_windows: options.host_guest_centroid_distance_windows.clone(),
        host_guest_centers: options.host_guest_centers.clone(),
        host_guest_regions: options.host_guest_regions.clone(),
        host_guest_region_labels: options.host_guest_region_labels.clone(),
        host_guest_region_requirements: options.host_guest_region_requirements.clone(),
        host_guest_axis: options.host_guest_axis,
        host_guest_axis_min_projection: options.host_guest_axis_min_projection,
        host_guest_axis_max_projection: options.host_guest_axis_max_projection,
        host_guest_axis_min_radius: options.host_guest_axis_min_radius,
        host_guest_axis_max_radius: options.host_guest_axis_max_radius,
        host_guest_plane_normal: options.host_guest_plane_normal,
        host_guest_plane_side: options.host_guest_plane_side,
        host_guest_host_fragments,
        host_guest_guest_fragments,
        pair_min_distances: options.pair_min_distances.clone(),
        pair_max_distances: options.pair_max_distances.clone(),
        pair_centroid_min_distances: options.pair_centroid_min_distances.clone(),
        pair_centroid_max_distances: options.pair_centroid_max_distances.clone(),
        pair_distance_windows: options.pair_distance_windows.clone(),
        pair_centroid_distance_windows: options.pair_centroid_distance_windows.clone(),
        partial,
        allow_partial: options.allow_partial,
        fragments: fragment_records,
        records,
        duplicate_records,
        rejection_records,
        dry_run: options.dry_run,
    };

    if !options.dry_run {
        // Assembly and duplicate analysis may run for a long time. Repeat the
        // path-identity and no-symlink checks at the write boundary instead of
        // relying only on the command-entry preflight.
        validate_genmer_paths(options, files)?;
        let output_items = frames_out
            .into_iter()
            .map(|frame| (frame, None))
            .collect::<Vec<_>>();
        files.write_frames(&options.output_path, &output_items)?;
        if let Some(path) = &options.report_path {
            files.write_text(path, &genmer_report_text(&result))?;
        }
        if let Some(path) = &options.dedup_audit_path {
            files.write_text(
                path,
                &genmer_duplicate_audit_tsv_text(&result.duplicate_records),
            )?;
        }
        if let Some(path) = &options.assembly_table_path {
            files.write_text(path, &genmer_assembly_table_tsv_text(&result.records))?;
        }
        if let Some(path) = &options.rejection_audit_path {
            files.write_text(
                path,
                &genmer_rejection_audit_tsv_text(&result.rejection_records),
            )?;
        }
    }

    Ok(result)
}

fn validate_genmer_paths(options: &GenmerOptions, files: &dyn GeneratorFiles) -> Result<()> {
    let inputs = options
        .fragments
        .iter()
        .map(|fragment| GeneratorPath::new("--fragment", &fragment.path))
        .collect::<Vec<_>>();

    let mut outputs = vec![GeneratorPath::new("--output", &options.output_path)];
    if let Some(path) = &options.report_path {
        outputs.push(GeneratorPath::new("--report", path));
    }
    if let Some(path) = &options.dedup_audit_path {
        outputs.push(GeneratorPath::new("--dedup-audit", path));
    }
    if let Some(path) = &options.assembly_table_path {
        outputs.push(GeneratorPath::new("--assembly-table", path));
    }
    if let Some(path) = &options.rejection_audit_path {
        outputs.push(GeneratorPath::new("--rejection-audit", path));
    }

    files.check_paths("generate genmer", &inputs, &outputs)
}

#[allow(clippy::too_many_arguments)]
fn write_genmer_failure_report(
    options: &GenmerOptions,
    files: &dyn GeneratorFiles,
    fragment_records: &[GenmerFragmentRecord],
    records: &[GenmerFrameRecord],
    accepted_count: usize,
    attempts: usize,
    rejected_collisions: usize,
    rejected_distance_constraints: usize,
    rejected_quota_constraints: usize,
    rejected_pair_distance_constraints: usize,
    rejected_pair_centroid_distance_constraints: usize,
    rejected_geometry_duplicates: usize,
    region_diagnostics: &GenmerRegionDiagnostics,
    rejection_diagnostics: &GenmerRejectionDiagnostics,
    duplicate_records: &[GenmerDuplicateRecord],
    rejection_records: &[GenmerRejectionRecord],
) -> Result<String> {
    // Failure reports must mirror the exact state that caused the command to
    // abort. Do not recompute diagnostics from output files here: in the
    // failing path there may be no `traj.xyz`, and the in-memory counters are
    // the only faithful record of why every attempted assembly was rejected.
    if options.dry_run {
        return Ok(String::new());
    }
    validate_genmer_paths(options, files)?;
    let fixed_fragments = genmer_fixed_fragments(options);
    let result = GenmerResult {
        output_path: options.output_path.clone(),
        report_path: options.report_path.clone(),
        dedup_audit_path: options.dedup_audit_path.clone(),
        assembly_table_path: options.assembly_table_path.clone(),
        rejection_audit_path: options.rejection_audit_path.clone(),
        placement_preset: options.placement_preset,
        requested_count: options.count,
        frame_count: accepted_count,
        attempts,
        rejected_collisions,
        rejected_distance_constraints,
        rejected_quota_constraints,
        rejected_pair_distance_constraints,
        rejected_pair_centroid_distance_constraints,
        rejected_geometry_duplicates,
        region_diagnostics: region_diagnostics.clone(),
        rejection_diagnostics: rejection_diagnostics.clone(),
        seed: options.seed,
        box_size: options.box_size,
        min_distance: options.min_distance,
        dedup_threshold: options.dedup_threshold,
        dedup_mode: options.dedup_mode,
        dedup_quantize: options.dedup_quantize,
        fragment_labels: options.fragment_labels.clone(),
        acceptance_quotas: options.acceptance_quotas.clone(),
        fixed_fragment: genmer_fixed_fragment_primary(&fixed_fragments),
        fixed_fragments,
        placement_center: options.placement_center,
        placement_min_radius: options.placement_min_radius,
        placement_max_radius: options.placement_max_radius,
        host_guest_min_distance: options.host_guest_min_distance,
        host_guest_max_distance: options.host_guest_max_distance,
        host_guest_distance_windows: options.host_guest_distance_windows.clone(),
        host_guest_centroid_min_distance: options.host_guest_centroid_min_distance,
        host_guest_centroid_max_distance: options.host_guest_centroid_max_distance,
        host_guest_centroid_distance_windows: options.host_guest_centroid_distance_windows.clone(),
        host_guest_centers: options.host_guest_centers.clone(),
        host_guest_regions: options.host_guest_regions.clone(),
        host_guest_region_labels: options.host_guest_region_labels.clone(),
        host_guest_region_requirements: options.host_guest_region_requirements.clone(),
        host_guest_axis: options.host_guest_axis,
        host_guest_axis_min_projection: options.host_guest_axis_min_projection,
        host_guest_axis_max_projection: options.host_guest_axis_max_projection,
        host_guest_axis_min_radius: options.host_guest_axis_min_radius,
        host_guest_axis_max_radius: options.host_guest_axis_max_radius,
        host_guest_plane_normal: options.host_guest_plane_normal,
        host_guest_plane_side: options.host_guest_plane_side,
        host_guest_host_fragments: normalize_genmer_fragment_selector(
            &options.host_guest_host_fragments,
        ),
        host_guest_guest_fragments: normalize_genmer_fragment_selector(
            &options.host_guest_guest_fragments,
        ),
        pair_min_distances: options.pair_min_distances.clone(),
        pair_max_distances: options.pair_max_distances.clone(),
        pair_centroid_min_distances: options.pair_centroid_min_distances.clone(),
        pair_centroid_max_distances: options.pair_centroid_max_distances.clone(),
        pair_distance_windows: options.pair_distance_windows.clone(),
        pair_centroid_distance_windows: options.pair_centroid_distance_windows.clone(),
        partial: true,
        allow_partial: options.allow_partial,
        fragments: fragment_records.to_vec(),
        records: records.to_vec(),
        duplicate_records: duplicate_records.to_vec(),
        rejection_records: rejection_records.to_vec(),
        dry_run: options.dry_run,
    };
    let mut suffix = String::new();
    if let Some(path) = &options.report_path {
        files.write_text(path, &genmer_report_text(&result))?;
        suffix.push_str(&format!("; wrote diagnostic report {}", path.display()));
    }
    if let Some(path) = &options.dedup_audit_path {
        files.write_text(path, &genmer_duplicate_audit_tsv_text(duplicate_records))?;
        suffix.push_str(&format!("; wrote duplicate audit {}", path.display()));
    }
    if let Some(path) = &options.assembly_table_path {
        files.write_text(path, &genmer_assembly_table_tsv_text(records))?;
        suffix.push_str(&format!("; wrote assembly table {}", path.display()));
    }
    if let Some(path) = &options.rejection_audit_path {
        files.write_text(path, &genmer_rejection_audit_tsv_text(rejection_records))?;
        suffix.push_str(&format!("; wrote rejection audit {}", path.display()));
    }
    Ok(suffix)
}

pub fn genmer_report_text(result: &GenmerResult) -> String {
    let diagnostics = &result.region_diagnostics;
    let adaptive_hints = genmer_adaptive_attempt_hints(genmer_attempt_stats_from_result(result));
    let mut lines = vec![
        "SayukiClus genmer report".to_string(),
        format!("output: {}", result.output_path.display()),
        format!(
            "placement_preset: {}",
            result
                .placement_preset
                .map(GenmerPlacementPreset::as_str)
                .unwrap_or("off")
        ),
        format!("requested_frames: {}", result.requested_count),
        format!("accepted_frames: {}", result.frame_count),
        format!("attempts: {}", result.attempts),
        format!("partial_output: {}", result.partial),
        format!("allow_partial: {}", result.allow_partial),
        "generation_summary:".to_string(),
        format!(
            "  requested={} accepted={} attempts={} total_rejected={} acceptance_rate={:.2}%",
            result.requested_count,
            result.frame_count,
            result.attempts,
            genmer_total_rejected(result),
            genmer_acceptance_rate_percent(result)
        ),
        format!(
            "  rejection_counts: {}",
            genmer_rejection_counts_label(result)
        ),
        format!(
            "  dominant_rejections: {}",
            genmer_dominant_rejections_label(&genmer_rejection_count_pairs(result))
        ),
        format!("rejected_collision: {}", result.rejected_collisions),
        format!(
            "rejected_distance_constraint: {}",
            result.rejected_distance_constraints
        ),
        format!(
            "rejected_quota_constraint: {}",
            result.rejected_quota_constraints
        ),
        format!(
            "rejected_pair_distance_constraint: {}",
            result.rejected_pair_distance_constraints
        ),
        format!(
            "rejected_pair_centroid_distance_constraint: {}",
            result.rejected_pair_centroid_distance_constraints
        ),
        format!(
            "rejected_geometry_duplicate: {}",
            result.rejected_geometry_duplicates
        ),
        format!(
            "adaptive_attempt_hints: {}",
            genmer_adaptive_attempt_hints_label(&adaptive_hints)
        ),
        format!(
            "host_guest_distance_checked: {}",
            diagnostics.host_guest_distance_checked
        ),
        format!(
            "host_guest_distance_passed: {}",
            diagnostics.host_guest_distance_passed
        ),
        format!(
            "host_guest_distance_rejected: {}",
            diagnostics.host_guest_distance_rejected()
        ),
        format!(
            "host_guest_distance_min_rejected: {}",
            diagnostics.host_guest_distance_min_rejected
        ),
        format!(
            "host_guest_distance_max_rejected: {}",
            diagnostics.host_guest_distance_max_rejected
        ),
        format!(
            "host_guest_distance_window_rejected: {}",
            diagnostics.host_guest_distance_window_rejected
        ),
        format!(
            "host_guest_centroid_checked: {}",
            diagnostics.host_guest_centroid_checked
        ),
        format!(
            "host_guest_centroid_passed: {}",
            diagnostics.host_guest_centroid_passed
        ),
        format!(
            "host_guest_centroid_rejected: {}",
            diagnostics.host_guest_centroid_rejected()
        ),
        format!(
            "host_guest_centroid_min_rejected: {}",
            diagnostics.host_guest_centroid_min_rejected
        ),
        format!(
            "host_guest_centroid_max_rejected: {}",
            diagnostics.host_guest_centroid_max_rejected
        ),
        format!(
            "host_guest_centroid_window_rejected: {}",
            diagnostics.host_guest_centroid_window_rejected
        ),
        format!(
            "host_guest_centroid_region_rejected: {}",
            diagnostics.host_guest_centroid_region_rejected
        ),
        format!(
            "host_guest_region_requirement_rejected: {}",
            diagnostics.host_guest_region_requirement_rejected
        ),
        format!(
            "host_guest_region_checked: {}",
            diagnostics.host_guest_region_checked
        ),
        format!(
            "host_guest_region_passed: {}",
            diagnostics.host_guest_region_passed
        ),
        format!(
            "host_guest_region_rejected: {}",
            diagnostics.host_guest_region_rejected()
        ),
        format!(
            "host_guest_region_axis_min_projection_rejected: {}",
            diagnostics.host_guest_region_axis_min_projection_rejected
        ),
        format!(
            "host_guest_region_axis_max_projection_rejected: {}",
            diagnostics.host_guest_region_axis_max_projection_rejected
        ),
        format!(
            "host_guest_region_axis_min_radius_rejected: {}",
            diagnostics.host_guest_region_axis_min_radius_rejected
        ),
        format!(
            "host_guest_region_axis_max_radius_rejected: {}",
            diagnostics.host_guest_region_axis_max_radius_rejected
        ),
        format!(
            "host_guest_region_plane_side_rejected: {}",
            diagnostics.host_guest_region_plane_side_rejected
        ),
        format!("seed: {}", result.seed),
        format!("box_size: {:.6}", result.box_size),
        format!("min_distance: {:.6}", result.min_distance),
        format!(
            "placement_min_radius: {}",
            result
                .placement_min_radius
                .map(|radius| format!("{:.6}", radius))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "placement_max_radius: {}",
            result
                .placement_max_radius
                .map(|radius| format!("{:.6}", radius))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_min_distance: {}",
            result
                .host_guest_min_distance
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_max_distance: {}",
            result
                .host_guest_max_distance
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_distance_windows: {}",
            genmer_distance_window_list_label(&result.host_guest_distance_windows)
        ),
        format!(
            "host_guest_centroid_min_distance: {}",
            result
                .host_guest_centroid_min_distance
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_centroid_max_distance: {}",
            result
                .host_guest_centroid_max_distance
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_centroid_distance_windows: {}",
            genmer_distance_window_list_label(&result.host_guest_centroid_distance_windows)
        ),
        format!(
            "host_guest_centers: {}",
            genmer_center_list_label(&result.host_guest_centers)
        ),
        format!(
            "host_guest_regions: {}",
            genmer_centroid_region_list_label(&result.host_guest_regions)
        ),
        format!(
            "host_guest_region_labels: {}",
            genmer_region_label_list_label(&result.host_guest_region_labels)
        ),
        format!(
            "host_guest_region_requirements: {}",
            genmer_region_requirement_list_label(&result.host_guest_region_requirements)
        ),
        format!(
            "host_guest_axis: {}",
            result
                .host_guest_axis
                .map(genmer_center_label)
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_axis_min_projection: {}",
            result
                .host_guest_axis_min_projection
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_axis_max_projection: {}",
            result
                .host_guest_axis_max_projection
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_axis_min_radius: {}",
            result
                .host_guest_axis_min_radius
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_axis_max_radius: {}",
            result
                .host_guest_axis_max_radius
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_plane_normal: {}",
            result
                .host_guest_plane_normal
                .map(genmer_center_label)
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_plane_side: {}",
            result
                .host_guest_plane_side
                .map(GenmerPlaneSide::as_str)
                .unwrap_or("off")
        ),
        format!(
            "host_guest_hosts: {}",
            genmer_fixed_fragment_label(&result.host_guest_host_fragments)
        ),
        format!(
            "host_guest_guests: {}",
            genmer_fixed_fragment_label(&result.host_guest_guest_fragments)
        ),
        format!(
            "pair_min_distances: {}",
            genmer_pair_distance_list_label(&result.pair_min_distances)
        ),
        format!(
            "pair_max_distances: {}",
            genmer_pair_distance_list_label(&result.pair_max_distances)
        ),
        format!(
            "pair_centroid_min_distances: {}",
            genmer_pair_distance_list_label(&result.pair_centroid_min_distances)
        ),
        format!(
            "pair_centroid_max_distances: {}",
            genmer_pair_distance_list_label(&result.pair_centroid_max_distances)
        ),
        format!(
            "pair_distance_windows: {}",
            genmer_pair_distance_window_list_label(&result.pair_distance_windows)
        ),
        format!(
            "pair_centroid_distance_windows: {}",
            genmer_pair_distance_window_list_label(&result.pair_centroid_distance_windows)
        ),
        format!(
            "pair_distance_rejected: {}",
            result.rejection_diagnostics.pair_distance_rejected()
        ),
        format!(
            "pair_distance_min_rejected: {}",
            result.rejection_diagnostics.pair_distance_min_rejected
        ),
        format!(
            "pair_distance_max_rejected: {}",
            result.rejection_diagnostics.pair_distance_max_rejected
        ),
        format!(
            "pair_distance_window_rejected: {}",
            result.rejection_diagnostics.pair_distance_window_rejected
        ),
        format!(
            "pair_centroid_rejected: {}",
            result.rejection_diagnostics.pair_centroid_rejected()
        ),
        format!(
            "pair_centroid_min_rejected: {}",
            result.rejection_diagnostics.pair_centroid_min_rejected
        ),
        format!(
            "pair_centroid_max_rejected: {}",
            result.rejection_diagnostics.pair_centroid_max_rejected
        ),
        format!(
            "pair_centroid_window_rejected: {}",
            result.rejection_diagnostics.pair_centroid_window_rejected
        ),
        format!(
            "fixed_fragment: {}",
            result
                .fixed_fragment
                .map(|index| index.to_string())
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "fixed_fragments: {}",
            genmer_fixed_fragment_label(&result.fixed_fragments)
        ),
        format!(
            "placement_center: {}",
            result
                .placement_center
                .map(genmer_center_label)
                .unwrap_or_else(|| "auto".to_string())
        ),
        format!(
            "dedup_threshold: {}",
            result
                .dedup_threshold
                .map(|threshold| format!("{:.6}", threshold))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!("dedup_mode: {}", result.dedup_mode.as_str()),
        format!(
            "dedup_quantize: {}",
            result
                .dedup_quantize
                .map(|quantize| format!("{:.6}", quantize))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "dedup_audit: {}",
            result
                .dedup_audit_path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "assembly_table: {}",
            result
                .assembly_table_path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "rejection_audit: {}",
            result
                .rejection_audit_path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "dedup_duplicate_audit: showing {} of {}",
            result
                .duplicate_records
                .len()
                .min(GENMER_DUPLICATE_DIAGNOSTIC_LIMIT),
            result.rejected_geometry_duplicates
        ),
        format!(
            "dedup_duplicate_audit_limit: {}",
            GENMER_DUPLICATE_DIAGNOSTIC_LIMIT
        ),
        format!(
            "fragment_labels: {}",
            genmer_fragment_label_list_label(&result.fragment_labels)
        ),
        format!(
            "acceptance_quotas: {}",
            genmer_acceptance_quota_list_label(&result.acceptance_quotas)
        ),
        "fragments:".to_string(),
    ];
    for (idx, fragment) in result.fragments.iter().enumerate() {
        lines.push(format!(
            "  fragment={} path={} copies={} atoms={}",
            idx + 1,
            fragment.path.display(),
            fragment.copies,
            fragment.atoms
        ));
    }
    lines.push("frames:".to_string());
    for record in &result.records {
        lines.push(format!(
            "  frame={} attempt={} atoms={}",
            record.output_index, record.attempt, record.atom_count
        ));
    }
    if !result.duplicate_records.is_empty() {
        lines.push("duplicate_match_summary:".to_string());
        for summary in genmer_duplicate_match_summary(&result.duplicate_records) {
            lines.push(format!(
                "  accepted_frame={} count={} first_attempt={} last_attempt={} min_rms_delta={:.6} mean_rms_delta={:.6} max_rms_delta={:.6} threshold={:.6} mode={} fingerprint_len={}",
                summary.accepted_frame,
                summary.count,
                summary.first_attempt,
                summary.last_attempt,
                summary.min_rms_delta,
                summary.mean_rms_delta(),
                summary.max_rms_delta,
                summary.threshold,
                summary.mode.as_str(),
                summary.fingerprint_len
            ));
        }
        lines.push("duplicate_matches:".to_string());
        for record in result
            .duplicate_records
            .iter()
            .take(GENMER_DUPLICATE_DIAGNOSTIC_LIMIT)
        {
            lines.push(format!(
                "  attempt={} accepted_frame={} rms_delta={:.6} threshold={:.6} mode={} fingerprint_len={}",
                record.attempt,
                record.accepted_frame,
                record.rms_delta,
                record.threshold,
                record.mode.as_str(),
                record.fingerprint_len
            ));
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

fn genmer_assembly_table_tsv_text(records: &[GenmerFrameRecord]) -> String {
    // This table is deliberately narrower than the human report. It is the
    // stable machine-readable ledger of accepted assemblies: frame numbering is
    // 1-based to match the output XYZ, and `attempt` links an accepted frame
    // back to the stochastic placement loop without exposing internal geometry
    // fingerprints that may change as dedup modes evolve.
    let mut lines = vec!["frame\tattempt\tatom_count".to_string()];
    for record in records {
        lines.push(format!(
            "{}\t{}\t{}",
            record.output_index, record.attempt, record.atom_count
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn genmer_rejection_audit_tsv_text(records: &[GenmerRejectionRecord]) -> String {
    // The aggregate counters and adaptive hints are intentionally compact, but
    // strict placement jobs sometimes need the complete rejection trail to
    // decide whether one constraint is impossible or merely too tight. This
    // TSV is the lossless attempt-level stream; keep the human report bounded
    // and put high-volume diagnostics here instead.
    let mut lines = vec!["attempt\tcategory\treason\tdetail".to_string()];
    for record in records {
        lines.push(format!(
            "{}\t{}\t{}\t{}",
            record.attempt,
            tsv_cell(&record.category),
            tsv_cell(&record.reason),
            record.detail.as_deref().map(tsv_cell).unwrap_or_default()
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn tsv_cell(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
}

fn genmer_total_rejected(result: &GenmerResult) -> usize {
    genmer_rejection_count_pairs(result)
        .iter()
        .map(|(_, count)| *count)
        .sum()
}

fn genmer_acceptance_rate_percent(result: &GenmerResult) -> f64 {
    if result.attempts == 0 {
        0.0
    } else {
        (result.frame_count as f64 / result.attempts as f64) * 100.0
    }
}

fn genmer_rejection_counts_label(result: &GenmerResult) -> String {
    genmer_rejection_count_pairs(result)
        .iter()
        .map(|(label, count)| format!("{label}={count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn genmer_rejection_count_pairs(result: &GenmerResult) -> Vec<(&'static str, usize)> {
    vec![
        ("collision", result.rejected_collisions),
        ("distance_constraint", result.rejected_distance_constraints),
        ("quota_constraint", result.rejected_quota_constraints),
        (
            "pair_distance_constraint",
            result.rejected_pair_distance_constraints,
        ),
        (
            "pair_centroid_distance_constraint",
            result.rejected_pair_centroid_distance_constraints,
        ),
        ("geometry_duplicate", result.rejected_geometry_duplicates),
    ]
}

fn genmer_dominant_rejections_label(counts: &[(&'static str, usize)]) -> String {
    // Preserve the fixed category order from genmer_rejection_count_pairs while
    // still showing ties. The summary is a report-only lens over the counters,
    // not a replacement for the detailed diagnostics below it.
    let max_count = counts.iter().map(|(_, count)| *count).max().unwrap_or(0);
    if max_count == 0 {
        return "none".to_string();
    }
    counts
        .iter()
        .filter(|(_, count)| *count == max_count)
        .map(|(label, count)| format!("{label}={count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Clone, Debug)]
struct GenmerDuplicateSummary {
    accepted_frame: usize,
    count: usize,
    first_attempt: usize,
    last_attempt: usize,
    min_rms_delta: f64,
    max_rms_delta: f64,
    sum_rms_delta: f64,
    threshold: f64,
    mode: GenmerDedupMode,
    fingerprint_len: usize,
}

impl GenmerDuplicateSummary {
    fn new(record: &GenmerDuplicateRecord) -> Self {
        Self {
            accepted_frame: record.accepted_frame,
            count: 1,
            first_attempt: record.attempt,
            last_attempt: record.attempt,
            min_rms_delta: record.rms_delta,
            max_rms_delta: record.rms_delta,
            sum_rms_delta: record.rms_delta,
            threshold: record.threshold,
            mode: record.mode,
            fingerprint_len: record.fingerprint_len,
        }
    }

    fn record(&mut self, record: &GenmerDuplicateRecord) {
        self.count += 1;
        self.first_attempt = self.first_attempt.min(record.attempt);
        self.last_attempt = self.last_attempt.max(record.attempt);
        self.min_rms_delta = self.min_rms_delta.min(record.rms_delta);
        self.max_rms_delta = self.max_rms_delta.max(record.rms_delta);
        self.sum_rms_delta += record.rms_delta;
        self.threshold = self.threshold.max(record.threshold);
        self.fingerprint_len = self.fingerprint_len.max(record.fingerprint_len);
    }

    fn mean_rms_delta(&self) -> f64 {
        self.sum_rms_delta / self.count as f64
    }
}

fn genmer_duplicate_match_summary(
    records: &[GenmerDuplicateRecord],
) -> Vec<GenmerDuplicateSummary> {
    // This summary is derived only for report readability. The duplicate
    // decision has already happened by this point, so grouping must not feed
    // back into acceptance, TSV export, or retry behavior.
    let mut by_frame = std::collections::BTreeMap::<usize, GenmerDuplicateSummary>::new();
    for record in records {
        by_frame
            .entry(record.accepted_frame)
            .and_modify(|summary| summary.record(record))
            .or_insert_with(|| GenmerDuplicateSummary::new(record));
    }
    let mut summaries = by_frame.into_values().collect::<Vec<_>>();
    summaries.sort_by(|left, right| {
        right
            .count
            .cmp(&left.count)
            .then_with(|| left.accepted_frame.cmp(&right.accepted_frame))
    });
    summaries
}

fn genmer_duplicate_audit_tsv_text(records: &[GenmerDuplicateRecord]) -> String {
    // The human report intentionally shows only the first few duplicate
    // examples, but large host/guest jobs often need the full rejection trail
    // to tune thresholds. TSV keeps that complete audit machine-readable
    // without changing the report into a giant log file.
    let mut lines =
        vec!["attempt\taccepted_frame\trms_delta\tthreshold\tmode\tfingerprint_len".to_string()];
    for record in records {
        lines.push(format!(
            "{}\t{}\t{:.6}\t{:.6}\t{}\t{}",
            record.attempt,
            record.accepted_frame,
            record.rms_delta,
            record.threshold,
            record.mode.as_str(),
            record.fingerprint_len
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn record_genmer_duplicate(
    records: &mut Vec<GenmerDuplicateRecord>,
    attempt: usize,
    duplicate: super::fingerprint::GeometryDuplicateMatch,
    threshold: f64,
    mode: GenmerDedupMode,
    fingerprint_len: usize,
) {
    // Keep every duplicate match in memory so optional TSV export can audit a
    // strict run completely. Report rendering remains bounded separately; do
    // not reintroduce truncation here or `--dedup-audit` will silently lose the
    // records users asked to preserve.
    records.push(GenmerDuplicateRecord {
        attempt,
        accepted_frame: duplicate.accepted_index + 1,
        rms_delta: duplicate.rms_delta,
        threshold,
        mode,
        fingerprint_len,
    });
}

fn record_genmer_rejection(
    records: &mut Vec<GenmerRejectionRecord>,
    attempt: usize,
    category: &str,
    reason: &str,
    detail: Option<String>,
) {
    records.push(GenmerRejectionRecord {
        attempt,
        category: category.to_string(),
        reason: reason.to_string(),
        detail,
    });
}

fn genmer_host_guest_distance_rejection_reason(
    reason: GenmerHostGuestDistanceReject,
) -> &'static str {
    match reason {
        GenmerHostGuestDistanceReject::Minimum => "host_guest_min_distance",
        GenmerHostGuestDistanceReject::Maximum => "host_guest_max_distance",
        GenmerHostGuestDistanceReject::Window => "host_guest_distance_window",
        GenmerHostGuestDistanceReject::RegionWindow => "host_guest_region_window",
        GenmerHostGuestDistanceReject::RegionRequirement => "host_guest_region_requirement",
    }
}

fn genmer_host_guest_centroid_rejection_reason(
    reason: GenmerHostGuestDistanceReject,
) -> &'static str {
    match reason {
        GenmerHostGuestDistanceReject::Minimum => "host_guest_centroid_min_distance",
        GenmerHostGuestDistanceReject::Maximum => "host_guest_centroid_max_distance",
        GenmerHostGuestDistanceReject::Window => "host_guest_centroid_distance_window",
        GenmerHostGuestDistanceReject::RegionWindow => "host_guest_centroid_region_window",
        GenmerHostGuestDistanceReject::RegionRequirement => {
            "host_guest_centroid_region_requirement"
        }
    }
}

fn genmer_host_guest_region_rejection_reason(reason: GenmerHostGuestRegionReject) -> &'static str {
    match reason {
        GenmerHostGuestRegionReject::AxisMinProjection => "host_guest_axis_min_projection",
        GenmerHostGuestRegionReject::AxisMaxProjection => "host_guest_axis_max_projection",
        GenmerHostGuestRegionReject::AxisMinRadius => "host_guest_axis_min_radius",
        GenmerHostGuestRegionReject::AxisMaxRadius => "host_guest_axis_max_radius",
        GenmerHostGuestRegionReject::PlaneSide => "host_guest_plane_side",
    }
}

fn genmer_pair_distance_rejection_reason(reason: GenmerPairDistanceReject) -> &'static str {
    match reason {
        GenmerPairDistanceReject::Minimum => "pair_min_distance",
        GenmerPairDistanceReject::Maximum => "pair_max_distance",
        GenmerPairDistanceReject::Window => "pair_distance_window",
    }
}

fn genmer_pair_centroid_rejection_reason(reason: GenmerPairDistanceReject) -> &'static str {
    match reason {
        GenmerPairDistanceReject::Minimum => "pair_centroid_min_distance",
        GenmerPairDistanceReject::Maximum => "pair_centroid_max_distance",
        GenmerPairDistanceReject::Window => "pair_centroid_distance_window",
    }
}

pub fn genmer_options_with_placement_preset(options: &GenmerOptions) -> Result<GenmerOptions> {
    let mut effective = options.clone();
    let Some(preset) = effective.placement_preset else {
        return Ok(effective);
    };

    // Presets are intentionally a thin user-facing layer over the existing
    // geometric language. They fill only fields that are still unset, so a
    // task file can say "host-guest" for readability and still override the
    // radius, plane, or fixed-host details without fighting hidden behavior.
    match preset {
        GenmerPlacementPreset::Free => {}
        GenmerPlacementPreset::Cluster => {
            apply_genmer_spherical_placement_defaults(&mut effective, 0.0);
        }
        GenmerPlacementPreset::HostGuest => {
            ensure_genmer_default_fixed_host(&mut effective, preset)?;
            apply_genmer_spherical_placement_defaults(&mut effective, 2.0);
            let contact_max = (effective.box_size / 2.0).max(effective.min_distance);
            effective
                .host_guest_min_distance
                .get_or_insert(effective.min_distance);
            effective.host_guest_max_distance.get_or_insert(contact_max);
            effective
                .host_guest_centroid_max_distance
                .get_or_insert(contact_max);
        }
        GenmerPlacementPreset::Surface => {
            ensure_genmer_default_fixed_host(&mut effective, preset)?;
            apply_genmer_spherical_placement_defaults(&mut effective, 1.5);
            effective
                .host_guest_min_distance
                .get_or_insert(effective.min_distance);
            effective
                .host_guest_centroid_min_distance
                .get_or_insert(1.5);
            effective
                .host_guest_plane_normal
                .get_or_insert([0.0, 0.0, 1.0]);
            effective
                .host_guest_plane_side
                .get_or_insert(GenmerPlaneSide::Positive);
        }
    }
    Ok(effective)
}

fn apply_genmer_spherical_placement_defaults(options: &mut GenmerOptions, min_radius: f64) {
    options.placement_min_radius.get_or_insert(min_radius);
    let max_radius = (options.box_size / 2.0).max(min_radius);
    options.placement_max_radius.get_or_insert(max_radius);
}

fn ensure_genmer_default_fixed_host(
    options: &mut GenmerOptions,
    preset: GenmerPlacementPreset,
) -> Result<()> {
    if options.fixed_fragment.is_some() || !options.fixed_fragments.is_empty() {
        return Ok(());
    }
    if options.fragments.len() < 2 {
        return Err(SayukiError::new(format!(
            "genmer placement preset {} needs a fixed host; provide at least two fragments or set --fixed-fragment/--fixed-fragments explicitly",
            preset.as_str()
        )));
    }
    let first = &options.fragments[0];
    if first.copies != 1 {
        return Err(SayukiError::new(format!(
            "genmer placement preset {} uses fragment 1 as the default host, but fragment 1 has {} copies; set --fixed-fragment explicitly or make the host single-copy",
            preset.as_str(),
            first.copies
        )));
    }
    options.fixed_fragment = Some(1);
    Ok(())
}

fn genmer_region_diagnostics_label(diagnostics: &GenmerRegionDiagnostics) -> String {
    format!(
        "host_guest_distance_checked={},host_guest_distance_passed={},host_guest_distance_rejected={},host_guest_distance_min_rejected={},host_guest_distance_max_rejected={},host_guest_distance_window_rejected={},host_guest_centroid_checked={},host_guest_centroid_passed={},host_guest_centroid_rejected={},host_guest_centroid_min_rejected={},host_guest_centroid_max_rejected={},host_guest_centroid_window_rejected={},host_guest_centroid_region_rejected={},host_guest_region_requirement_rejected={},host_guest_region_checked={},host_guest_region_passed={},host_guest_region_rejected={},host_guest_region_axis_min_projection_rejected={},host_guest_region_axis_max_projection_rejected={},host_guest_region_axis_min_radius_rejected={},host_guest_region_axis_max_radius_rejected={},host_guest_region_plane_side_rejected={}",
        diagnostics.host_guest_distance_checked,
        diagnostics.host_guest_distance_passed,
        diagnostics.host_guest_distance_rejected(),
        diagnostics.host_guest_distance_min_rejected,
        diagnostics.host_guest_distance_max_rejected,
        diagnostics.host_guest_distance_window_rejected,
        diagnostics.host_guest_centroid_checked,
        diagnostics.host_guest_centroid_passed,
        diagnostics.host_guest_centroid_rejected(),
        diagnostics.host_guest_centroid_min_rejected,
        diagnostics.host_guest_centroid_max_rejected,
        diagnostics.host_guest_centroid_window_rejected,
        diagnostics.host_guest_centroid_region_rejected,
        diagnostics.host_guest_region_requirement_rejected,
        diagnostics.host_guest_region_checked,
        diagnostics.host_guest_region_passed,
        diagnostics.host_guest_region_rejected(),
        diagnostics.host_guest_region_axis_min_projection_rejected,
        diagnostics.host_guest_region_axis_max_projection_rejected,
        diagnostics.host_guest_region_axis_min_radius_rejected,
        diagnostics.host_guest_region_axis_max_radius_rejected,
        diagnostics.host_guest_region_plane_side_rejected
    )
}

fn genmer_rejection_diagnostics_label(diagnostics: &GenmerRejectionDiagnostics) -> String {
    format!(
        "pair_distance_rejected={},pair_distance_min_rejected={},pair_distance_max_rejected={},pair_distance_window_rejected={},pair_centroid_rejected={},pair_centroid_min_rejected={},pair_centroid_max_rejected={},pair_centroid_window_rejected={}",
        diagnostics.pair_distance_rejected(),
        diagnostics.pair_distance_min_rejected,
        diagnostics.pair_distance_max_rejected,
        diagnostics.pair_distance_window_rejected,
        diagnostics.pair_centroid_rejected(),
        diagnostics.pair_centroid_min_rejected,
        diagnostics.pair_centroid_max_rejected,
        diagnostics.pair_centroid_window_rejected
    )
}

fn genmer_attempt_stats_from_result(result: &GenmerResult) -> GenmerAttemptStats {
    GenmerAttemptStats {
        requested_count: result.requested_count,
        accepted_count: result.frame_count,
        attempts: result.attempts,
        rejected_collisions: result.rejected_collisions,
        rejected_distance_constraints: result.rejected_distance_constraints,
        rejected_quota_constraints: result.rejected_quota_constraints,
        rejected_pair_distance_constraints: result.rejected_pair_distance_constraints,
        rejected_pair_centroid_distance_constraints: result
            .rejected_pair_centroid_distance_constraints,
        rejected_geometry_duplicates: result.rejected_geometry_duplicates,
    }
}

pub(super) fn genmer_adaptive_attempt_hints(stats: GenmerAttemptStats) -> Vec<&'static str> {
    let mut hints = Vec::new();
    if stats.accepted_count < stats.requested_count {
        hints.push("increase --max-attempts or reduce --count");
    }

    let dominant = |count: usize| stats.attempts > 0 && count > 0 && count * 2 >= stats.attempts;
    if dominant(stats.rejected_collisions) {
        hints.push("increase --box-size or loosen --min-distance");
    }
    if dominant(stats.rejected_distance_constraints) {
        hints.push("loosen host/guest distance, centroid, axis, plane, or region constraints");
    }
    if dominant(stats.rejected_pair_distance_constraints) {
        hints.push("loosen pair nearest-distance min/max/window constraints");
    }
    if dominant(stats.rejected_pair_centroid_distance_constraints) {
        hints.push("loosen pair centroid min/max/window constraints");
    }
    if dominant(stats.rejected_quota_constraints) {
        hints.push("loosen --acceptance-quota or split quotas across more keys");
    }
    if dominant(stats.rejected_geometry_duplicates) {
        hints.push("loosen --dedup-thresh, change --dedup-mode, or use a different seed");
    }
    if hints.is_empty() {
        hints.push("no dominant rejection source detected");
    }
    hints
}

fn genmer_adaptive_attempt_hints_label(hints: &[&str]) -> String {
    hints.join("; ")
}

#[derive(Clone, Debug)]
struct LoadedGenmerFragment {
    path: PathBuf,
    copies: usize,
    frame: Frame,
    centroid: [f64; 3],
}

#[derive(Clone, Debug)]
pub(super) struct GenmerCandidate {
    pub(super) frame: Frame,
    pub(super) fragment_ids: Vec<usize>,
    pub(super) fragment_type_ids: Vec<usize>,
}

#[derive(Clone, Debug)]
struct GenmerFragmentInstance {
    fragment_id: usize,
    fragment_type_id: usize,
    label_id: usize,
    centroid: [f64; 3],
    atom_indices: Vec<usize>,
}

#[derive(Clone, Debug)]
struct GenmerSiteMatch {
    label_id: usize,
    center: [f64; 3],
}

#[derive(Clone, Copy, Debug)]
pub(super) struct GenmerAttemptStats {
    pub(super) requested_count: usize,
    pub(super) accepted_count: usize,
    pub(super) attempts: usize,
    pub(super) rejected_collisions: usize,
    pub(super) rejected_distance_constraints: usize,
    pub(super) rejected_quota_constraints: usize,
    pub(super) rejected_pair_distance_constraints: usize,
    pub(super) rejected_pair_centroid_distance_constraints: usize,
    pub(super) rejected_geometry_duplicates: usize,
}

fn genmer_fixed_fragments(options: &GenmerOptions) -> Vec<usize> {
    let mut fixed = Vec::new();
    if let Some(index) = options.fixed_fragment {
        fixed.push(index);
    }
    fixed.extend(options.fixed_fragments.iter().copied());
    fixed.sort_unstable();
    fixed.dedup();
    fixed
}

fn genmer_fixed_fragment_label(fixed_fragments: &[usize]) -> String {
    if fixed_fragments.is_empty() {
        "off".to_string()
    } else {
        fixed_fragments
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn normalize_genmer_fragment_selector(values: &[usize]) -> Vec<usize> {
    let mut normalized = values.to_vec();
    normalized.sort_unstable();
    normalized.dedup();
    normalized
}

fn genmer_fixed_fragment_primary(fixed_fragments: &[usize]) -> Option<usize> {
    (fixed_fragments.len() == 1).then(|| fixed_fragments[0])
}

fn genmer_host_guest_constraints_active(options: &GenmerOptions) -> bool {
    options.host_guest_min_distance.is_some()
        || options.host_guest_max_distance.is_some()
        || !options.host_guest_distance_windows.is_empty()
}

fn genmer_host_guest_centroid_constraints_active(options: &GenmerOptions) -> bool {
    options.host_guest_centroid_min_distance.is_some()
        || options.host_guest_centroid_max_distance.is_some()
        || !options.host_guest_centroid_distance_windows.is_empty()
        || !options.host_guest_regions.is_empty()
        || !options.host_guest_region_requirements.is_empty()
}

fn genmer_host_guest_region_constraints_active(options: &GenmerOptions) -> bool {
    options.host_guest_axis.is_some()
        || options.host_guest_axis_min_projection.is_some()
        || options.host_guest_axis_max_projection.is_some()
        || options.host_guest_axis_min_radius.is_some()
        || options.host_guest_axis_max_radius.is_some()
        || options.host_guest_plane_normal.is_some()
        || options.host_guest_plane_side.is_some()
}

fn genmer_host_guest_any_constraints_active(options: &GenmerOptions) -> bool {
    genmer_host_guest_constraints_active(options)
        || genmer_host_guest_centroid_constraints_active(options)
        || genmer_host_guest_region_constraints_active(options)
}

fn genmer_host_guest_host_fragments(
    options: &GenmerOptions,
    fixed_fragments: &[usize],
) -> Vec<usize> {
    let selected = normalize_genmer_fragment_selector(&options.host_guest_host_fragments);
    if selected.is_empty() {
        fixed_fragments.to_vec()
    } else {
        selected
    }
}

fn genmer_host_guest_guest_fragments(
    options: &GenmerOptions,
    fixed_fragments: &[usize],
) -> Vec<usize> {
    let selected = normalize_genmer_fragment_selector(&options.host_guest_guest_fragments);
    if selected.is_empty() {
        (1..=options.fragments.len())
            .filter(|index| !fixed_fragments.contains(index))
            .collect()
    } else {
        selected
    }
}

fn validate_genmer_options(options: &GenmerOptions) -> Result<()> {
    if options.fragments.is_empty() {
        return Err(SayukiError::new(
            "generate genmer requires at least one --fragment <XYZ>",
        ));
    }
    if options.count == 0 {
        return Err(SayukiError::new("--count must be greater than zero"));
    }
    if !options.box_size.is_finite() || options.box_size <= 0.0 {
        return Err(SayukiError::new("--box-size must be greater than zero"));
    }
    if !options.min_distance.is_finite() || options.min_distance < 0.0 {
        return Err(SayukiError::new(
            "--min-distance must be a non-negative number",
        ));
    }
    if let Some(threshold) = options.dedup_threshold {
        if !threshold.is_finite() || threshold < 0.0 {
            return Err(SayukiError::new(
                "--dedup-thresh must be a non-negative number",
            ));
        }
    }
    if let Some(quantize) = options.dedup_quantize {
        if !quantize.is_finite() || quantize <= 0.0 {
            return Err(SayukiError::new(
                "--dedup-quantize must be a positive finite number",
            ));
        }
    }
    let mut seen_fragment_labels = HashMap::<usize, &str>::new();
    for label in &options.fragment_labels {
        if label.fragment >= options.fragments.len() {
            return Err(SayukiError::new(format!(
                "--fragment-label index {} is outside the fragment list",
                label.fragment + 1
            )));
        }
        if let Some(existing) = seen_fragment_labels.insert(label.fragment, &label.label) {
            if existing != label.label {
                return Err(SayukiError::new(format!(
                    "--fragment-label sets fragment {} to both {} and {}",
                    label.fragment + 1,
                    existing,
                    label.label
                )));
            }
        }
    }
    let mut seen_region_labels = HashMap::<usize, &str>::new();
    for label in &options.host_guest_region_labels {
        if label.region >= options.host_guest_regions.len() {
            return Err(SayukiError::new(format!(
                "--host-guest-region-label index {} is outside the host/guest region list",
                label.region + 1
            )));
        }
        if let Some(existing) = seen_region_labels.insert(label.region, &label.label) {
            if existing != label.label {
                return Err(SayukiError::new(format!(
                    "--host-guest-region-label sets region {} to both {} and {}",
                    label.region + 1,
                    existing,
                    label.label
                )));
            }
        }
    }
    let mut seen_quota_keys = HashSet::<&str>::new();
    for quota in &options.acceptance_quotas {
        if !seen_quota_keys.insert(&quota.key) {
            return Err(SayukiError::new(format!(
                "--acceptance-quota sets duplicate key {}",
                quota.key
            )));
        }
        if quota.key == "all" && quota.limit < options.count {
            return Err(SayukiError::new(format!(
                "--acceptance-quota all={} is smaller than requested --count {}",
                quota.limit, options.count
            )));
        }
    }
    if let Some(radius) = options.placement_min_radius {
        if !radius.is_finite() || radius < 0.0 {
            return Err(SayukiError::new(
                "--min-radius must be a non-negative number",
            ));
        }
    }
    if let Some(radius) = options.placement_max_radius {
        if !radius.is_finite() || radius < 0.0 {
            return Err(SayukiError::new(
                "--max-radius must be a non-negative number",
            ));
        }
    }
    if options.placement_min_radius.is_some() || options.placement_max_radius.is_some() {
        let min_radius = options.placement_min_radius.unwrap_or(0.0);
        let max_radius = options
            .placement_max_radius
            .unwrap_or(options.box_size / 2.0);
        if min_radius > max_radius {
            return Err(SayukiError::new(
                "--min-radius must be less than or equal to --max-radius",
            ));
        }
    }
    if let Some(center) = options.placement_center {
        if center.iter().any(|value| !value.is_finite()) {
            return Err(SayukiError::new(
                "--placement-center coordinates must be finite numbers",
            ));
        }
    }
    for center in &options.host_guest_centers {
        if center.iter().any(|value| !value.is_finite()) {
            return Err(SayukiError::new(
                "--host-guest-center coordinates must be finite numbers",
            ));
        }
    }
    for region in &options.host_guest_regions {
        if region.center.iter().any(|value| !value.is_finite()) {
            return Err(SayukiError::new(
                "--host-guest-region center coordinates must be finite numbers",
            ));
        }
        GenmerDistanceWindow::new(region.window.min_distance, region.window.max_distance)?;
    }
    if let Some(axis) = options.host_guest_axis {
        validate_nonzero_vector(axis, "--host-guest-axis")?;
    }
    if let Some(normal) = options.host_guest_plane_normal {
        validate_nonzero_vector(normal, "--host-guest-plane-normal")?;
    }
    if options.host_guest_axis.is_none()
        && (options.host_guest_axis_min_projection.is_some()
            || options.host_guest_axis_max_projection.is_some()
            || options.host_guest_axis_min_radius.is_some()
            || options.host_guest_axis_max_radius.is_some())
    {
        return Err(SayukiError::new(
            "--host-guest-axis projection/radius bounds require --host-guest-axis",
        ));
    }
    if options.host_guest_plane_side.is_some() && options.host_guest_plane_normal.is_none() {
        return Err(SayukiError::new(
            "--host-guest-plane-side requires --host-guest-plane-normal",
        ));
    }
    validate_optional_finite(
        options.host_guest_axis_min_projection,
        "--host-guest-axis-min-projection",
    )?;
    validate_optional_finite(
        options.host_guest_axis_max_projection,
        "--host-guest-axis-max-projection",
    )?;
    validate_optional_nonnegative(
        options.host_guest_axis_min_radius,
        "--host-guest-axis-min-radius",
    )?;
    validate_optional_nonnegative(
        options.host_guest_axis_max_radius,
        "--host-guest-axis-max-radius",
    )?;
    if let (Some(minimum), Some(maximum)) = (
        options.host_guest_axis_min_projection,
        options.host_guest_axis_max_projection,
    ) {
        if minimum > maximum {
            return Err(SayukiError::new(
                "--host-guest-axis-min-projection must be less than or equal to --host-guest-axis-max-projection",
            ));
        }
    }
    if let (Some(minimum), Some(maximum)) = (
        options.host_guest_axis_min_radius,
        options.host_guest_axis_max_radius,
    ) {
        if minimum > maximum {
            return Err(SayukiError::new(
                "--host-guest-axis-min-radius must be less than or equal to --host-guest-axis-max-radius",
            ));
        }
    }
    if let Some(distance) = options.host_guest_min_distance {
        if !distance.is_finite() || distance < 0.0 {
            return Err(SayukiError::new(
                "--host-guest-min-distance must be a non-negative number",
            ));
        }
    }
    if let Some(distance) = options.host_guest_max_distance {
        if !distance.is_finite() || distance < 0.0 {
            return Err(SayukiError::new(
                "--host-guest-max-distance must be a non-negative number",
            ));
        }
    }
    if let Some(distance) = options.host_guest_centroid_min_distance {
        if !distance.is_finite() || distance < 0.0 {
            return Err(SayukiError::new(
                "--host-guest-centroid-min-distance must be a non-negative number",
            ));
        }
    }
    if let Some(distance) = options.host_guest_centroid_max_distance {
        if !distance.is_finite() || distance < 0.0 {
            return Err(SayukiError::new(
                "--host-guest-centroid-max-distance must be a non-negative number",
            ));
        }
    }
    let fixed_fragments = genmer_fixed_fragments(options);
    for fixed_fragment in &fixed_fragments {
        if *fixed_fragment == 0 || *fixed_fragment > options.fragments.len() {
            return Err(SayukiError::new(format!(
                "--fixed-fragment values must be 1-based fragment indices between 1 and {}",
                options.fragments.len()
            )));
        }
        let fragment = &options.fragments[*fixed_fragment - 1];
        if fragment.copies != 1 {
            return Err(SayukiError::new(format!(
                "--fixed-fragment {} requires that fragment to have exactly one copy, got {}",
                fixed_fragment, fragment.copies
            )));
        }
    }
    validate_genmer_fragment_selector(
        &options.host_guest_host_fragments,
        &options.fragments,
        "--host-guest-hosts",
    )?;
    validate_genmer_fragment_selector(
        &options.host_guest_guest_fragments,
        &options.fragments,
        "--host-guest-guests",
    )?;
    for host_fragment in normalize_genmer_fragment_selector(&options.host_guest_host_fragments) {
        if !fixed_fragments.contains(&host_fragment) {
            return Err(SayukiError::new(format!(
                "--host-guest-hosts value {} must also be listed as a fixed fragment",
                host_fragment
            )));
        }
    }
    for guest_fragment in normalize_genmer_fragment_selector(&options.host_guest_guest_fragments) {
        if fixed_fragments.contains(&guest_fragment) {
            return Err(SayukiError::new(format!(
                "--host-guest-guests value {} must be a non-fixed fragment type",
                guest_fragment
            )));
        }
    }
    if genmer_host_guest_constraints_active(options) && fixed_fragments.is_empty() {
        return Err(SayukiError::new(
            "--host-guest distance bounds require --fixed-fragment or --fixed-fragments",
        ));
    }
    if genmer_host_guest_centroid_constraints_active(options)
        && fixed_fragments.is_empty()
        && options.host_guest_centers.is_empty()
        && options.host_guest_regions.is_empty()
    {
        return Err(SayukiError::new(
            "--host-guest centroid distance bounds require fixed host fragments, --host-guest-center, or --host-guest-region",
        ));
    }
    validate_genmer_region_requirements(options)?;
    if genmer_host_guest_region_constraints_active(options)
        && fixed_fragments.is_empty()
        && options.host_guest_centers.is_empty()
        && options.host_guest_regions.is_empty()
    {
        return Err(SayukiError::new(
            "--host-guest axis/plane region bounds require fixed host fragments, --host-guest-center, or --host-guest-region",
        ));
    }
    if genmer_host_guest_any_constraints_active(options) {
        let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
        let has_guest_copy = guest_fragments
            .iter()
            .any(|fragment| options.fragments[*fragment - 1].copies > 0);
        if !has_guest_copy {
            return Err(SayukiError::new(
                "--host-guest distance bounds require at least one non-fixed fragment copy",
            ));
        }
    }
    if let (Some(min_distance), Some(max_distance)) = (
        options.host_guest_min_distance,
        options.host_guest_max_distance,
    ) {
        if min_distance > max_distance {
            return Err(SayukiError::new(
                "--host-guest-min-distance must be less than or equal to --host-guest-max-distance",
            ));
        }
    }
    if let (Some(min_distance), Some(max_distance)) = (
        options.host_guest_centroid_min_distance,
        options.host_guest_centroid_max_distance,
    ) {
        if min_distance > max_distance {
            return Err(SayukiError::new(
                "--host-guest-centroid-min-distance must be less than or equal to --host-guest-centroid-max-distance",
            ));
        }
    }
    validate_genmer_pair_distances(
        &options.pair_min_distances,
        &options.fragments,
        "--pair-min-distance",
    )?;
    validate_genmer_pair_distances(
        &options.pair_max_distances,
        &options.fragments,
        "--pair-max-distance",
    )?;
    validate_genmer_pair_distances(
        &options.pair_centroid_min_distances,
        &options.fragments,
        "--pair-centroid-min-distance",
    )?;
    validate_genmer_pair_distances(
        &options.pair_centroid_max_distances,
        &options.fragments,
        "--pair-centroid-max-distance",
    )?;
    validate_genmer_pair_distance_windows(
        &options.pair_distance_windows,
        &options.fragments,
        "--pair-distance-window",
    )?;
    validate_genmer_pair_distance_windows(
        &options.pair_centroid_distance_windows,
        &options.fragments,
        "--pair-centroid-window",
    )?;
    for min_rule in &options.pair_min_distances {
        for max_rule in &options.pair_max_distances {
            if min_rule.fragment_pair() == max_rule.fragment_pair()
                && min_rule.distance > max_rule.distance
            {
                return Err(SayukiError::new(format!(
                    "{} minimum distance {:.6} exceeds maximum distance {:.6}",
                    min_rule.one_based_label(),
                    min_rule.distance,
                    max_rule.distance
                )));
            }
        }
    }
    for min_rule in &options.pair_centroid_min_distances {
        for max_rule in &options.pair_centroid_max_distances {
            if min_rule.fragment_pair() == max_rule.fragment_pair()
                && min_rule.distance > max_rule.distance
            {
                return Err(SayukiError::new(format!(
                    "{} centroid minimum distance {:.6} exceeds maximum distance {:.6}",
                    min_rule.one_based_label(),
                    min_rule.distance,
                    max_rule.distance
                )));
            }
        }
    }
    if let Some(max_attempts) = options.max_attempts {
        if max_attempts < options.count {
            return Err(SayukiError::new(
                "--max-attempts must be at least as large as --count",
            ));
        }
    }
    for fragment in &options.fragments {
        if fragment.copies == 0 {
            return Err(SayukiError::new(format!(
                "fragment {} has zero copies",
                fragment.path.display()
            )));
        }
    }
    Ok(())
}

fn validate_genmer_pair_distances(
    rules: &[GenmerPairDistance],
    fragments: &[GenmerFragment],
    label: &str,
) -> Result<()> {
    for rule in rules {
        let fragment_count = fragments.len();
        for index in rule.fragment_pair() {
            if index >= fragment_count {
                return Err(SayukiError::new(format!(
                    "{} references fragment {}, but only {} fragment type(s) were provided",
                    label,
                    index + 1,
                    fragment_count
                )));
            }
        }
        let [left, right] = rule.fragment_pair();
        if left == right && fragments[left].copies < 2 {
            return Err(SayukiError::new(format!(
                "{} {} requires fragment {} to have at least two copies",
                label,
                rule.one_based_label(),
                left + 1
            )));
        }
    }
    Ok(())
}

fn validate_genmer_region_requirements(options: &GenmerOptions) -> Result<()> {
    if options.host_guest_region_requirements.is_empty() {
        return Ok(());
    }
    if options.host_guest_regions.is_empty() {
        return Err(SayukiError::new(
            "--host-guest-region-requirement requires at least one --host-guest-region",
        ));
    }

    let region_label_names = genmer_region_label_names(options);
    let known_labels = region_label_names
        .iter()
        .filter_map(|label| label.as_deref())
        .collect::<HashSet<_>>();
    for requirement in &options.host_guest_region_requirements {
        if requirement.key == "all" {
            continue;
        }
        if let Some(region) = requirement.key.strip_prefix("region:") {
            if let Ok(index) = region.parse::<usize>() {
                if index == 0 || index > options.host_guest_regions.len() {
                    return Err(SayukiError::new(format!(
                        "--host-guest-region-requirement references region {}, but only {} region(s) were provided",
                        index,
                        options.host_guest_regions.len()
                    )));
                }
            } else if !known_labels.contains(region) {
                return Err(SayukiError::new(format!(
                    "--host-guest-region-requirement references unknown region label {}",
                    region
                )));
            }
            continue;
        }
        if let Some(label) = requirement.key.strip_prefix("site:") {
            if !known_labels.contains(label) {
                return Err(SayukiError::new(format!(
                    "--host-guest-region-requirement references unknown site label {}",
                    label
                )));
            }
            continue;
        }
        return Err(SayukiError::new(format!(
            "--host-guest-region-requirement key must be all, region:<index|label>, or site:<label>, got {}",
            requirement.key
        )));
    }
    Ok(())
}

fn validate_nonzero_vector(vector: [f64; 3], label: &str) -> Result<()> {
    if vector.iter().any(|value| !value.is_finite()) {
        return Err(SayukiError::new(format!(
            "{} coordinates must be finite numbers",
            label
        )));
    }
    if norm(vector) <= f64::EPSILON {
        return Err(SayukiError::new(format!(
            "{} must be a non-zero vector",
            label
        )));
    }
    Ok(())
}

fn validate_optional_finite(value: Option<f64>, label: &str) -> Result<()> {
    if value.is_some_and(|item| !item.is_finite()) {
        return Err(SayukiError::new(format!(
            "{} must be a finite number",
            label
        )));
    }
    Ok(())
}

fn validate_optional_nonnegative(value: Option<f64>, label: &str) -> Result<()> {
    if value.is_some_and(|item| !item.is_finite() || item < 0.0) {
        return Err(SayukiError::new(format!(
            "{} must be a non-negative number",
            label
        )));
    }
    Ok(())
}

fn validate_genmer_fragment_selector(
    fragments: &[usize],
    available_fragments: &[GenmerFragment],
    label: &str,
) -> Result<()> {
    let fragment_count = available_fragments.len();
    for fragment in fragments {
        if *fragment == 0 || *fragment > fragment_count {
            return Err(SayukiError::new(format!(
                "{} values must be 1-based fragment indices between 1 and {}",
                label, fragment_count
            )));
        }
    }
    Ok(())
}

fn validate_genmer_pair_distance_windows(
    rules: &[GenmerPairDistanceWindow],
    fragments: &[GenmerFragment],
    label: &str,
) -> Result<()> {
    for rule in rules {
        let fragment_count = fragments.len();
        for index in rule.fragment_pair() {
            if index >= fragment_count {
                return Err(SayukiError::new(format!(
                    "{} references fragment {}, but only {} fragment type(s) were provided",
                    label,
                    index + 1,
                    fragment_count
                )));
            }
        }
        let [left, right] = rule.fragment_pair();
        if left == right && fragments[left].copies < 2 {
            return Err(SayukiError::new(format!(
                "{} {} requires fragment {} to have at least two copies",
                label,
                rule.one_based_label(),
                left + 1
            )));
        }
    }
    Ok(())
}

fn load_genmer_fragments(
    options: &GenmerOptions,
    files: &dyn GeneratorFiles,
) -> Result<Vec<LoadedGenmerFragment>> {
    let mut loaded = Vec::new();
    for fragment in &options.fragments {
        let frames = files.read_frames(&fragment.path)?;
        if frames.len() != 1 {
            return Err(SayukiError::new(format!(
                "generate genmer expects fragment {} to contain exactly one frame, got {}",
                fragment.path.display(),
                frames.len()
            )));
        }
        let frame = frames.into_iter().next().unwrap();
        if frame.atoms.is_empty() {
            return Err(SayukiError::new(format!(
                "generate genmer fragment {} contains no atoms",
                fragment.path.display()
            )));
        }
        loaded.push(LoadedGenmerFragment {
            path: fragment.path.clone(),
            copies: fragment.copies,
            centroid: frame_centroid(&frame),
            frame,
        });
    }
    Ok(loaded)
}

/// An assembly holds every copy of every fragment, so its size is the copies
/// times the fragments' atoms. One larger than an XYZ frame may hold is refused
/// before any is built: its output could not be read back, and building it would
/// only run out of memory, which a page sending `copies` of 2^64 - 1 did.
fn check_genmer_assembly_size(fragments: &[LoadedGenmerFragment]) -> Result<()> {
    let atoms = fragments.iter().try_fold(0usize, |total, fragment| {
        fragment
            .copies
            .checked_mul(fragment.frame.atoms.len())
            .and_then(|atoms| total.checked_add(atoms))
    });
    match atoms {
        Some(atoms) if atoms <= MAX_XYZ_ATOMS_PER_FRAME => Ok(()),
        _ => Err(SayukiError::new(format!(
            "the fragments' copies make an assembly of more than {MAX_XYZ_ATOMS_PER_FRAME} atoms, more than one XYZ frame may hold; lower --copies"
        ))),
    }
}

fn assemble_genmer_frame(
    fragments: &[LoadedGenmerFragment],
    options: &GenmerOptions,
    rng: &mut DeterministicRng,
) -> GenmerCandidate {
    let mut atoms = Vec::new();
    let mut fragment_ids = Vec::new();
    let mut fragment_type_ids = Vec::new();
    let mut fragment_instance = 0usize;
    let half_box = options.box_size / 2.0;
    let fixed_fragments = genmer_fixed_fragments(options);
    let placement_origin = options.placement_center.unwrap_or_else(|| {
        genmer_fixed_fragments_centroid(fragments, &fixed_fragments).unwrap_or([0.0, 0.0, 0.0])
    });
    for (fragment_type_index, fragment) in fragments.iter().enumerate() {
        for _ in 0..fragment.copies {
            fragment_instance += 1;
            if fixed_fragments.contains(&(fragment_type_index + 1)) {
                for atom in &fragment.frame.atoms {
                    atoms.push(atom.clone());
                    fragment_ids.push(fragment_instance);
                    fragment_type_ids.push(fragment_type_index + 1);
                }
                continue;
            }
            let rotation = uniform_rotation(rng);
            let translation = genmer_fragment_translation(placement_origin, half_box, options, rng);
            for atom in &fragment.frame.atoms {
                atoms.push(transform_fragment_atom(
                    atom,
                    fragment.centroid,
                    &rotation,
                    translation,
                ));
                fragment_ids.push(fragment_instance);
                fragment_type_ids.push(fragment_type_index + 1);
            }
        }
    }
    GenmerCandidate {
        frame: Frame {
            atoms,
            comment: String::new(),
            source_index: 0,
            energy_hartree: None,
            energy_key: None,
            charge: genmer_charge(fragments),
            multiplicity: genmer_multiplicity(fragments),
            metadata: HashMap::new(),
        },
        fragment_ids,
        fragment_type_ids,
    }
}

fn genmer_fixed_fragments_centroid(
    fragments: &[LoadedGenmerFragment],
    fixed_fragments: &[usize],
) -> Option<[f64; 3]> {
    let mut sum = [0.0, 0.0, 0.0];
    let mut count = 0usize;
    for fixed_fragment in fixed_fragments {
        let fragment = fragments.get(*fixed_fragment - 1)?;
        for atom in &fragment.frame.atoms {
            sum[0] += atom.x;
            sum[1] += atom.y;
            sum[2] += atom.z;
            count += 1;
        }
    }
    (count > 0).then(|| {
        let count = count as f64;
        [sum[0] / count, sum[1] / count, sum[2] / count]
    })
}

fn transform_fragment_atom(
    atom: &Atom,
    centroid: [f64; 3],
    rotation: &[[f64; 3]; 3],
    translation: [f64; 3],
) -> Atom {
    let point = [
        atom.x - centroid[0],
        atom.y - centroid[1],
        atom.z - centroid[2],
    ];
    let rotated = rotation.map(|row| row[0] * point[0] + row[1] * point[1] + row[2] * point[2]);
    Atom {
        symbol: atom.symbol.clone(),
        x: rotated[0] + translation[0],
        y: rotated[1] + translation[1],
        z: rotated[2] + translation[2],
        extra: atom.extra.clone(),
    }
}

fn genmer_fragment_translation(
    origin: [f64; 3],
    half_box: f64,
    options: &GenmerOptions,
    rng: &mut DeterministicRng,
) -> [f64; 3] {
    if options.placement_min_radius.is_some() || options.placement_max_radius.is_some() {
        let min_radius = options.placement_min_radius.unwrap_or(0.0);
        let max_radius = options.placement_max_radius.unwrap_or(half_box);
        random_shell_point(origin, min_radius, max_radius, rng)
    } else {
        [
            origin[0] + rng.next_range(-half_box, half_box),
            origin[1] + rng.next_range(-half_box, half_box),
            origin[2] + rng.next_range(-half_box, half_box),
        ]
    }
}

fn random_shell_point(
    origin: [f64; 3],
    min_radius: f64,
    max_radius: f64,
    rng: &mut DeterministicRng,
) -> [f64; 3] {
    let radius = if (max_radius - min_radius).abs() <= f64::EPSILON {
        min_radius
    } else {
        let min_cubed = min_radius.powi(3);
        let max_cubed = max_radius.powi(3);
        rng.next_range(min_cubed, max_cubed).cbrt()
    };
    let z = rng.next_range(-1.0, 1.0);
    let phi = rng.next_f64() * std::f64::consts::TAU;
    let radial_xy = (1.0 - z * z).max(0.0).sqrt();
    [
        origin[0] + radius * radial_xy * phi.cos(),
        origin[1] + radius * radial_xy * phi.sin(),
        origin[2] + radius * z,
    ]
}

// A rotation drawn uniformly from SO(3) (issue #30). Three angles drawn uniformly
// are not uniform over orientations: they favour some axes, and which ones depends
// on how the fragment was drawn. A unit quaternion from three uniform numbers by
// Shoemake's method ("Uniform random rotations", Graphics Gems III, 1992) is. It
// takes three draws, as the angles did, so the draws after it are unchanged.
fn uniform_rotation(rng: &mut DeterministicRng) -> [[f64; 3]; 3] {
    let (u1, u2, u3) = (rng.next_f64(), rng.next_f64(), rng.next_f64());
    let (a, b) = ((1.0 - u1).sqrt(), u1.sqrt());
    let (sin2, cos2) = (std::f64::consts::TAU * u2).sin_cos();
    let (sin3, cos3) = (std::f64::consts::TAU * u3).sin_cos();
    let (x, y, z, w) = (a * sin2, a * cos2, b * sin3, b * cos3);
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

fn frame_centroid(frame: &Frame) -> [f64; 3] {
    let mut sum = [0.0, 0.0, 0.0];
    for atom in &frame.atoms {
        sum[0] += atom.x;
        sum[1] += atom.y;
        sum[2] += atom.z;
    }
    let count = frame.atoms.len() as f64;
    [sum[0] / count, sum[1] / count, sum[2] / count]
}

fn has_genmer_collision(fragment_ids: &[usize], frame: &Frame, min_distance: f64) -> bool {
    if min_distance <= 0.0 {
        return false;
    }
    for left in 0..frame.atoms.len() {
        for right in (left + 1)..frame.atoms.len() {
            if fragment_ids[left] == fragment_ids[right] {
                continue;
            }
            if distance(&frame.atoms[left], &frame.atoms[right]) < min_distance {
                return true;
            }
        }
    }
    false
}

fn genmer_host_guest_distance_reject(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Option<GenmerHostGuestDistanceReject> {
    let fixed_fragments = genmer_fixed_fragments(options);
    if fixed_fragments.is_empty() {
        return None;
    }
    if !genmer_host_guest_constraints_active(options) {
        return None;
    }
    let host_fragments = genmer_host_guest_host_fragments(options, &fixed_fragments);
    let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);

    let mut nearest_by_guest = HashMap::<usize, f64>::new();
    for host_idx in 0..candidate.frame.atoms.len() {
        if !host_fragments.contains(&candidate.fragment_type_ids[host_idx]) {
            continue;
        }
        for guest_idx in 0..candidate.frame.atoms.len() {
            if !guest_fragments.contains(&candidate.fragment_type_ids[guest_idx]) {
                continue;
            }
            let guest_fragment = candidate.fragment_ids[guest_idx];
            let distance = distance(
                &candidate.frame.atoms[host_idx],
                &candidate.frame.atoms[guest_idx],
            );
            nearest_by_guest
                .entry(guest_fragment)
                .and_modify(|nearest| *nearest = nearest.min(distance))
                .or_insert(distance);
        }
    }

    let nearest = nearest_by_guest.values().copied().collect::<Vec<_>>();
    if options
        .host_guest_min_distance
        .is_some_and(|minimum| nearest.iter().any(|distance| *distance < minimum))
    {
        return Some(GenmerHostGuestDistanceReject::Minimum);
    }
    if options
        .host_guest_max_distance
        .is_some_and(|maximum| nearest.iter().any(|distance| *distance > maximum))
    {
        return Some(GenmerHostGuestDistanceReject::Maximum);
    }
    if !options.host_guest_distance_windows.is_empty()
        && nearest.iter().any(|distance| {
            !options
                .host_guest_distance_windows
                .iter()
                .any(|window| window.contains(*distance))
        })
    {
        return Some(GenmerHostGuestDistanceReject::Window);
    }
    None
}

fn genmer_host_guest_centroid_distance_reject(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Option<GenmerHostGuestDistanceReject> {
    let fixed_fragments = genmer_fixed_fragments(options);
    if fixed_fragments.is_empty()
        && options.host_guest_centers.is_empty()
        && options.host_guest_regions.is_empty()
    {
        return None;
    }
    if !genmer_host_guest_centroid_constraints_active(options) {
        return None;
    }
    let host_fragments = genmer_host_guest_host_fragments(options, &fixed_fragments);
    let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
    let centroids = genmer_fragment_centroids(candidate);
    let centers = genmer_host_guest_region_centers(&centroids, &host_fragments, options);
    if centers.is_empty() {
        return None;
    }

    let guest_centroids = centroids
        .iter()
        .filter(|(_, fragment_type_id, _)| guest_fragments.contains(fragment_type_id))
        .map(|(_, _, guest_centroid)| *guest_centroid)
        .collect::<Vec<_>>();
    let nearest = guest_centroids
        .iter()
        .map(|guest_centroid| {
            centers
                .iter()
                .map(|center| point_distance(*center, *guest_centroid))
                .fold(f64::INFINITY, f64::min)
        })
        .collect::<Vec<_>>();
    if options
        .host_guest_centroid_min_distance
        .is_some_and(|minimum| nearest.iter().any(|distance| *distance < minimum))
    {
        return Some(GenmerHostGuestDistanceReject::Minimum);
    }
    if options
        .host_guest_centroid_max_distance
        .is_some_and(|maximum| nearest.iter().any(|distance| *distance > maximum))
    {
        return Some(GenmerHostGuestDistanceReject::Maximum);
    }
    if !options.host_guest_centroid_distance_windows.is_empty()
        && nearest.iter().any(|distance| {
            !options
                .host_guest_centroid_distance_windows
                .iter()
                .any(|window| window.contains(*distance))
        })
    {
        return Some(GenmerHostGuestDistanceReject::Window);
    }
    if !options.host_guest_regions.is_empty()
        && guest_centroids.iter().any(|guest_centroid| {
            !options
                .host_guest_regions
                .iter()
                .any(|region| region.contains(*guest_centroid))
        })
    {
        return Some(GenmerHostGuestDistanceReject::RegionWindow);
    }
    if violates_genmer_region_requirements(candidate, options) {
        return Some(GenmerHostGuestDistanceReject::RegionRequirement);
    }
    None
}

fn genmer_host_guest_region_reject(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Option<GenmerHostGuestRegionReject> {
    if !genmer_host_guest_region_constraints_active(options) {
        return None;
    }
    let fixed_fragments = genmer_fixed_fragments(options);
    if fixed_fragments.is_empty()
        && options.host_guest_centers.is_empty()
        && options.host_guest_regions.is_empty()
    {
        return None;
    }
    let host_fragments = genmer_host_guest_host_fragments(options, &fixed_fragments);
    let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
    let centroids = genmer_fragment_centroids(candidate);
    let centers = genmer_host_guest_region_centers(&centroids, &host_fragments, options);
    if centers.is_empty() {
        return None;
    }

    for (_, _, guest_centroid) in centroids
        .iter()
        .filter(|(_, fragment_type_id, _)| guest_fragments.contains(fragment_type_id))
    {
        let mut first_reject = None;
        let mut matched = false;
        for center in &centers {
            match genmer_guest_centroid_axis_plane_region_reject(*center, *guest_centroid, options)
            {
                Some(reason) => {
                    if first_reject.is_none() {
                        first_reject = Some(reason);
                    }
                }
                None => {
                    matched = true;
                    break;
                }
            }
        }
        if !matched {
            return first_reject;
        }
    }
    None
}

fn genmer_host_guest_region_centers(
    centroids: &[(usize, usize, [f64; 3])],
    host_fragments: &[usize],
    options: &GenmerOptions,
) -> Vec<[f64; 3]> {
    let mut centers = centroids
        .iter()
        .filter(|(_, fragment_type_id, _)| host_fragments.contains(fragment_type_id))
        .map(|(_, _, centroid)| *centroid)
        .collect::<Vec<_>>();
    centers.extend(options.host_guest_centers.iter().copied());
    centers.extend(
        options
            .host_guest_regions
            .iter()
            .map(|region| region.center),
    );
    centers
}

fn genmer_guest_centroid_axis_plane_region_reject(
    center: [f64; 3],
    guest_centroid: [f64; 3],
    options: &GenmerOptions,
) -> Option<GenmerHostGuestRegionReject> {
    let delta = [
        guest_centroid[0] - center[0],
        guest_centroid[1] - center[1],
        guest_centroid[2] - center[2],
    ];
    if let Some(axis) = options.host_guest_axis {
        let axis = normalize_vector(axis);
        let projection = dot(delta, axis);
        let radial_vector = [
            delta[0] - projection * axis[0],
            delta[1] - projection * axis[1],
            delta[2] - projection * axis[2],
        ];
        let radius = norm(radial_vector);
        if options
            .host_guest_axis_min_projection
            .is_some_and(|minimum| projection < minimum)
        {
            return Some(GenmerHostGuestRegionReject::AxisMinProjection);
        }
        if options
            .host_guest_axis_max_projection
            .is_some_and(|maximum| projection > maximum)
        {
            return Some(GenmerHostGuestRegionReject::AxisMaxProjection);
        }
        if options
            .host_guest_axis_min_radius
            .is_some_and(|minimum| radius < minimum)
        {
            return Some(GenmerHostGuestRegionReject::AxisMinRadius);
        }
        if options
            .host_guest_axis_max_radius
            .is_some_and(|maximum| radius > maximum)
        {
            return Some(GenmerHostGuestRegionReject::AxisMaxRadius);
        }
    }
    if let Some(normal) = options.host_guest_plane_normal {
        let normal = normalize_vector(normal);
        let projection = dot(delta, normal);
        let side = options
            .host_guest_plane_side
            .unwrap_or(GenmerPlaneSide::Positive);
        match side {
            GenmerPlaneSide::Positive if projection < 0.0 => {
                return Some(GenmerHostGuestRegionReject::PlaneSide);
            }
            GenmerPlaneSide::Negative if projection > 0.0 => {
                return Some(GenmerHostGuestRegionReject::PlaneSide);
            }
            _ => {}
        }
    }
    None
}

fn genmer_pair_distance_reject(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Option<GenmerPairDistanceReject> {
    if options.pair_min_distances.iter().any(|rule| {
        genmer_pair_nearest_distances(candidate, rule.fragment_pair())
            .into_iter()
            .any(|nearest| nearest < rule.distance)
    }) {
        return Some(GenmerPairDistanceReject::Minimum);
    }
    if options.pair_max_distances.iter().any(|rule| {
        genmer_pair_nearest_distances(candidate, rule.fragment_pair())
            .into_iter()
            .any(|nearest| nearest > rule.distance)
    }) {
        return Some(GenmerPairDistanceReject::Maximum);
    }
    if violates_genmer_pair_distance_windows(candidate, &options.pair_distance_windows) {
        return Some(GenmerPairDistanceReject::Window);
    }
    None
}

fn genmer_pair_centroid_distance_reject(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Option<GenmerPairDistanceReject> {
    if options.pair_centroid_min_distances.iter().any(|rule| {
        genmer_pair_centroid_distances(candidate, rule.fragment_pair())
            .into_iter()
            .any(|distance| distance < rule.distance)
    }) {
        return Some(GenmerPairDistanceReject::Minimum);
    }
    if options.pair_centroid_max_distances.iter().any(|rule| {
        genmer_pair_centroid_distances(candidate, rule.fragment_pair())
            .into_iter()
            .any(|distance| distance > rule.distance)
    }) {
        return Some(GenmerPairDistanceReject::Maximum);
    }
    if violates_genmer_pair_centroid_distance_windows(
        candidate,
        &options.pair_centroid_distance_windows,
    ) {
        return Some(GenmerPairDistanceReject::Window);
    }
    None
}

fn violates_genmer_pair_distance_windows(
    candidate: &GenmerCandidate,
    windows: &[GenmerPairDistanceWindow],
) -> bool {
    windows.iter().any(|rule| {
        let fragment_pair = rule.fragment_pair();
        genmer_pair_nearest_distances(candidate, fragment_pair)
            .into_iter()
            .any(|distance| !genmer_distance_matches_any_window(distance, fragment_pair, windows))
    })
}

fn violates_genmer_pair_centroid_distance_windows(
    candidate: &GenmerCandidate,
    windows: &[GenmerPairDistanceWindow],
) -> bool {
    windows.iter().any(|rule| {
        let fragment_pair = rule.fragment_pair();
        genmer_pair_centroid_distances(candidate, fragment_pair)
            .into_iter()
            .any(|distance| !genmer_distance_matches_any_window(distance, fragment_pair, windows))
    })
}

fn genmer_distance_matches_any_window(
    distance: f64,
    fragment_pair: [usize; 2],
    windows: &[GenmerPairDistanceWindow],
) -> bool {
    windows
        .iter()
        .filter(|window| window.fragment_pair() == fragment_pair)
        .any(|window| window.contains(distance))
}

fn genmer_pair_nearest_distances(
    candidate: &GenmerCandidate,
    fragment_pair: [usize; 2],
) -> Vec<f64> {
    let requested_pair = (fragment_pair[0], fragment_pair[1]);
    let mut nearest_by_pair = HashMap::<(usize, usize), f64>::new();
    for left in 0..candidate.frame.atoms.len() {
        for right in (left + 1)..candidate.frame.atoms.len() {
            if candidate.fragment_ids[left] == candidate.fragment_ids[right] {
                continue;
            }
            let type_pair = sorted_pair(
                candidate.fragment_type_ids[left] - 1,
                candidate.fragment_type_ids[right] - 1,
            );
            if type_pair != requested_pair {
                continue;
            }
            let instance_pair =
                sorted_pair(candidate.fragment_ids[left], candidate.fragment_ids[right]);
            let distance = distance(&candidate.frame.atoms[left], &candidate.frame.atoms[right]);
            nearest_by_pair
                .entry(instance_pair)
                .and_modify(|nearest| *nearest = nearest.min(distance))
                .or_insert(distance);
        }
    }
    nearest_by_pair.into_values().collect()
}

fn genmer_pair_centroid_distances(
    candidate: &GenmerCandidate,
    fragment_pair: [usize; 2],
) -> Vec<f64> {
    let requested_pair = (fragment_pair[0], fragment_pair[1]);
    let centroids = genmer_fragment_centroids(candidate);
    let mut distances = Vec::new();
    for left in 0..centroids.len() {
        for right in (left + 1)..centroids.len() {
            let type_pair = sorted_pair(centroids[left].1 - 1, centroids[right].1 - 1);
            if type_pair != requested_pair {
                continue;
            }
            distances.push(point_distance(centroids[left].2, centroids[right].2));
        }
    }
    distances
}

fn genmer_fragment_centroids(candidate: &GenmerCandidate) -> Vec<(usize, usize, [f64; 3])> {
    let mut sums = HashMap::<usize, (usize, [f64; 3], usize)>::new();
    for (idx, atom) in candidate.frame.atoms.iter().enumerate() {
        let fragment_id = candidate.fragment_ids[idx];
        let fragment_type_id = candidate.fragment_type_ids[idx];
        sums.entry(fragment_id)
            .and_modify(|(_, sum, count)| {
                sum[0] += atom.x;
                sum[1] += atom.y;
                sum[2] += atom.z;
                *count += 1;
            })
            .or_insert((fragment_type_id, [atom.x, atom.y, atom.z], 1));
    }

    sums.into_iter()
        .map(|(fragment_id, (fragment_type_id, sum, count))| {
            let count = count as f64;
            (
                fragment_id,
                fragment_type_id,
                [sum[0] / count, sum[1] / count, sum[2] / count],
            )
        })
        .collect()
}

fn sorted_pair(left: usize, right: usize) -> (usize, usize) {
    if left <= right {
        (left, right)
    } else {
        (right, left)
    }
}

fn genmer_pair_distance_list_label(rules: &[GenmerPairDistance]) -> String {
    if rules.is_empty() {
        "off".to_string()
    } else {
        rules
            .iter()
            .map(GenmerPairDistance::one_based_label)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn genmer_pair_distance_window_list_label(rules: &[GenmerPairDistanceWindow]) -> String {
    if rules.is_empty() {
        "off".to_string()
    } else {
        rules
            .iter()
            .map(GenmerPairDistanceWindow::one_based_label)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn genmer_distance_window_list_label(windows: &[GenmerDistanceWindow]) -> String {
    if windows.is_empty() {
        "off".to_string()
    } else {
        windows
            .iter()
            .map(GenmerDistanceWindow::label)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn genmer_center_list_label(centers: &[[f64; 3]]) -> String {
    if centers.is_empty() {
        "off".to_string()
    } else {
        centers
            .iter()
            .map(|center| genmer_center_label(*center))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

fn genmer_centroid_region_list_label(regions: &[GenmerCentroidRegion]) -> String {
    if regions.is_empty() {
        "off".to_string()
    } else {
        regions
            .iter()
            .map(GenmerCentroidRegion::label)
            .collect::<Vec<_>>()
            .join("; ")
    }
}

fn genmer_fragment_label_list_label(labels: &[GenmerFragmentLabel]) -> String {
    if labels.is_empty() {
        "off".to_string()
    } else {
        labels
            .iter()
            .map(GenmerFragmentLabel::one_based_label)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn genmer_region_label_list_label(labels: &[GenmerRegionLabel]) -> String {
    if labels.is_empty() {
        "off".to_string()
    } else {
        labels
            .iter()
            .map(GenmerRegionLabel::one_based_label)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn genmer_acceptance_quota_list_label(quotas: &[GenmerAcceptanceQuota]) -> String {
    if quotas.is_empty() {
        "off".to_string()
    } else {
        quotas
            .iter()
            .map(GenmerAcceptanceQuota::label)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn genmer_region_requirement_list_label(requirements: &[GenmerRegionRequirement]) -> String {
    if requirements.is_empty() {
        "off".to_string()
    } else {
        requirements
            .iter()
            .map(GenmerRegionRequirement::label)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn genmer_charge(fragments: &[LoadedGenmerFragment]) -> Option<i32> {
    let mut total = 0i32;
    for fragment in fragments {
        let charge = fragment.frame.charge?;
        total += charge * fragment.copies as i32;
    }
    Some(total)
}

// The assembly's multiplicity when the fragments' fix it (issue #31). Spins couple:
// singlets with at most one open-shell copy keep that copy's multiplicity, as S =
// 1/2 with S = 0 gives only S = 1/2. Two open-shell copies allow several total
// spins, which is a person's choice, and a fragment that does not state its
// multiplicity leaves it unknown too. The charge is known on its own, as a sum.
fn genmer_multiplicity(fragments: &[LoadedGenmerFragment]) -> Option<i32> {
    let mut open_shell = None;
    let mut open_copies = 0usize;
    for fragment in fragments {
        let multiplicity = fragment.frame.multiplicity?;
        if multiplicity > 1 {
            open_shell = Some(multiplicity);
            open_copies += fragment.copies;
        }
    }
    match open_copies {
        0 => Some(1),
        1 => open_shell,
        _ => None,
    }
}

fn genmer_comment(
    index: usize,
    attempt: usize,
    options: &GenmerOptions,
    fragments: &[LoadedGenmerFragment],
    frame: &Frame,
) -> String {
    let fragment_summary = fragments
        .iter()
        .enumerate()
        .map(|(idx, fragment)| format!("{}:{}x", idx + 1, fragment.copies))
        .collect::<Vec<_>>()
        .join(",");
    // Both known: the leading `charge multiplicity` every reader takes. One known:
    // `charge=` or `multiplicity=`, which the XYZ reader also takes, so `new` keeps
    // the charge of an assembly whose spin coupling is left to a person.
    let spin_prefix = match (frame.charge, frame.multiplicity) {
        (Some(charge), Some(multiplicity)) => format!("{charge} {multiplicity} "),
        (Some(charge), None) => format!("charge={charge} "),
        (None, Some(multiplicity)) => format!("multiplicity={multiplicity} "),
        (None, None) => String::new(),
    };
    let dedup_comment = options
        .dedup_threshold
        .map(|threshold| format!(" genmer_dedup_thresh={:.6}", threshold))
        .unwrap_or_default();
    let dedup_mode_comment = format!(" genmer_dedup_mode={}", options.dedup_mode.as_str());
    let dedup_quantize_comment = options
        .dedup_quantize
        .map(|quantize| format!(" genmer_dedup_quantize={:.6}", quantize))
        .unwrap_or_default();
    let preset_comment = options
        .placement_preset
        .map(|preset| format!(" genmer_placement_preset={}", preset.as_str()))
        .unwrap_or_default();
    let fragment_labels_comment = if options.fragment_labels.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_fragment_labels='{}'",
            genmer_fragment_label_list_label(&options.fragment_labels)
        )
    };
    let acceptance_quotas_comment = if options.acceptance_quotas.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_acceptance_quotas='{}'",
            genmer_acceptance_quota_list_label(&options.acceptance_quotas)
        )
    };
    let fixed_fragments = genmer_fixed_fragments(options);
    let fixed_comment = match fixed_fragments.as_slice() {
        [] => String::new(),
        [index] => format!(" genmer_fixed_fragment={}", index),
        _ => format!(
            " genmer_fixed_fragments='{}'",
            genmer_fixed_fragment_label(&fixed_fragments)
        ),
    };
    let center_comment = options
        .placement_center
        .map(|center| format!(" genmer_placement_center='{}'", genmer_center_label(center)))
        .unwrap_or_default();
    let min_radius_comment = options
        .placement_min_radius
        .map(|radius| format!(" genmer_min_radius={:.6}", radius))
        .unwrap_or_default();
    let max_radius_comment = options
        .placement_max_radius
        .map(|radius| format!(" genmer_max_radius={:.6}", radius))
        .unwrap_or_default();
    let host_guest_min_comment = options
        .host_guest_min_distance
        .map(|distance| format!(" genmer_host_guest_min_distance={:.6}", distance))
        .unwrap_or_default();
    let host_guest_max_comment = options
        .host_guest_max_distance
        .map(|distance| format!(" genmer_host_guest_max_distance={:.6}", distance))
        .unwrap_or_default();
    let host_guest_windows_comment = if options.host_guest_distance_windows.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_distance_windows='{}'",
            genmer_distance_window_list_label(&options.host_guest_distance_windows)
        )
    };
    let host_guest_centroid_min_comment = options
        .host_guest_centroid_min_distance
        .map(|distance| format!(" genmer_host_guest_centroid_min_distance={:.6}", distance))
        .unwrap_or_default();
    let host_guest_centroid_max_comment = options
        .host_guest_centroid_max_distance
        .map(|distance| format!(" genmer_host_guest_centroid_max_distance={:.6}", distance))
        .unwrap_or_default();
    let host_guest_centroid_windows_comment =
        if options.host_guest_centroid_distance_windows.is_empty() {
            String::new()
        } else {
            format!(
                " genmer_host_guest_centroid_distance_windows='{}'",
                genmer_distance_window_list_label(&options.host_guest_centroid_distance_windows)
            )
        };
    let host_guest_centers_comment = if options.host_guest_centers.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_centers='{}'",
            genmer_center_list_label(&options.host_guest_centers)
        )
    };
    let host_guest_regions_comment = if options.host_guest_regions.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_regions='{}'",
            genmer_centroid_region_list_label(&options.host_guest_regions)
        )
    };
    let host_guest_region_labels_comment = if options.host_guest_region_labels.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_region_labels='{}'",
            genmer_region_label_list_label(&options.host_guest_region_labels)
        )
    };
    let host_guest_region_requirements_comment =
        if options.host_guest_region_requirements.is_empty() {
            String::new()
        } else {
            format!(
                " genmer_host_guest_region_requirements='{}'",
                genmer_region_requirement_list_label(&options.host_guest_region_requirements)
            )
        };
    let host_guest_axis_comment = options
        .host_guest_axis
        .map(|axis| format!(" genmer_host_guest_axis='{}'", genmer_center_label(axis)))
        .unwrap_or_default();
    let host_guest_axis_min_projection_comment = options
        .host_guest_axis_min_projection
        .map(|projection| format!(" genmer_host_guest_axis_min_projection={:.6}", projection))
        .unwrap_or_default();
    let host_guest_axis_max_projection_comment = options
        .host_guest_axis_max_projection
        .map(|projection| format!(" genmer_host_guest_axis_max_projection={:.6}", projection))
        .unwrap_or_default();
    let host_guest_axis_min_radius_comment = options
        .host_guest_axis_min_radius
        .map(|radius| format!(" genmer_host_guest_axis_min_radius={:.6}", radius))
        .unwrap_or_default();
    let host_guest_axis_max_radius_comment = options
        .host_guest_axis_max_radius
        .map(|radius| format!(" genmer_host_guest_axis_max_radius={:.6}", radius))
        .unwrap_or_default();
    let host_guest_plane_normal_comment = options
        .host_guest_plane_normal
        .map(|normal| {
            format!(
                " genmer_host_guest_plane_normal='{}'",
                genmer_center_label(normal)
            )
        })
        .unwrap_or_default();
    let host_guest_plane_side_comment = options
        .host_guest_plane_side
        .map(|side| format!(" genmer_host_guest_plane_side={}", side.as_str()))
        .unwrap_or_default();
    let host_guest_hosts = normalize_genmer_fragment_selector(&options.host_guest_host_fragments);
    let host_guest_hosts_comment = if host_guest_hosts.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_hosts='{}'",
            genmer_fixed_fragment_label(&host_guest_hosts)
        )
    };
    let host_guest_guests = normalize_genmer_fragment_selector(&options.host_guest_guest_fragments);
    let host_guest_guests_comment = if host_guest_guests.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_guests='{}'",
            genmer_fixed_fragment_label(&host_guest_guests)
        )
    };
    let pair_min_comment = if options.pair_min_distances.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_min_distances='{}'",
            genmer_pair_distance_list_label(&options.pair_min_distances)
        )
    };
    let pair_max_comment = if options.pair_max_distances.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_max_distances='{}'",
            genmer_pair_distance_list_label(&options.pair_max_distances)
        )
    };
    let pair_centroid_min_comment = if options.pair_centroid_min_distances.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_centroid_min_distances='{}'",
            genmer_pair_distance_list_label(&options.pair_centroid_min_distances)
        )
    };
    let pair_centroid_max_comment = if options.pair_centroid_max_distances.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_centroid_max_distances='{}'",
            genmer_pair_distance_list_label(&options.pair_centroid_max_distances)
        )
    };
    let pair_window_comment = if options.pair_distance_windows.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_distance_windows='{}'",
            genmer_pair_distance_window_list_label(&options.pair_distance_windows)
        )
    };
    let pair_centroid_window_comment = if options.pair_centroid_distance_windows.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_centroid_distance_windows='{}'",
            genmer_pair_distance_window_list_label(&options.pair_centroid_distance_windows)
        )
    };
    format!(
        "{}generator=genmer genmer_index={} genmer_attempt={} seed={} genmer_fragments='{}' genmer_fragment_types={} genmer_total_copies={} genmer_box_size={:.6} genmer_min_distance={:.6}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}",
        spin_prefix,
        index,
        attempt,
        options.seed,
        fragment_summary,
        fragments.len(),
        fragments.iter().map(|fragment| fragment.copies).sum::<usize>(),
        options.box_size,
        options.min_distance,
        preset_comment,
        dedup_comment,
        dedup_mode_comment,
        dedup_quantize_comment,
        fragment_labels_comment,
        acceptance_quotas_comment,
        fixed_comment,
        center_comment,
        min_radius_comment,
        max_radius_comment,
        host_guest_min_comment,
        host_guest_max_comment,
        host_guest_windows_comment,
        host_guest_centroid_min_comment,
        host_guest_centroid_max_comment,
        host_guest_centroid_windows_comment,
        host_guest_centers_comment,
        host_guest_regions_comment,
        host_guest_region_labels_comment,
        host_guest_region_requirements_comment,
        host_guest_axis_comment,
        host_guest_axis_min_projection_comment,
        host_guest_axis_max_projection_comment,
        host_guest_axis_min_radius_comment,
        host_guest_axis_max_radius_comment,
        host_guest_plane_normal_comment,
        host_guest_plane_side_comment,
        host_guest_hosts_comment,
        host_guest_guests_comment,
        pair_min_comment,
        pair_max_comment,
        pair_centroid_min_comment,
        pair_centroid_max_comment,
        pair_window_comment,
        pair_centroid_window_comment
    )
}

fn genmer_center_label(center: [f64; 3]) -> String {
    format!("{:.6},{:.6},{:.6}", center[0], center[1], center[2])
}

pub(super) fn genmer_distance_fingerprint(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Vec<f64> {
    let fingerprint = match options.dedup_mode {
        GenmerDedupMode::Distance => distance_fingerprint(&candidate.frame),
        GenmerDedupMode::Fragment => fragment_type_distance_fingerprint(
            &candidate.frame,
            &genmer_labeled_fragment_type_ids(candidate, options),
        ),
        GenmerDedupMode::Centroid => fragment_centroid_distance_fingerprint(candidate, options),
        GenmerDedupMode::Symmetry => fragment_symmetry_distance_fingerprint(candidate, options),
        GenmerDedupMode::Shape => fragment_shape_distance_fingerprint(candidate, options),
    };
    quantize_genmer_fingerprint(fingerprint, options.dedup_quantize)
}

fn quantize_genmer_fingerprint(mut fingerprint: Vec<f64>, quantum: Option<f64>) -> Vec<f64> {
    let Some(quantum) = quantum else {
        return fingerprint;
    };
    // Quantization is intentionally applied after the selected fingerprint mode
    // finishes grouping and sorting distances. That preserves each mode's
    // chemical or assembly semantics and only changes the numerical tolerance
    // of the final duplicate vector.
    for value in &mut fingerprint {
        *value = (*value / quantum).round() * quantum;
    }
    fingerprint
}

fn genmer_labeled_fragment_type_ids(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Vec<usize> {
    let fragment_type_count = candidate
        .fragment_type_ids
        .iter()
        .copied()
        .max()
        .unwrap_or(0);
    let label_ids = genmer_fragment_label_ids(options, fragment_type_count);
    candidate
        .fragment_type_ids
        .iter()
        .map(|fragment_type_id| {
            label_ids
                .get(fragment_type_id.saturating_sub(1))
                .copied()
                .unwrap_or(*fragment_type_id)
        })
        .collect()
}

fn genmer_fragment_label_ids(options: &GenmerOptions, fragment_type_count: usize) -> Vec<usize> {
    let label_by_fragment = genmer_fragment_label_names(options, fragment_type_count);
    let mut label_ids = HashMap::<String, usize>::new();
    let mut next_id = 1usize;
    label_by_fragment
        .into_iter()
        .map(|label| {
            if let Some(id) = label_ids.get(&label) {
                *id
            } else {
                let id = next_id;
                next_id += 1;
                label_ids.insert(label, id);
                id
            }
        })
        .collect()
}

fn genmer_fragment_label_names(options: &GenmerOptions, fragment_type_count: usize) -> Vec<String> {
    let mut label_by_fragment = (1..=fragment_type_count)
        .map(|fragment| format!("#{}", fragment))
        .collect::<Vec<_>>();
    for label in &options.fragment_labels {
        if label.fragment < fragment_type_count {
            label_by_fragment[label.fragment] = label.label.clone();
        }
    }
    label_by_fragment
}

pub(super) fn fragment_type_distance_fingerprint(
    frame: &Frame,
    fragment_type_ids: &[usize],
) -> Vec<f64> {
    if frame.atoms.len() != fragment_type_ids.len() {
        return Vec::new();
    }
    let mut distances = Vec::new();
    for left in 0..frame.atoms.len() {
        for right in (left + 1)..frame.atoms.len() {
            let left_type = fragment_type_ids[left];
            let right_type = fragment_type_ids[right];
            let type_pair = if left_type <= right_type {
                (left_type, right_type)
            } else {
                (right_type, left_type)
            };
            distances.push((type_pair, distance(&frame.atoms[left], &frame.atoms[right])));
        }
    }
    distances.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| left.1.total_cmp(&right.1))
    });
    distances
        .into_iter()
        .map(|(_, distance)| distance)
        .collect()
}

fn fragment_symmetry_distance_fingerprint(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Vec<f64> {
    let label_ids = genmer_fragment_label_ids(
        options,
        candidate
            .fragment_type_ids
            .iter()
            .copied()
            .max()
            .unwrap_or(0),
    );
    let instances = genmer_fragment_instances(candidate, &label_ids);
    let site_matches = genmer_binding_site_matches(&instances, options);
    let mut fingerprint = Vec::new();

    let mut internal_records = instances
        .iter()
        .map(|fragment| {
            let mut distances = Vec::new();
            for left in 0..fragment.atom_indices.len() {
                for right in (left + 1)..fragment.atom_indices.len() {
                    distances.push(distance(
                        &candidate.frame.atoms[fragment.atom_indices[left]],
                        &candidate.frame.atoms[fragment.atom_indices[right]],
                    ));
                }
            }
            distances.sort_by(f64::total_cmp);
            (fragment.label_id, distances)
        })
        .collect::<Vec<_>>();
    internal_records.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| cmp_f64_slice(&left.1, &right.1))
    });
    for (_, distances) in internal_records {
        fingerprint.extend(distances);
    }

    if !site_matches.is_empty() {
        let mut site_records = Vec::new();
        for fragment in &instances {
            if let Some(site) = site_matches.get(&fragment.fragment_id) {
                let mut distances = fragment
                    .atom_indices
                    .iter()
                    .map(|atom_index| {
                        point_distance(
                            site.center,
                            atom_position(&candidate.frame.atoms[*atom_index]),
                        )
                    })
                    .collect::<Vec<_>>();
                distances.sort_by(f64::total_cmp);
                site_records.push(((site.label_id, fragment.label_id), distances));
            }
        }
        site_records.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| cmp_f64_slice(&left.1, &right.1))
        });
        for (_, distances) in site_records {
            fingerprint.extend(distances);
        }
    }

    let mut pair_records = Vec::new();
    for left in 0..instances.len() {
        for right in (left + 1)..instances.len() {
            let left_site = site_matches.get(&instances[left].fragment_id);
            let right_site = site_matches.get(&instances[right].fragment_id);
            let left_label = instances[left].label_id;
            let right_label = instances[right].label_id;
            let label_pair =
                genmer_symmetry_pair_key(left_label, left_site, right_label, right_site);
            let mut distances = Vec::new();
            for left_atom in &instances[left].atom_indices {
                for right_atom in &instances[right].atom_indices {
                    distances.push(match (left_site, right_site) {
                        (Some(left_site), Some(right_site)) => point_distance(
                            local_atom_position(
                                &candidate.frame.atoms[*left_atom],
                                left_site.center,
                            ),
                            local_atom_position(
                                &candidate.frame.atoms[*right_atom],
                                right_site.center,
                            ),
                        ),
                        (None, None) => distance(
                            &candidate.frame.atoms[*left_atom],
                            &candidate.frame.atoms[*right_atom],
                        ),
                        _ => continue,
                    });
                }
            }
            distances.sort_by(f64::total_cmp);
            pair_records.push((label_pair, distances));
        }
    }
    pair_records.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| cmp_f64_slice(&left.1, &right.1))
    });
    for (_, distances) in pair_records {
        fingerprint.extend(distances);
    }

    fingerprint
}

fn genmer_fragment_instances(
    candidate: &GenmerCandidate,
    label_ids: &[usize],
) -> Vec<GenmerFragmentInstance> {
    let mut positions = HashMap::<usize, usize>::new();
    let mut instances = Vec::<GenmerFragmentInstance>::new();
    for (atom_index, fragment_id) in candidate.fragment_ids.iter().copied().enumerate() {
        let position = if let Some(position) = positions.get(&fragment_id) {
            *position
        } else {
            let fragment_type_id = candidate
                .fragment_type_ids
                .get(atom_index)
                .copied()
                .unwrap_or(0);
            let label_id = label_ids
                .get(fragment_type_id.saturating_sub(1))
                .copied()
                .unwrap_or(fragment_type_id);
            let position = instances.len();
            positions.insert(fragment_id, position);
            instances.push(GenmerFragmentInstance {
                fragment_id,
                fragment_type_id,
                label_id,
                centroid: [0.0, 0.0, 0.0],
                atom_indices: Vec::new(),
            });
            position
        };
        instances[position].atom_indices.push(atom_index);
    }
    for instance in &mut instances {
        instance.centroid = atom_indices_centroid(&candidate.frame, &instance.atom_indices);
    }
    instances
}

fn genmer_symmetry_pair_key(
    left_label: usize,
    left_site: Option<&GenmerSiteMatch>,
    right_label: usize,
    right_site: Option<&GenmerSiteMatch>,
) -> ((usize, usize), (usize, usize)) {
    let left = (left_site.map(|site| site.label_id).unwrap_or(0), left_label);
    let right = (
        right_site.map(|site| site.label_id).unwrap_or(0),
        right_label,
    );
    if left <= right {
        (left, right)
    } else {
        (right, left)
    }
}

fn genmer_binding_site_matches(
    instances: &[GenmerFragmentInstance],
    options: &GenmerOptions,
) -> HashMap<usize, GenmerSiteMatch> {
    if options.host_guest_region_labels.is_empty() || options.host_guest_regions.is_empty() {
        return HashMap::new();
    }
    let fixed_fragments = genmer_fixed_fragments(options);
    let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
    let region_label_ids = genmer_region_label_ids(options);
    let mut matches = HashMap::new();
    for fragment in instances {
        if !guest_fragments.contains(&fragment.fragment_type_id) {
            continue;
        }
        let best = options
            .host_guest_regions
            .iter()
            .enumerate()
            .filter_map(|(region_index, region)| {
                let label_id = region_label_ids.get(region_index).and_then(|id| *id)?;
                if !region.contains(fragment.centroid) {
                    return None;
                }
                Some((
                    point_distance(region.center, fragment.centroid),
                    GenmerSiteMatch {
                        label_id,
                        center: region.center,
                    },
                ))
            })
            .min_by(|left, right| left.0.total_cmp(&right.0))
            .map(|(_, site)| site);
        if let Some(site) = best {
            matches.insert(fragment.fragment_id, site);
        }
    }
    matches
}

fn genmer_region_label_ids(options: &GenmerOptions) -> Vec<Option<usize>> {
    let label_by_region = genmer_region_label_names(options);
    let mut label_ids = HashMap::<String, usize>::new();
    let mut next_id = 1usize;
    label_by_region
        .into_iter()
        .map(|label| {
            label.map(|label| {
                if let Some(id) = label_ids.get(&label) {
                    *id
                } else {
                    let id = next_id;
                    next_id += 1;
                    label_ids.insert(label, id);
                    id
                }
            })
        })
        .collect()
}

fn genmer_region_label_names(options: &GenmerOptions) -> Vec<Option<String>> {
    let mut label_by_region = vec![None::<String>; options.host_guest_regions.len()];
    for label in &options.host_guest_region_labels {
        if label.region < label_by_region.len() {
            label_by_region[label.region] = Some(label.label.clone());
        }
    }
    label_by_region
}

fn genmer_acceptance_quota_keys(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Vec<String> {
    if options.acceptance_quotas.is_empty() {
        return Vec::new();
    }
    let mut keys = HashSet::<String>::new();
    keys.insert("all".to_string());

    let fragment_type_count = candidate
        .fragment_type_ids
        .iter()
        .copied()
        .max()
        .unwrap_or(0);
    let fragment_label_names = genmer_fragment_label_names(options, fragment_type_count);
    for fragment_type_id in candidate.fragment_type_ids.iter().copied() {
        if fragment_type_id == 0 {
            continue;
        }
        keys.insert(format!("fragment:{}", fragment_type_id));
        if let Some(label) = fragment_label_names.get(fragment_type_id - 1) {
            if !label.starts_with('#') {
                keys.insert(format!("fragment:{}", label));
            }
        }
    }

    if !options.host_guest_regions.is_empty() {
        let label_ids = genmer_fragment_label_ids(options, fragment_type_count);
        let instances = genmer_fragment_instances(candidate, &label_ids);
        let fixed_fragments = genmer_fixed_fragments(options);
        let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
        let region_label_names = genmer_region_label_names(options);
        for fragment in instances
            .iter()
            .filter(|fragment| guest_fragments.contains(&fragment.fragment_type_id))
        {
            if let Some(region_index) = genmer_nearest_matching_region(fragment, options) {
                keys.insert(format!("region:{}", region_index + 1));
                if let Some(Some(label)) = region_label_names.get(region_index) {
                    keys.insert(format!("region:{}", label));
                    keys.insert(format!("site:{}", label));
                }
            }
        }
    }

    let mut keys = keys.into_iter().collect::<Vec<_>>();
    keys.sort();
    keys
}

fn genmer_nearest_matching_region(
    fragment: &GenmerFragmentInstance,
    options: &GenmerOptions,
) -> Option<usize> {
    genmer_nearest_matching_region_for_centroid(fragment.centroid, options)
}

fn genmer_nearest_matching_region_for_centroid(
    centroid: [f64; 3],
    options: &GenmerOptions,
) -> Option<usize> {
    options
        .host_guest_regions
        .iter()
        .enumerate()
        .filter_map(|(region_index, region)| {
            region
                .contains(centroid)
                .then_some((region_index, point_distance(region.center, centroid)))
        })
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(region_index, _)| region_index)
}

fn genmer_region_occupancy_counts(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> HashMap<String, usize> {
    let fixed_fragments = genmer_fixed_fragments(options);
    let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
    let region_label_names = genmer_region_label_names(options);
    let mut counts = HashMap::<String, usize>::new();

    for (_, _, centroid) in genmer_fragment_centroids(candidate)
        .into_iter()
        .filter(|(_, fragment_type_id, _)| guest_fragments.contains(fragment_type_id))
    {
        let Some(region_index) = genmer_nearest_matching_region_for_centroid(centroid, options)
        else {
            continue;
        };
        *counts.entry("all".to_string()).or_insert(0) += 1;
        *counts
            .entry(format!("region:{}", region_index + 1))
            .or_insert(0) += 1;
        if let Some(Some(label)) = region_label_names.get(region_index) {
            *counts.entry(format!("region:{}", label)).or_insert(0) += 1;
            *counts.entry(format!("site:{}", label)).or_insert(0) += 1;
        }
    }

    counts
}

fn violates_genmer_region_requirements(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> bool {
    if options.host_guest_region_requirements.is_empty() {
        return false;
    }
    let counts = genmer_region_occupancy_counts(candidate, options);
    options
        .host_guest_region_requirements
        .iter()
        .any(|requirement| counts.get(&requirement.key).copied().unwrap_or(0) < requirement.minimum)
}

fn violates_genmer_acceptance_quotas(
    quota_keys: &[String],
    quota_counts: &HashMap<String, usize>,
    quotas: &[GenmerAcceptanceQuota],
) -> bool {
    if quotas.is_empty() {
        return false;
    }
    quotas.iter().any(|quota| {
        quota_keys.contains(&quota.key)
            && quota_counts.get(&quota.key).copied().unwrap_or(0) >= quota.limit
    })
}

fn record_genmer_acceptance_quota_keys(
    quota_keys: &[String],
    quota_counts: &mut HashMap<String, usize>,
    quotas: &[GenmerAcceptanceQuota],
) {
    if quotas.is_empty() {
        return;
    }
    for quota in quotas {
        if quota_keys.contains(&quota.key) {
            *quota_counts.entry(quota.key.clone()).or_insert(0) += 1;
        }
    }
}

fn atom_indices_centroid(frame: &Frame, atom_indices: &[usize]) -> [f64; 3] {
    let mut sum = [0.0, 0.0, 0.0];
    for atom_index in atom_indices {
        let position = atom_position(&frame.atoms[*atom_index]);
        sum[0] += position[0];
        sum[1] += position[1];
        sum[2] += position[2];
    }
    let count = atom_indices.len().max(1) as f64;
    [sum[0] / count, sum[1] / count, sum[2] / count]
}

fn atom_position(atom: &Atom) -> [f64; 3] {
    [atom.x, atom.y, atom.z]
}

fn atom_element_key(atom: &Atom) -> String {
    atom.symbol.trim().to_ascii_uppercase()
}

fn atom_element_pair_key(left: &Atom, right: &Atom) -> (String, String) {
    let left = atom_element_key(left);
    let right = atom_element_key(right);
    if left <= right {
        (left, right)
    } else {
        (right, left)
    }
}

fn local_atom_position(atom: &Atom, center: [f64; 3]) -> [f64; 3] {
    [atom.x - center[0], atom.y - center[1], atom.z - center[2]]
}

fn cmp_f64_slice(left: &[f64], right: &[f64]) -> Ordering {
    for (left, right) in left.iter().zip(right.iter()) {
        let ordering = left.total_cmp(right);
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    left.len().cmp(&right.len())
}

fn fragment_centroid_distance_fingerprint(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Vec<f64> {
    let label_ids = genmer_fragment_label_ids(
        options,
        candidate
            .fragment_type_ids
            .iter()
            .copied()
            .max()
            .unwrap_or(0),
    );
    let mut sums = HashMap::<usize, (usize, [f64; 3], usize)>::new();
    for (idx, atom) in candidate.frame.atoms.iter().enumerate() {
        let fragment_id = candidate.fragment_ids[idx];
        let fragment_type_id = label_ids
            .get(candidate.fragment_type_ids[idx].saturating_sub(1))
            .copied()
            .unwrap_or(candidate.fragment_type_ids[idx]);
        sums.entry(fragment_id)
            .and_modify(|(_, sum, count)| {
                sum[0] += atom.x;
                sum[1] += atom.y;
                sum[2] += atom.z;
                *count += 1;
            })
            .or_insert((fragment_type_id, [atom.x, atom.y, atom.z], 1));
    }

    let mut centroids = sums
        .into_iter()
        .map(|(_, (fragment_type_id, sum, count))| {
            let count = count as f64;
            (
                fragment_type_id,
                [sum[0] / count, sum[1] / count, sum[2] / count],
            )
        })
        .collect::<Vec<_>>();
    centroids.sort_by_key(|(fragment_type_id, _)| *fragment_type_id);

    let mut distances = Vec::new();
    for left in 0..centroids.len() {
        for right in (left + 1)..centroids.len() {
            let type_pair = if centroids[left].0 <= centroids[right].0 {
                (centroids[left].0, centroids[right].0)
            } else {
                (centroids[right].0, centroids[left].0)
            };
            distances.push((
                type_pair,
                point_distance(centroids[left].1, centroids[right].1),
            ));
        }
    }
    distances.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| left.1.total_cmp(&right.1))
    });
    distances
        .into_iter()
        .map(|(_, distance)| distance)
        .collect()
}

fn fragment_shape_distance_fingerprint(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Vec<f64> {
    // `shape` is a deliberately lightweight middle ground between centroid
    // topology and full graph isomorphism. It groups distances by user-facing
    // fragment labels plus atom-element pairs, then sorts within each group.
    // That makes simple atom-order and same-copy exchange irrelevant while
    // still keeping heteroatom placement visible in the dedup fingerprint.
    let label_ids = genmer_fragment_label_ids(
        options,
        candidate
            .fragment_type_ids
            .iter()
            .copied()
            .max()
            .unwrap_or(0),
    );
    let instances = genmer_fragment_instances(candidate, &label_ids);
    let site_matches = genmer_binding_site_matches(&instances, options);
    let mut fingerprint = Vec::new();

    let mut internal_records = HashMap::<(usize, (String, String)), Vec<f64>>::new();
    for fragment in &instances {
        for left in 0..fragment.atom_indices.len() {
            for right in (left + 1)..fragment.atom_indices.len() {
                let left_atom = &candidate.frame.atoms[fragment.atom_indices[left]];
                let right_atom = &candidate.frame.atoms[fragment.atom_indices[right]];
                internal_records
                    .entry((
                        fragment.label_id,
                        atom_element_pair_key(left_atom, right_atom),
                    ))
                    .or_default()
                    .push(distance(left_atom, right_atom));
            }
        }
    }
    extend_grouped_distances(&mut fingerprint, internal_records);

    if !site_matches.is_empty() {
        let mut site_records = HashMap::<(usize, usize, String), Vec<f64>>::new();
        for fragment in &instances {
            if let Some(site) = site_matches.get(&fragment.fragment_id) {
                for atom_index in &fragment.atom_indices {
                    let atom = &candidate.frame.atoms[*atom_index];
                    site_records
                        .entry((site.label_id, fragment.label_id, atom_element_key(atom)))
                        .or_default()
                        .push(point_distance(site.center, atom_position(atom)));
                }
            }
        }
        extend_grouped_distances(&mut fingerprint, site_records);
    }

    let mut pair_records =
        HashMap::<(((usize, usize), (usize, usize)), (String, String)), Vec<f64>>::new();
    for left in 0..instances.len() {
        for right in (left + 1)..instances.len() {
            let left_site = site_matches.get(&instances[left].fragment_id);
            let right_site = site_matches.get(&instances[right].fragment_id);
            let label_pair = genmer_symmetry_pair_key(
                instances[left].label_id,
                left_site,
                instances[right].label_id,
                right_site,
            );
            for left_atom in &instances[left].atom_indices {
                for right_atom in &instances[right].atom_indices {
                    let left_atom_ref = &candidate.frame.atoms[*left_atom];
                    let right_atom_ref = &candidate.frame.atoms[*right_atom];
                    let distance_value = match (left_site, right_site) {
                        (Some(left_site), Some(right_site)) => point_distance(
                            local_atom_position(left_atom_ref, left_site.center),
                            local_atom_position(right_atom_ref, right_site.center),
                        ),
                        (None, None) => distance(left_atom_ref, right_atom_ref),
                        _ => continue,
                    };
                    pair_records
                        .entry((
                            label_pair,
                            atom_element_pair_key(left_atom_ref, right_atom_ref),
                        ))
                        .or_default()
                        .push(distance_value);
                }
            }
        }
    }
    extend_grouped_distances(&mut fingerprint, pair_records);

    fingerprint
}

fn extend_grouped_distances<K>(fingerprint: &mut Vec<f64>, records: HashMap<K, Vec<f64>>)
where
    K: Ord,
{
    let mut records = records.into_iter().collect::<Vec<_>>();
    for (_, distances) in &mut records {
        distances.sort_by(f64::total_cmp);
    }
    records.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| cmp_f64_slice(&left.1, &right.1))
    });
    for (_, distances) in records {
        fingerprint.extend(distances);
    }
}

#[cfg(test)]
mod tests {
    use super::{quantize_genmer_fingerprint, uniform_rotation, DeterministicRng};

    #[test]
    fn genmer_dedup_quantization_rounds_final_fingerprint_distances() {
        let rounded = quantize_genmer_fingerprint(vec![1.02, 1.06, 2.24, 2.26], Some(0.1));
        let expected = [1.0, 1.1, 2.2, 2.3];
        for (actual, expected) in rounded.iter().zip(expected) {
            assert!((actual - expected).abs() < 1.0e-12);
        }

        assert_eq!(
            quantize_genmer_fingerprint(vec![1.02, 1.06], None),
            vec![1.02, 1.06]
        );
    }

    // Issue #30: a rod's orientation is uniform on the sphere whichever axis it
    // was drawn along, so the mean squared z component of its direction is 1/3.
    #[test]
    fn fragment_orientations_are_uniform_whatever_the_input_axis() {
        for axis in [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]] {
            let mut rng = DeterministicRng::new(7123);
            let samples = 4096;
            let mean = (0..samples)
                .map(|_| {
                    let rotation = uniform_rotation(&mut rng);
                    let z = rotation[2][0] * axis[0]
                        + rotation[2][1] * axis[1]
                        + rotation[2][2] * axis[2];
                    z * z
                })
                .sum::<f64>()
                / samples as f64;
            // Four standard errors of 4096 samples (0.0047 each).
            assert!((mean - 1.0 / 3.0).abs() < 0.019, "{axis:?}: {mean}");
        }
        // A rotation keeps lengths.
        let rotation = uniform_rotation(&mut DeterministicRng::new(1));
        let image = rotation.map(|row| row[0] * 0.3 + row[1] * -1.2 + row[2] * 2.0);
        let length = image.iter().map(|value| value * value).sum::<f64>().sqrt();
        assert!((length - (0.09f64 + 1.44 + 4.0).sqrt()).abs() < 1e-12);
    }
}
