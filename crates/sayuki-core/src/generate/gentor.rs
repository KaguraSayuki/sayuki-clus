// Gentor owns torsion-based initial-structure generation: explicit
// torsion grids, auto-rotor perception, collision rejection, and report
// rendering. The option/result/spec types stay in the parent module for now so
// the public sayuki_clus::generate API remains stable while the implementation
// is split underneath it.
use super::*;
use std::collections::BTreeMap;

/// Generate torsion variants of one input structure. `files` does every read and
/// write; see `GeneratorFiles`.
pub fn generate_gentor(
    options: &GentorOptions,
    files: &dyn GeneratorFiles,
) -> Result<GentorResult> {
    validate_gentor_scalar_options(options)?;
    validate_gentor_paths(options, files)?;
    let frames = files.read_frames(&options.input_path)?;
    if frames.len() != 1 {
        return Err(SayukiError::new(format!(
            "generate gentor expects exactly one input frame, got {}",
            frames.len()
        )));
    }
    let base = &frames[0];
    validate_bond_specs(base, &options.auto_include_bonds, "--auto-include-bonds")?;
    validate_bond_specs(base, &options.auto_exclude_bonds, "--auto-exclude-bonds")?;
    validate_atom_indices(base, &options.auto_include_atoms, "--auto-include-atoms")?;
    validate_atom_indices(base, &options.auto_exclude_atoms, "--auto-exclude-atoms")?;
    let bonds = infer_bonds(base);
    let (torsions, auto_rotor_decisions) = resolve_gentor_torsions(base, &bonds, options, files)?;
    validate_torsions(base, &torsions)?;
    if torsions.is_empty() {
        let result = gentor_empty_result(options, auto_rotor_decisions.clone());
        if !options.dry_run {
            // Generation can take long enough for a shared-directory entry to
            // change after the initial preflight. Recheck immediately before
            // every artifact-writing phase; the shared atomic writer protects
            // the final filename itself during replacement.
            validate_gentor_paths(options, files)?;
            if let Some(path) = &options.report_path {
                files.write_text(path, &gentor_report_text(&result))?;
            }
            if let Some(path) = &options.angle_table_path {
                files.write_text(path, &gentor_angle_table_text(&result))?;
            }
            if let Some(path) = &options.rotor_audit_path {
                files.write_text(path, &gentor_rotor_audit_tsv_text(&result))?;
            }
        }
        return Err(SayukiError::new(gentor_no_torsion_message(
            options,
            &auto_rotor_decisions,
        )));
    }
    if !options.allow_partial {
        validate_torsion_combinations(options, torsions.len())?;
    }

    let bins = angle_bins(options.angle_step_deg)?;
    let max_attempts = generator_max_attempts(options.count, options.max_attempts)?;
    let rotation_sets = torsions
        .iter()
        .map(|torsion| rotating_side(base, &bonds, torsion))
        .collect::<Result<Vec<_>>>()?;

    let mut rng = DeterministicRng::new(options.seed);
    let mut signatures = HashSet::new();
    let mut accepted_fingerprints = Vec::<Vec<f64>>::new();
    let mut frames_out = Vec::new();
    let mut records = Vec::new();
    let mut rejected_collisions = 0usize;
    let mut rejected_duplicates = 0usize;
    let mut rejected_geometry_duplicates = 0usize;
    let mut attempts = 0usize;

    while frames_out.len() < options.count && attempts < max_attempts {
        attempts += 1;
        let bins_for_frame = (0..torsions.len())
            .map(|_| rng.next_usize(bins))
            .collect::<Vec<_>>();
        let signature = bins_for_frame
            .iter()
            .map(|bin| bin.to_string())
            .collect::<Vec<_>>()
            .join(",");
        if !signatures.insert(signature.clone()) {
            rejected_duplicates += 1;
            continue;
        }

        let angles_deg = bins_for_frame
            .iter()
            .map(|bin| *bin as f64 * options.angle_step_deg)
            .collect::<Vec<_>>();
        let mut candidate = base.clone();
        for ((torsion, moving_atoms), angle) in torsions
            .iter()
            .zip(rotation_sets.iter())
            .zip(angles_deg.iter())
        {
            rotate_torsion(&mut candidate, torsion, moving_atoms, *angle)?;
        }
        if has_collision(&candidate, &bonds, options.collision_min_distance) {
            rejected_collisions += 1;
            continue;
        }
        let fingerprint = distance_fingerprint(&candidate);
        if let Some(threshold) = options.dedup_threshold {
            if is_geometry_duplicate(&fingerprint, &accepted_fingerprints, threshold) {
                rejected_geometry_duplicates += 1;
                continue;
            }
        }

        let output_index = frames_out.len() + 1;
        candidate.comment = gentor_comment(output_index, options, &torsions, &angles_deg, base);
        accepted_fingerprints.push(fingerprint);
        records.push(GentorFrameRecord {
            output_index,
            attempt: attempts,
            angles_deg,
            signature,
        });
        frames_out.push(candidate);
    }

    // A rigid molecule has few distinct torsion states, so a count chosen without
    // knowing that can be unreachable. Partial output is opt-in, as for genmer.
    if frames_out.len() != options.count && (!options.allow_partial || frames_out.is_empty()) {
        return Err(SayukiError::new(format!(
            "generate gentor accepted {} of {} requested frame(s) after {} attempt(s); rejected_collision={}, rejected_duplicate={}, rejected_geometry_duplicate={}; increase --max-attempts, reduce --count, loosen --collision-min-distance, loosen/disable --dedup-thresh, or pass --allow-partial",
            frames_out.len(),
            options.count,
            max_attempts,
            rejected_collisions,
            rejected_duplicates,
            rejected_geometry_duplicates
        )));
    }

    let result = GentorResult {
        input_path: options.input_path.clone(),
        output_path: options.output_path.clone(),
        report_path: options.report_path.clone(),
        angle_table_path: options.angle_table_path.clone(),
        rotor_audit_path: options.rotor_audit_path.clone(),
        requested_count: options.count,
        frame_count: frames_out.len(),
        attempts,
        rejected_collisions,
        rejected_duplicates,
        rejected_geometry_duplicates,
        seed: options.seed,
        angle_step_deg: options.angle_step_deg,
        collision_min_distance: options.collision_min_distance,
        dedup_threshold: options.dedup_threshold,
        auto_torsions: options.auto_torsions,
        torsion_file_paths: options.torsion_file_paths.clone(),
        auto_include_bonds: options.auto_include_bonds.clone(),
        auto_exclude_bonds: options.auto_exclude_bonds.clone(),
        auto_include_patterns: options.auto_include_patterns.clone(),
        auto_exclude_patterns: options.auto_exclude_patterns.clone(),
        auto_include_atoms: options.auto_include_atoms.clone(),
        auto_exclude_atoms: options.auto_exclude_atoms.clone(),
        rotor_mode: options.rotor_mode,
        torsions,
        auto_rotor_decisions,
        records,
        dry_run: options.dry_run,
    };

    if !options.dry_run {
        validate_gentor_paths(options, files)?;
        let output_items = frames_out
            .into_iter()
            .map(|frame| (frame, None))
            .collect::<Vec<_>>();
        files.write_frames(&options.output_path, &output_items)?;
        if let Some(path) = &options.report_path {
            files.write_text(path, &gentor_report_text(&result))?;
        }
        if let Some(path) = &options.angle_table_path {
            files.write_text(path, &gentor_angle_table_text(&result))?;
        }
        if let Some(path) = &options.rotor_audit_path {
            files.write_text(path, &gentor_rotor_audit_tsv_text(&result))?;
        }
    }

    Ok(result)
}

fn validate_gentor_paths(options: &GentorOptions, files: &dyn GeneratorFiles) -> Result<()> {
    let mut inputs = vec![GeneratorPath::new("--input", &options.input_path)];
    inputs.extend(
        options
            .torsion_file_paths
            .iter()
            .map(|path| GeneratorPath::new("--torsion-file", path)),
    );

    let mut outputs = vec![GeneratorPath::new("--output", &options.output_path)];
    if let Some(path) = &options.report_path {
        outputs.push(GeneratorPath::new("--report", path));
    }
    if let Some(path) = &options.angle_table_path {
        outputs.push(GeneratorPath::new("--angle-table", path));
    }
    if let Some(path) = &options.rotor_audit_path {
        outputs.push(GeneratorPath::new("--rotor-audit", path));
    }

    files.check_paths("generate gentor", &inputs, &outputs)
}

fn gentor_empty_result(
    options: &GentorOptions,
    auto_rotor_decisions: Vec<GentorAutoRotorDecision>,
) -> GentorResult {
    // A requested report is allowed to outlive a failed no-torsion run. The
    // user has no output structures to inspect in that case, so the zero-frame
    // result preserves the same report schema and turns auto-rotor decisions
    // into the primary diagnostic artifact.
    GentorResult {
        input_path: options.input_path.clone(),
        output_path: options.output_path.clone(),
        report_path: options.report_path.clone(),
        angle_table_path: options.angle_table_path.clone(),
        rotor_audit_path: options.rotor_audit_path.clone(),
        requested_count: options.count,
        frame_count: 0,
        attempts: 0,
        rejected_collisions: 0,
        rejected_duplicates: 0,
        rejected_geometry_duplicates: 0,
        seed: options.seed,
        angle_step_deg: options.angle_step_deg,
        collision_min_distance: options.collision_min_distance,
        dedup_threshold: options.dedup_threshold,
        auto_torsions: options.auto_torsions,
        torsion_file_paths: options.torsion_file_paths.clone(),
        auto_include_bonds: options.auto_include_bonds.clone(),
        auto_exclude_bonds: options.auto_exclude_bonds.clone(),
        auto_include_patterns: options.auto_include_patterns.clone(),
        auto_exclude_patterns: options.auto_exclude_patterns.clone(),
        auto_include_atoms: options.auto_include_atoms.clone(),
        auto_exclude_atoms: options.auto_exclude_atoms.clone(),
        rotor_mode: options.rotor_mode,
        torsions: Vec::new(),
        auto_rotor_decisions,
        records: Vec::new(),
        dry_run: options.dry_run,
    }
}

fn gentor_no_torsion_message(
    options: &GentorOptions,
    auto_rotor_decisions: &[GentorAutoRotorDecision],
) -> String {
    let mut message = String::from("generate gentor found no torsions");
    if options.auto_torsions {
        let summary = auto_rotor_rejection_summary(auto_rotor_decisions);
        if summary.is_empty() {
            message.push_str("; no eligible central-bond candidates were detected");
        } else {
            message.push_str("; auto rotor rejections: ");
            message.push_str(&summary);
        }
        message.push_str(
            "; add explicit --torsion entries, use --rotor-mode simple, or adjust auto include/exclude filters",
        );
        if let Some(path) = &options.report_path {
            if !options.dry_run {
                message.push_str("; wrote diagnostic report ");
                message.push_str(&path.display().to_string());
            }
        }
        if let Some(path) = &options.rotor_audit_path {
            if !options.dry_run {
                message.push_str("; wrote rotor audit ");
                message.push_str(&path.display().to_string());
            }
        }
    } else {
        message.push_str("; add explicit --torsion entries or check the input geometry");
    }
    message
}

fn auto_rotor_rejection_summary(decisions: &[GentorAutoRotorDecision]) -> String {
    // Sort labels to keep stderr stable across platform hash seeds and future
    // traversal tweaks. The exact labels are part of the audit trail users see
    // when chemical rotor perception rejects every candidate.
    let mut counts = BTreeMap::<&str, usize>::new();
    for decision in decisions {
        if !decision.accepted {
            *counts.entry(decision.reason.as_str()).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .map(|(reason, count)| format!("{reason}={count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn gentor_report_text(result: &GentorResult) -> String {
    let torsions = result
        .torsions
        .iter()
        .map(Torsion::one_based_label)
        .collect::<Vec<_>>()
        .join(", ");
    let mut lines = vec![
        "SayukiClus gentor report".to_string(),
        format!("input: {}", result.input_path.display()),
        format!("output: {}", result.output_path.display()),
        format!(
            "angle_table: {}",
            result
                .angle_table_path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "rotor_audit: {}",
            result
                .rotor_audit_path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "off".to_string())
        ),
        format!("requested_frames: {}", result.requested_count),
        format!("accepted_frames: {}", result.frame_count),
        format!("attempts: {}", result.attempts),
        format!("rejected_collision: {}", result.rejected_collisions),
        format!("rejected_duplicate: {}", result.rejected_duplicates),
        format!(
            "rejected_geometry_duplicate: {}",
            result.rejected_geometry_duplicates
        ),
        format!("seed: {}", result.seed),
        format!("angle_step_deg: {:.6}", result.angle_step_deg),
        format!(
            "collision_min_distance: {:.6}",
            result.collision_min_distance
        ),
        format!(
            "dedup_threshold: {}",
            result
                .dedup_threshold
                .map(|threshold| format!("{:.6}", threshold))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!("auto_torsions: {}", result.auto_torsions),
        format!(
            "torsion_files: {}",
            path_list_label(&result.torsion_file_paths)
        ),
        format!(
            "auto_include_bonds: {}",
            bond_list_label(&result.auto_include_bonds)
        ),
        format!(
            "auto_exclude_bonds: {}",
            bond_list_label(&result.auto_exclude_bonds)
        ),
        format!(
            "auto_include_patterns: {}",
            gentor_pattern_list_label(&result.auto_include_patterns)
        ),
        format!(
            "auto_exclude_patterns: {}",
            gentor_pattern_list_label(&result.auto_exclude_patterns)
        ),
        format!(
            "auto_include_atoms: {}",
            atom_list_label(&result.auto_include_atoms)
        ),
        format!(
            "auto_exclude_atoms: {}",
            atom_list_label(&result.auto_exclude_atoms)
        ),
        format!("rotor_mode: {}", result.rotor_mode.as_str()),
        format!("torsions: {}", torsions),
    ];
    if result.auto_torsions {
        lines.push("auto_rotor_summary:".to_string());
        lines.extend(gentor_auto_rotor_summary_lines(
            &result.auto_rotor_decisions,
        ));
        lines.push("auto_rotor_decisions:".to_string());
        if result.auto_rotor_decisions.is_empty() {
            lines.push("  none".to_string());
        }
        for decision in &result.auto_rotor_decisions {
            lines.push(format!(
                "  bond={} elements={} status={} reason={} torsion={}",
                decision.central_bond.one_based_label(),
                decision.central_elements,
                if decision.accepted {
                    "accepted"
                } else {
                    "rejected"
                },
                decision.reason,
                decision
                    .torsion
                    .as_ref()
                    .map(Torsion::one_based_label)
                    .unwrap_or_else(|| "-".to_string())
            ));
        }
    }
    lines.push("frames:".to_string());
    for record in &result.records {
        let angles = record
            .angles_deg
            .iter()
            .map(|angle| format!("{:.6}", angle))
            .collect::<Vec<_>>()
            .join(",");
        lines.push(format!(
            "  frame={} attempt={} signature={} angles_deg={}",
            record.output_index, record.attempt, record.signature, angles
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn gentor_auto_rotor_summary_lines(decisions: &[GentorAutoRotorDecision]) -> Vec<String> {
    // The detailed decision list is the authoritative audit trail, but it is
    // intentionally verbose for larger molecules. Keep this summary derived
    // from the same immutable decisions so it cannot drift into a separate
    // rotor-selection rule or hide rejected candidates from the full report.
    let accepted = decisions
        .iter()
        .filter(|decision| decision.accepted)
        .count();
    let rejected = decisions.len().saturating_sub(accepted);
    let mut reason_counts = BTreeMap::<&str, usize>::new();
    for decision in decisions {
        *reason_counts.entry(decision.reason.as_str()).or_insert(0) += 1;
    }
    let reason_counts = if reason_counts.is_empty() {
        "none".to_string()
    } else {
        reason_counts
            .into_iter()
            .map(|(reason, count)| format!("{reason}={count}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    vec![
        format!(
            "  inspected={} accepted={} rejected={}",
            decisions.len(),
            accepted,
            rejected
        ),
        format!("  reason_counts: {reason_counts}"),
    ]
}

pub fn gentor_angle_table_text(result: &GentorResult) -> String {
    // The angle table is an audit/export companion to the XYZ comments. It
    // intentionally uses one column per resolved one-based torsion label so
    // users can compare frames, plot torsion distributions, or replay selected
    // angle sets without parsing free-form report text.
    let mut header = vec![
        "frame".to_string(),
        "attempt".to_string(),
        "signature".to_string(),
    ];
    header.extend(result.torsions.iter().map(Torsion::one_based_label));
    let mut lines = vec![header.join("\t")];
    for record in &result.records {
        let mut row = vec![
            record.output_index.to_string(),
            record.attempt.to_string(),
            record.signature.clone(),
        ];
        row.extend(record.angles_deg.iter().map(|angle| format!("{angle:.6}")));
        lines.push(row.join("\t"));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn gentor_rotor_audit_tsv_text(result: &GentorResult) -> String {
    // The prose report is fine for small molecules, but automatic perception
    // can inspect many central bonds in RDKit-like or chemical modes. This TSV
    // keeps the same one-based labels machine-readable without changing which
    // rotors are accepted.
    let mut lines = vec!["central_bond\telements\taccepted\treason\ttorsion".to_string()];
    for decision in &result.auto_rotor_decisions {
        lines.push(format!(
            "{}\t{}\t{}\t{}\t{}",
            decision.central_bond.one_based_label(),
            decision.central_elements,
            decision.accepted,
            decision.reason,
            decision
                .torsion
                .as_ref()
                .map(Torsion::one_based_label)
                .unwrap_or_else(|| "-".to_string())
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn bond_list_label(bonds: &[BondSpec]) -> String {
    if bonds.is_empty() {
        "off".to_string()
    } else {
        bonds
            .iter()
            .map(BondSpec::one_based_label)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn atom_list_label(atoms: &[usize]) -> String {
    if atoms.is_empty() {
        "off".to_string()
    } else {
        atoms
            .iter()
            .map(|atom| (atom + 1).to_string())
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn path_list_label(paths: &[PathBuf]) -> String {
    if paths.is_empty() {
        "off".to_string()
    } else {
        paths
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn validate_gentor_scalar_options(options: &GentorOptions) -> Result<()> {
    if options.torsions.is_empty()
        && options.torsion_file_paths.is_empty()
        && !options.auto_torsions
    {
        return Err(SayukiError::new(
            "generate gentor requires at least one --torsion 1-2-3-4, --torsion-file <PATH>, or --auto-torsions",
        ));
    }
    if options.count == 0 {
        return Err(SayukiError::new("--count must be greater than zero"));
    }
    if !options.collision_min_distance.is_finite() || options.collision_min_distance < 0.0 {
        return Err(SayukiError::new(
            "--collision-min-distance must be a non-negative number",
        ));
    }
    if let Some(threshold) = options.dedup_threshold {
        if !threshold.is_finite() || threshold < 0.0 {
            return Err(SayukiError::new(
                "--dedup-thresh must be a non-negative number",
            ));
        }
    }
    let bins = angle_bins(options.angle_step_deg)?;
    if let Some(max_attempts) = options.max_attempts {
        if max_attempts < options.count {
            return Err(SayukiError::new(
                "--max-attempts must be at least as large as --count",
            ));
        }
    }
    if bins == 0 {
        return Err(SayukiError::new("--angle-step produced no angle bins"));
    }
    Ok(())
}

fn gentor_pattern_list_label(patterns: &[GentorBondPattern]) -> String {
    if patterns.is_empty() {
        "off".to_string()
    } else {
        patterns
            .iter()
            .map(GentorBondPattern::label)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn validate_torsion_combinations(options: &GentorOptions, torsion_count: usize) -> Result<()> {
    if torsion_count == 0 {
        return Err(SayukiError::new(
            "generate gentor found no torsions; add explicit --torsion entries or check the input geometry",
        ));
    }
    let bins = angle_bins(options.angle_step_deg)?;
    let mut combinations = 1usize;
    for _ in 0..torsion_count {
        combinations = combinations.saturating_mul(bins);
    }
    if options.count > combinations {
        return Err(SayukiError::new(format!(
            "--count {} exceeds {} unique torsion angle combination(s) from --angle-step {}",
            options.count, combinations, options.angle_step_deg
        )));
    }
    Ok(())
}

fn resolve_gentor_torsions(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    options: &GentorOptions,
    files: &dyn GeneratorFiles,
) -> Result<(Vec<Torsion>, Vec<GentorAutoRotorDecision>)> {
    let mut torsions = options.torsions.clone();
    for path in &options.torsion_file_paths {
        let mut parsed = parse_torsion_file(path, files)?;
        torsions.append(&mut parsed);
    }
    let mut seen = torsions
        .iter()
        .map(Torsion::atoms)
        .collect::<HashSet<[usize; 4]>>();
    let mut decisions = Vec::new();
    if options.auto_torsions {
        decisions =
            auto_rotor_decisions_from_bonds(frame, bonds, options.rotor_mode, Some(options))?;
        for decision in &mut decisions {
            let Some(torsion) = decision.torsion.clone() else {
                continue;
            };
            if !decision.accepted {
                continue;
            }
            if seen.insert(torsion.atoms()) {
                torsions.push(torsion);
            } else {
                decision.accepted = false;
                decision.reason = "duplicate-torsion".to_string();
            }
        }
    }
    let mut final_seen = HashSet::new();
    torsions.retain(|torsion| final_seen.insert(torsion.atoms()));
    Ok((torsions, decisions))
}

fn auto_filter_rejection_reason(
    frame: &Frame,
    torsion: &Torsion,
    options: &GentorOptions,
) -> Option<&'static str> {
    let central_bond = torsion.central_bond();
    if !options.auto_include_bonds.is_empty()
        && !options
            .auto_include_bonds
            .iter()
            .any(|bond| bond == &central_bond)
    {
        return Some("not-included-bond");
    }
    if options
        .auto_exclude_bonds
        .iter()
        .any(|bond| bond == &central_bond)
    {
        return Some("excluded-bond");
    }
    if !options.auto_include_patterns.is_empty()
        && !options.auto_include_patterns.iter().any(|pattern| {
            pattern.matches(
                &frame.atoms[central_bond.atoms[0]],
                &frame.atoms[central_bond.atoms[1]],
            )
        })
    {
        return Some("not-included-pattern");
    }
    if options.auto_exclude_patterns.iter().any(|pattern| {
        pattern.matches(
            &frame.atoms[central_bond.atoms[0]],
            &frame.atoms[central_bond.atoms[1]],
        )
    }) {
        return Some("excluded-pattern");
    }
    if !options.auto_include_atoms.is_empty()
        && !central_bond
            .atoms
            .iter()
            .any(|atom| options.auto_include_atoms.contains(atom))
    {
        return Some("not-included-atom");
    }
    if central_bond
        .atoms
        .iter()
        .any(|atom| options.auto_exclude_atoms.contains(atom))
    {
        return Some("excluded-atom");
    }
    None
}

pub fn detect_rotatable_torsions(frame: &Frame) -> Result<Vec<Torsion>> {
    detect_rotatable_torsions_with_mode(frame, RotorMode::Simple)
}

pub fn detect_rotatable_torsions_with_mode(
    frame: &Frame,
    rotor_mode: RotorMode,
) -> Result<Vec<Torsion>> {
    let bonds = infer_bonds(frame);
    detect_rotatable_torsions_from_bonds(frame, &bonds, rotor_mode)
}

/// Every heavy-atom bond the automatic rotor search inspects, with its decision
/// under `rotor_mode`: the bonds a page offers to click, the accepted ones as
/// suggestions. Same labels as the gentor report's `auto_rotor_decisions`.
pub fn rotor_decisions(
    frame: &Frame,
    rotor_mode: RotorMode,
) -> Result<Vec<GentorAutoRotorDecision>> {
    let bonds = infer_bonds(frame);
    auto_rotor_decisions_from_bonds(frame, &bonds, rotor_mode, None)
}

/// The torsion that turns about the bond between 0-based atoms `left` and `right`,
/// as a person picked it by clicking the bond rather than typing four atom
/// numbers. The end atoms are chosen as the automatic search chooses them,
/// heavy neighbours first. Any bond may be picked, including one the chemical
/// filters would not suggest, except a bond the generator cannot turn: one that
/// is not a bond in its graph, one in a ring, and one with nothing beyond it.
pub fn torsion_for_bond(frame: &Frame, left: usize, right: usize) -> Result<Torsion> {
    // Lower atom first, as the automatic search orders a bond, so a bond gives
    // the same torsion whichever end was clicked first.
    let (left, right) = (left.min(right), left.max(right));
    let count = frame.atoms.len();
    if left >= count || right >= count || left == right {
        return Err(SayukiError::new(format!(
            "atoms {} and {} are not two atoms of this {count}-atom structure",
            left + 1,
            right + 1
        )));
    }
    let label = format!(
        "{}{}-{}{}",
        frame.atoms[left].symbol.trim(),
        left + 1,
        frame.atoms[right].symbol.trim(),
        right + 1
    );
    let bonds = infer_bonds(frame);
    if !bonds[left].contains(&right) {
        return Err(SayukiError::new(format!(
            "{label} is not a bond the generator sees in this geometry"
        )));
    }
    if connected_without_edge(&bonds, left, right, (left, right)) {
        return Err(SayukiError::new(format!(
            "{label} is in a ring, so turning it would break the ring"
        )));
    }
    let (Some(a), Some(d)) = (
        preferred_torsion_endpoint(frame, &bonds, left, right),
        preferred_torsion_endpoint(frame, &bonds, right, left),
    ) else {
        return Err(SayukiError::new(format!(
            "{label} has nothing beyond one of its atoms, so turning it changes nothing"
        )));
    };
    Ok(Torsion {
        atoms: [a, left, right, d],
    })
}

fn detect_rotatable_torsions_from_bonds(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    rotor_mode: RotorMode,
) -> Result<Vec<Torsion>> {
    Ok(
        auto_rotor_decisions_from_bonds(frame, bonds, rotor_mode, None)?
            .into_iter()
            .filter(|decision| decision.accepted)
            .filter_map(|decision| decision.torsion)
            .collect(),
    )
}

fn auto_rotor_decision(
    frame: &Frame,
    central_bond: BondSpec,
    accepted: bool,
    reason: &str,
    torsion: Option<Torsion>,
) -> GentorAutoRotorDecision {
    let [left, right] = central_bond.atoms;
    GentorAutoRotorDecision {
        central_bond,
        central_elements: format!(
            "{}-{}",
            frame.atoms[left].symbol.trim(),
            frame.atoms[right].symbol.trim()
        ),
        accepted,
        reason: reason.to_string(),
        torsion,
    }
}

fn auto_rotor_decisions_from_bonds(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    rotor_mode: RotorMode,
    options: Option<&GentorOptions>,
) -> Result<Vec<GentorAutoRotorDecision>> {
    let mut torsions = Vec::new();
    for b in 0..frame.atoms.len() {
        if is_hydrogen(&frame.atoms[b]) {
            continue;
        }
        let mut neighbors = bonds[b].iter().copied().collect::<Vec<_>>();
        neighbors.sort_unstable();
        for c in neighbors {
            if b >= c || is_hydrogen(&frame.atoms[c]) {
                continue;
            }
            let central_bond = BondSpec::new_zero_based(b, c);
            // Auto-rotor decisions are part of the report contract, not only
            // an implementation detail. Keep these reason labels stable and
            // prefer adding new labels over changing existing meanings; users
            // rely on them to understand why a generated torsion set differs
            // from their chemical expectation.
            if connected_without_edge(bonds, b, c, (b, c)) {
                torsions.push(auto_rotor_decision(
                    frame,
                    central_bond,
                    false,
                    "ring-bond",
                    None,
                ));
                continue;
            }
            if matches!(rotor_mode, RotorMode::RdkitLike | RotorMode::RdkitStrict)
                && !has_heavy_torsion_endpoint_on_both_sides(frame, bonds, b, c)
            {
                torsions.push(auto_rotor_decision(
                    frame,
                    central_bond,
                    false,
                    "rdkit-like-terminal-heavy-degree",
                    None,
                ));
                continue;
            }
            if rotor_mode == RotorMode::RdkitStrict {
                if let Some(reason) = rdkit_strict_rotor_restriction_reason(frame, bonds, b, c) {
                    torsions.push(auto_rotor_decision(
                        frame,
                        central_bond,
                        false,
                        &format!("rdkit-strict-{}", reason),
                        None,
                    ));
                    continue;
                }
            }
            if rotor_mode == RotorMode::Chemical {
                if let Some(reason) = chemical_rotor_restriction_reason(frame, bonds, b, c) {
                    torsions.push(auto_rotor_decision(
                        frame,
                        central_bond,
                        false,
                        &format!("chemical-{}", reason),
                        None,
                    ));
                    continue;
                }
            }
            let left = preferred_torsion_endpoint(frame, bonds, b, c);
            let right = preferred_torsion_endpoint(frame, bonds, c, b);
            let (Some(a), Some(d)) = (left, right) else {
                torsions.push(auto_rotor_decision(
                    frame,
                    central_bond,
                    false,
                    "missing-endpoint",
                    None,
                ));
                continue;
            };
            let torsion = Torsion {
                atoms: [a, b, c, d],
            };
            if let Some(options) = options {
                if let Some(reason) = auto_filter_rejection_reason(frame, &torsion, options) {
                    torsions.push(auto_rotor_decision(
                        frame,
                        central_bond,
                        false,
                        reason,
                        Some(torsion),
                    ));
                    continue;
                }
            }
            torsions.push(auto_rotor_decision(
                frame,
                central_bond,
                true,
                "accepted",
                Some(torsion),
            ));
        }
    }
    Ok(torsions)
}

fn has_heavy_torsion_endpoint_on_both_sides(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    left: usize,
    right: usize,
) -> bool {
    // This is the native approximation of RDKit's common rotatable-bond SMARTS
    // guard that avoids degree-1 endpoints. SayukiClus starts from Cartesian
    // coordinates with explicit hydrogens and no bond-order table, so we express
    // the invariant in graph terms: both atoms on the candidate central bond
    // must have at least one non-hydrogen neighbor outside the central bond.
    // That keeps butane-like internal C-C rotors while skipping terminal
    // methyl/hetero caps whose torsion would be defined mainly by hydrogens.
    has_heavy_torsion_endpoint(frame, bonds, left, right)
        && has_heavy_torsion_endpoint(frame, bonds, right, left)
}

fn has_heavy_torsion_endpoint(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    center: usize,
    excluded: usize,
) -> bool {
    bonds[center]
        .iter()
        .copied()
        .any(|neighbor| neighbor != excluded && !is_hydrogen(&frame.atoms[neighbor]))
}

fn rdkit_strict_rotor_restriction_reason(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    left: usize,
    right: usize,
) -> Option<&'static str> {
    // RDKit is BSD-3-Clause open source, but SayukiClus keeps this path as an
    // original Rust implementation rather than vendoring RDKit code. RDKit's
    // strict rotatable-bond counter starts from the same non-terminal heavy-atom
    // idea as the common Lipinski SMARTS, then subtracts several
    // medicinal-chemistry patterns such as amide C-N, haloalkyl caps, and
    // tert-butyl caps. SayukiClus only has Cartesian coordinates and an
    // inferred graph here, not RDKit's SMARTS engine, implicit hydrogen model,
    // formal charges, aromatic flags, or bond-order table. The checks below
    // therefore preserve the user-visible intent where it is stable in a
    // geometry-only graph, and deliberately leave harder SMARTS-only details to
    // explicit torsion files produced by RDKit itself.
    if is_acyl_hetero_bond(frame, bonds, left, right) {
        return Some("amide-like");
    }
    if is_trihalomethyl_cap(frame, bonds, left, right)
        || is_trihalomethyl_cap(frame, bonds, right, left)
    {
        return Some("trihalomethyl-cap");
    }
    if is_tert_butyl_cap(frame, bonds, left, right) || is_tert_butyl_cap(frame, bonds, right, left)
    {
        return Some("tert-butyl-cap");
    }
    None
}

fn is_trihalomethyl_cap(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    center: usize,
    excluded: usize,
) -> bool {
    if !is_element(&frame.atoms[center], "C") {
        return false;
    }
    let mut fluorine = 0usize;
    let mut chlorine = 0usize;
    let mut bromine = 0usize;
    for neighbor in bonds[center].iter().copied().filter(|idx| *idx != excluded) {
        if is_element(&frame.atoms[neighbor], "F") {
            fluorine += 1;
        } else if is_element(&frame.atoms[neighbor], "Cl") {
            chlorine += 1;
        } else if is_element(&frame.atoms[neighbor], "Br") {
            bromine += 1;
        }
    }
    fluorine >= 3 || chlorine >= 3 || bromine >= 3
}

fn is_tert_butyl_cap(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    center: usize,
    excluded: usize,
) -> bool {
    if !is_element(&frame.atoms[center], "C") {
        return false;
    }
    let terminal_methyl_neighbors = bonds[center]
        .iter()
        .copied()
        .filter(|idx| *idx != excluded)
        .filter(|idx| is_terminal_methyl_like(frame, bonds, *idx, center))
        .count();
    terminal_methyl_neighbors >= 3
}

fn is_terminal_methyl_like(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    atom: usize,
    parent: usize,
) -> bool {
    // RDKit can ask directly for CH3 in a valence-aware molecule. Coordinate
    // inputs frequently omit hydrogens or contain slightly stretched bonds, so
    // the native approximation treats a carbon with no other heavy continuation
    // as a terminal methyl-like substituent. This is intentionally used only
    // inside the tert-butyl cap rule, where the three-terminal-carbon pattern is
    // more reliable than a single isolated methyl guess.
    is_element(&frame.atoms[atom], "C")
        && !has_heavy_torsion_endpoint(frame, bonds, atom, parent)
        && bonds[atom].contains(&parent)
}

fn chemical_rotor_restriction_reason(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    left: usize,
    right: usize,
) -> Option<&'static str> {
    // Chemical mode is a conservative guardrail over the simple graph rotor
    // heuristic, not a SMARTS engine. The checks below intentionally reject
    // central bonds that usually have partial multiple-bond, coordination, or
    // aromatic-boundary character. Explicit `--torsion` entries remain the
    // user's escape hatch when this lightweight chemistry is too conservative.
    //
    // Keep the order stable because the first matching reason becomes the
    // user-visible report label. Short bonds and metal coordination are broad
    // structural signals, so they run before more specific acyl/conjugation
    // labels that would otherwise produce noisier diagnostics.
    if is_short_bond(frame, left, right) {
        return Some("short-bond");
    }
    if is_metal_coordination_bond(frame, left, right) {
        return Some("direct-metal-coordination");
    }
    if is_metal_adjacent_coordination_bond(frame, bonds, left, right) {
        return Some("metal-bound-donor");
    }
    if is_acyl_hetero_bond(frame, bonds, left, right) {
        return Some("acyl-hetero-bond");
    }
    if is_conjugated_bridge(frame, bonds, left, right) {
        return Some("conjugated-bridge");
    }
    if is_biaryl_bond(frame, bonds, left, right) {
        return Some("biaryl-bridge");
    }
    if is_aromatic_boundary_bond(frame, bonds, left, right) {
        return Some("aromatic-boundary");
    }
    None
}

fn is_short_bond(frame: &Frame, left: usize, right: usize) -> bool {
    let reference =
        covalent_radius(&frame.atoms[left].symbol) + covalent_radius(&frame.atoms[right].symbol);
    distance(&frame.atoms[left], &frame.atoms[right]) < reference * SHORT_BOND_RATIO
}

fn is_metal_coordination_bond(frame: &Frame, left: usize, right: usize) -> bool {
    is_metal_atom(&frame.atoms[left]) || is_metal_atom(&frame.atoms[right])
}

fn is_metal_adjacent_coordination_bond(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    left: usize,
    right: usize,
) -> bool {
    // A ligand donor atom bound to a metal often makes the adjacent donor-C/P/S
    // bond a poor blind rotor even when the tested central bond itself does
    // not include the metal. This first-pass rule prevents auto torsion from
    // tearing apart obvious coordination motifs; users can still force a
    // chemically meaningful ligand torsion explicitly.
    is_metal_bound_donor_atom(frame, bonds, left) || is_metal_bound_donor_atom(frame, bonds, right)
}

fn is_metal_bound_donor_atom(frame: &Frame, bonds: &[HashSet<usize>], atom: usize) -> bool {
    is_coordination_donor_atom(&frame.atoms[atom])
        && bonds[atom]
            .iter()
            .copied()
            .any(|neighbor| is_metal_atom(&frame.atoms[neighbor]))
}

fn is_coordination_donor_atom(atom: &Atom) -> bool {
    matches!(
        atom.symbol.trim().to_ascii_uppercase().as_str(),
        "N" | "O" | "P" | "S"
    )
}

fn is_acyl_hetero_bond(frame: &Frame, bonds: &[HashSet<usize>], left: usize, right: usize) -> bool {
    // Approximate amide/ester/thioester protection without a bond-order model:
    // if a carbon is close enough to an oxygen to look like C=O, do not auto
    // rotate its neighboring N/O/S bond. This catches the common partial
    // double-bond case while leaving explicit torsions available for unusual
    // chemistry.
    is_carbonyl_carbon_to_hetero(frame, bonds, left, right)
        || is_carbonyl_carbon_to_hetero(frame, bonds, right, left)
}

fn is_carbonyl_carbon_to_hetero(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    carbon: usize,
    hetero: usize,
) -> bool {
    if !is_element(&frame.atoms[carbon], "C") || !is_acyl_hetero_atom(&frame.atoms[hetero]) {
        return false;
    }
    bonds[carbon].iter().copied().any(|neighbor| {
        neighbor != hetero
            && is_element(&frame.atoms[neighbor], "O")
            && distance(&frame.atoms[carbon], &frame.atoms[neighbor]) <= CARBONYL_CO_MAX
    })
}

fn is_acyl_hetero_atom(atom: &Atom) -> bool {
    is_element(atom, "N") || is_element(atom, "O") || is_element(atom, "S")
}

fn is_conjugated_bridge(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    left: usize,
    right: usize,
) -> bool {
    // Butadiene-like single bonds are inferred by asking whether both atoms on
    // the central bond have a short pi-like neighbor outside the central bond.
    // This is intentionally cheaper than aromaticity/bond-order assignment and
    // prefers rejecting suspicious automatic rotors over creating many poor
    // conjugation-breaking seeds.
    has_pi_neighbor(frame, bonds, left, right) && has_pi_neighbor(frame, bonds, right, left)
}

fn is_biaryl_bond(frame: &Frame, bonds: &[HashSet<usize>], left: usize, right: usize) -> bool {
    is_aromatic_ring_atom(frame, bonds, left) && is_aromatic_ring_atom(frame, bonds, right)
}

fn is_aromatic_boundary_bond(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    left: usize,
    right: usize,
) -> bool {
    // Aromatic-boundary protection is deliberately directional. It rejects an
    // aromatic atom bonded to a hetero atom or another pi-capable substituent,
    // but it keeps ordinary aryl-alkyl single bonds as useful conformer
    // rotors. That boundary is important for user trust: anisole-like C-O and
    // aryl-vinyl bonds are usually bad blind rotors, while ethylbenzene-like
    // C-C bonds are often exactly what users expect gentor to vary.
    is_aromatic_boundary_direction(frame, bonds, left, right)
        || is_aromatic_boundary_direction(frame, bonds, right, left)
}

fn is_aromatic_boundary_direction(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    aromatic: usize,
    partner: usize,
) -> bool {
    if !is_aromatic_ring_atom(frame, bonds, aromatic)
        || is_aromatic_ring_atom(frame, bonds, partner)
    {
        return false;
    }
    is_hetero_atom(&frame.atoms[partner]) || has_pi_neighbor(frame, bonds, partner, aromatic)
}

fn is_aromatic_ring_atom(frame: &Frame, bonds: &[HashSet<usize>], atom: usize) -> bool {
    // This is a geometry-only aromatic-ring approximation. We look for a
    // 5/6-membered pi-capable cycle with short pi-like edges, then fall back to
    // a looser stretched-ring check below. The goal is stable rotor filtering
    // for common hand-built structures, not complete aromatic perception.
    if !is_pi_capable_atom(&frame.atoms[atom]) {
        return false;
    }
    let mut neighbors = bonds[atom]
        .iter()
        .copied()
        .filter(|neighbor| {
            is_pi_capable_atom(&frame.atoms[*neighbor]) && is_pi_like_bond(frame, atom, *neighbor)
        })
        .collect::<Vec<_>>();
    neighbors.sort_unstable();

    for (left_idx, &left) in neighbors.iter().enumerate() {
        for &right in &neighbors[(left_idx + 1)..] {
            if let Some(path_len) = shortest_path_without_atom(bonds, left, right, atom) {
                let ring_size = path_len + 2;
                if (5..=6).contains(&ring_size) {
                    return true;
                }
            }
        }
    }
    is_loose_aromatic_ring_atom(frame, bonds, atom)
}

fn is_loose_aromatic_ring_atom(frame: &Frame, bonds: &[HashSet<usize>], atom: usize) -> bool {
    let mut neighbors = bonds[atom]
        .iter()
        .copied()
        .filter(|neighbor| {
            is_pi_capable_atom(&frame.atoms[*neighbor])
                && is_loose_aromatic_candidate_bond(frame, atom, *neighbor)
        })
        .collect::<Vec<_>>();
    neighbors.sort_unstable();

    for (left_idx, &left) in neighbors.iter().enumerate() {
        for &right in &neighbors[(left_idx + 1)..] {
            if !is_pi_like_bond(frame, atom, left) && !is_pi_like_bond(frame, atom, right) {
                continue;
            }
            if path_supports_loose_aromatic_ring(frame, bonds, left, right, atom) {
                return true;
            }
        }
    }
    false
}

fn is_loose_aromatic_candidate_bond(frame: &Frame, left: usize, right: usize) -> bool {
    let reference =
        covalent_radius(&frame.atoms[left].symbol) + covalent_radius(&frame.atoms[right].symbol);
    distance(&frame.atoms[left], &frame.atoms[right]) < reference * AROMATIC_LOOSE_BOND_RATIO
}

fn path_supports_loose_aromatic_ring(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    start: usize,
    target: usize,
    excluded_atom: usize,
) -> bool {
    let mut visited = vec![[false; 2]; bonds.len()];
    let mut queue = VecDeque::new();
    visited[excluded_atom] = [true; 2];
    visited[start][0] = true;
    queue.push_back((start, 0usize, false));
    while let Some((atom, depth, has_strict_pi_bond)) = queue.pop_front() {
        if atom == target {
            let ring_size = depth + 2;
            if (5..=6).contains(&ring_size) && has_strict_pi_bond {
                return true;
            }
            continue;
        }
        for &next in &bonds[atom] {
            if !is_pi_capable_atom(&frame.atoms[next])
                || !is_loose_aromatic_candidate_bond(frame, atom, next)
            {
                continue;
            }
            let next_has_strict = has_strict_pi_bond || is_pi_like_bond(frame, atom, next);
            let state = usize::from(next_has_strict);
            if visited[next][state] {
                continue;
            }
            visited[next][state] = true;
            queue.push_back((next, depth + 1, next_has_strict));
        }
    }
    false
}

fn is_pi_like_bond(frame: &Frame, left: usize, right: usize) -> bool {
    let reference =
        covalent_radius(&frame.atoms[left].symbol) + covalent_radius(&frame.atoms[right].symbol);
    distance(&frame.atoms[left], &frame.atoms[right]) < reference * AROMATIC_BOND_RATIO
}

fn has_pi_neighbor(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    center: usize,
    excluded: usize,
) -> bool {
    bonds[center].iter().copied().any(|neighbor| {
        neighbor != excluded
            && !is_hydrogen(&frame.atoms[neighbor])
            && is_short_bond(frame, center, neighbor)
    })
}

fn preferred_torsion_endpoint(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    center: usize,
    excluded: usize,
) -> Option<usize> {
    let mut candidates = bonds[center]
        .iter()
        .copied()
        .filter(|idx| *idx != excluded)
        .collect::<Vec<_>>();
    candidates.sort_by_key(|idx| {
        (
            is_hydrogen(&frame.atoms[*idx]),
            usize::MAX - bonds[*idx].len(),
            *idx,
        )
    });
    candidates.first().copied()
}

fn validate_torsions(frame: &Frame, torsions: &[Torsion]) -> Result<()> {
    for torsion in torsions {
        for index in torsion.atoms {
            if index >= frame.atoms.len() {
                return Err(SayukiError::new(format!(
                    "torsion {} references atom {}, but input has only {} atom(s)",
                    torsion.one_based_label(),
                    index + 1,
                    frame.atoms.len()
                )));
            }
        }
        let axis = vector_between(
            &frame.atoms[torsion.atoms[1]],
            &frame.atoms[torsion.atoms[2]],
        );
        if norm(axis) < AXIS_EPSILON {
            return Err(SayukiError::new(format!(
                "torsion {} has a zero-length central axis",
                torsion.one_based_label()
            )));
        }
    }
    Ok(())
}

fn validate_bond_specs(frame: &Frame, bonds: &[BondSpec], label: &str) -> Result<()> {
    for bond in bonds {
        for index in bond.atoms {
            if index >= frame.atoms.len() {
                return Err(SayukiError::new(format!(
                    "{} references atom {}, but input has only {} atom(s)",
                    label,
                    index + 1,
                    frame.atoms.len()
                )));
            }
        }
    }
    Ok(())
}

fn validate_atom_indices(frame: &Frame, atoms: &[usize], label: &str) -> Result<()> {
    for index in atoms {
        if *index >= frame.atoms.len() {
            return Err(SayukiError::new(format!(
                "{} references atom {}, but input has only {} atom(s)",
                label,
                index + 1,
                frame.atoms.len()
            )));
        }
    }
    Ok(())
}

fn angle_bins(angle_step_deg: f64) -> Result<usize> {
    if !angle_step_deg.is_finite() || angle_step_deg <= 0.0 || angle_step_deg > 360.0 {
        return Err(SayukiError::new(
            "--angle-step must be a number in the range (0, 360]",
        ));
    }
    let bins = (360.0 / angle_step_deg).round();
    if bins < 1.0 || (bins * angle_step_deg - 360.0).abs() > 1.0e-6 {
        return Err(SayukiError::new(
            "--angle-step must divide 360 degrees exactly, e.g. 60, 90, 120, or 180",
        ));
    }
    Ok(bins as usize)
}

// `source_frame` is what later stages align frames by, and `run` keeps a value it
// finds, so each generated frame needs its own: a constant here would make `thermo
// combine` refuse the whole ensemble as duplicates.
fn gentor_comment(
    index: usize,
    options: &GentorOptions,
    torsions: &[Torsion],
    angles_deg: &[f64],
    base: &Frame,
) -> String {
    let torsions = torsions
        .iter()
        .map(Torsion::one_based_label)
        .collect::<Vec<_>>()
        .join(",");
    let angles = angles_deg
        .iter()
        .map(|angle| format!("{:.6}", angle))
        .collect::<Vec<_>>()
        .join(",");
    let spin_prefix = base
        .charge
        .zip(base.multiplicity)
        .map(|(charge, multiplicity)| format!("{} {} ", charge, multiplicity))
        .unwrap_or_default();
    let original_comment = if base.comment.trim().is_empty() {
        String::new()
    } else {
        format!(
            " original_comment='{}'",
            base.comment.trim().replace('\'', "\\'")
        )
    };
    let dedup_comment = options
        .dedup_threshold
        .map(|threshold| format!(" gentor_dedup_thresh={:.6}", threshold))
        .unwrap_or_default();
    let torsion_file_comment = if options.torsion_file_paths.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_torsion_files='{}'",
            path_list_label(&options.torsion_file_paths).replace('\'', "\\'")
        )
    };
    let include_comment = if options.auto_include_bonds.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_include_bonds='{}'",
            options
                .auto_include_bonds
                .iter()
                .map(BondSpec::one_based_label)
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    let exclude_comment = if options.auto_exclude_bonds.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_exclude_bonds='{}'",
            options
                .auto_exclude_bonds
                .iter()
                .map(BondSpec::one_based_label)
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    let include_pattern_comment = if options.auto_include_patterns.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_include_patterns='{}'",
            gentor_pattern_list_label(&options.auto_include_patterns)
        )
    };
    let exclude_pattern_comment = if options.auto_exclude_patterns.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_exclude_patterns='{}'",
            gentor_pattern_list_label(&options.auto_exclude_patterns)
        )
    };
    let include_atoms_comment = if options.auto_include_atoms.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_include_atoms='{}'",
            atom_list_label(&options.auto_include_atoms)
        )
    };
    let exclude_atoms_comment = if options.auto_exclude_atoms.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_exclude_atoms='{}'",
            atom_list_label(&options.auto_exclude_atoms)
        )
    };
    format!(
        "{}generator=gentor gentor_index={} source_frame={} seed={} gentor_angle_step={:.6} gentor_collision_min={:.6} gentor_rotor_mode={} gentor_torsions='{}' gentor_angles='{}'{}{}{}{}{}{}{}{}{}",
        spin_prefix,
        index,
        index,
        options.seed,
        options.angle_step_deg,
        options.collision_min_distance,
        options.rotor_mode.as_str(),
        torsions,
        angles,
        dedup_comment,
        torsion_file_comment,
        include_comment,
        exclude_comment,
        include_pattern_comment,
        exclude_pattern_comment,
        include_atoms_comment,
        exclude_atoms_comment,
        original_comment
    )
}
