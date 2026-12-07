use sayuki_core::Result;
use sayuki_engine::isostat::{
    planned_sweep_grid, run_isostat_outputs, summary_table, write_report, IsostatOptions,
    IsostatOutputs, IsostatResult, IsostatRun, TopologyMode, DEFAULT_TEMPERATURE_K,
};
use sayuki_engine::run::{RunBatchMode, RunBatchResult, RunOptions};
use sayuki_engine::sample::SampleSplitOutput;
use std::path::Path;

// This module owns text that is printed after an already-planned CLI action.
// Keeping it out of command execution makes the next split safer: command
// modules can return domain results, while this layer preserves the exact
// stdout contract that shell wrappers, smoke tests, and users already see.
pub(crate) fn format_frame_indices(indices: &[usize]) -> String {
    indices
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

pub(crate) fn format_one_based_atoms(atoms: &[usize]) -> String {
    atoms
        .iter()
        .map(|atom| (atom + 1).to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

// Scheduler modes intentionally print a follow-up command instead of pretending
// the run is complete. Slurm/PBS array jobs are asynchronous, so users must
// collect frame directories later before isostat or workflow can continue.
pub(crate) fn print_run_batch_result(result: &RunBatchResult, options: &RunOptions) {
    print_run_batch_lines(result, options);
    print_scheduler_collect_hint(result, options);
}

// The lines `print_run_batch_result` prints before its follow-up command. Project
// stages print these and then name their own production command instead.
pub(crate) fn print_run_batch_lines(result: &RunBatchResult, options: &RunOptions) {
    match result.mode {
        RunBatchMode::LocalCompleted | RunBatchMode::SchedulerCollected => {
            let reused = result.runs.iter().filter(|run| run.reused).count();
            println!("Completed {} frame job(s)", result.runs.len());
            if reused > 0 {
                println!("Reused {} completed frame job(s)", reused);
            }
            println!("Workdir {}", result.work_root.display());
            println!("Wrote {}", options.output_path.display());
        }
        RunBatchMode::SchedulerPrepared | RunBatchMode::SchedulerSubmitted => {
            println!(
                "Prepared {} {} frame task(s)",
                result.runs.len(),
                options.scheduler.as_str()
            );
            println!("Workdir {}", result.work_root.display());
            if let Some(path) = &result.submit_script {
                println!("Wrote submit script {}", path.display());
            }
            if let Some(command) = &result.submit_command {
                println!("Submit command: {}", command);
            }
            if let Some(output) = &result.submit_output {
                let trimmed = output.trim();
                if !trimmed.is_empty() {
                    println!("Submit output: {}", trimmed);
                }
            }
        }
    }
}

// The long form is the one command that collects a bare `run` or `workflow`
// directory, so those commands keep printing it word for word.
pub(crate) fn print_scheduler_collect_hint(result: &RunBatchResult, options: &RunOptions) {
    if matches!(
        result.mode,
        RunBatchMode::SchedulerPrepared | RunBatchMode::SchedulerSubmitted
    ) {
        println!(
            "After the array finishes, collect with: sayukiclus dev run --scheduler {} --scheduler-collect --workdir {} -i {} -o {}",
            options.scheduler.as_str(),
            result.work_root.display(),
            options.input_path.display(),
            options.output_path.display()
        );
    }
}

// CREST "both" collection can create extra conformer/rotamer files. Keep these
// lines centralized so sample and workflow report split outputs the same way.
pub(crate) fn print_sample_split_outputs(outputs: &[SampleSplitOutput]) {
    for output in outputs {
        println!("Wrote {} {}", output.kind.as_str(), output.path.display());
    }
}

// Dry-run output is part of the config-first UX: users should be able to review
// thresholds and paths without creating work directories. Mirror every isostat
// option that changes filtering behavior, but avoid dumping defaults that would
// make the plan hard to scan.
pub(crate) fn print_isostat_plan(
    input: &Path,
    output: &Path,
    report_output: Option<&Path>,
    options: &IsostatOptions,
    outputs: &IsostatOutputs,
) -> Result<()> {
    outputs.validate(input, output, report_output)?;
    println!(
        "Dry run: isostat would read {} and write {}",
        input.display(),
        output.display()
    );
    println!(
        "Isostat thresholds: geometry={} Angstrom, energy={} kcal/mol, T={} K",
        options.geom_threshold,
        options.planned_energy_threshold(),
        options.temperature.unwrap_or(DEFAULT_TEMPERATURE_K)
    );
    println!("Isostat mode: {}", options.mode.as_str());
    if let Some(unit) = options.energy_unit {
        println!("Isostat input energy unit: {}", unit.as_str());
    }
    if let Some(window) = options.energy_window_kcal {
        println!("Isostat energy window: {} kcal/mol", window);
    }
    if let Some(threshold) = options.planned_rmsd_threshold() {
        println!("Isostat RMSD threshold: {} Angstrom", threshold);
    }
    if let Some(atoms) = &options.subrmsd_atoms {
        let atom_list = atoms
            .iter()
            .map(|index| (index + 1).to_string())
            .collect::<Vec<_>>()
            .join(",");
        println!("Isostat subrmsd atoms: {}", atom_list);
    }
    if options.pca {
        println!(
            "Isostat PCA: enabled, components={}",
            options.pca_components
        );
        if let Some(atoms) = &options.pca_exclude_atoms {
            let atom_list = atoms
                .iter()
                .map(|index| (index + 1).to_string())
                .collect::<Vec<_>>()
                .join(",");
            println!("Isostat PCA excluded atoms: {}", atom_list);
        }
    }
    if let Some(dihedrals) = &options.dihedral_pca {
        let labels = dihedrals
            .iter()
            .map(|spec| spec.one_based_label())
            .collect::<Vec<_>>()
            .join(",");
        println!(
            "Isostat dihedral PCA: {}, components={}",
            labels, options.pca_components
        );
        if let Some(k) = options.dihedral_kmeans {
            println!("Isostat dihedral k-means groups: {}", k);
        }
    }
    if let Some(threshold) = options.planned_rotational_threshold() {
        println!("Isostat rotational threshold: {}", threshold);
    }
    if let Some(threshold) = options.boltzmann_threshold {
        println!("Isostat Boltzmann threshold: {}", threshold);
    }
    if let Some(target) = options.cumulative_population {
        println!("Isostat cumulative population: {}", target);
    }
    if options.topology_mode != TopologyMode::Off {
        println!(
            "Isostat topology: {} (scale {})",
            options.topology_mode.as_str(),
            options.topology_scale
        );
        if let Some(reference) = &options.topology_reference_path {
            println!("Isostat topology reference: {}", reference.display());
        }
    }
    if let Some(path) = report_output {
        println!("Dry run: report would write {}", path.display());
    }
    if outputs.sweep_wanted() {
        let grid = planned_sweep_grid(options, &outputs.sweep)?;
        let rmsd = grid
            .rmsd_angstrom
            .iter()
            .map(|value| {
                value
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "off".to_string())
            })
            .collect::<Vec<_>>();
        println!(
            "Isostat sweep: {} grid point(s), energy={:?} kcal/mol, geometry={:?} Angstrom, rmsd=[{}] Angstrom",
            grid.point_count(),
            grid.energy_kcal,
            grid.geometry_angstrom,
            rmsd.join(", ")
        );
    }
    if let Some(clusters) = &outputs.extract_clusters {
        println!(
            "Isostat extract clusters: {}",
            format_frame_indices(clusters)
        );
    }
    for (label, path) in outputs.targets() {
        println!("Dry run: {} would write {}", label, path.display());
    }
    Ok(())
}

// Report writing is a CLI-side companion to stdout formatting. The isostat
// library produces the structured result; this helper preserves the command
// contract that `--report` writes provenance and `--quiet` suppresses only the
// confirmation line, not the report file itself.
pub(crate) fn write_optional_report(
    report_output: &Option<std::path::PathBuf>,
    result: &IsostatResult,
    input: &Path,
    output: &Path,
    quiet: bool,
) -> Result<()> {
    if let Some(path) = report_output {
        write_report(path, result, Some(input), Some(output))?;
        if !quiet {
            println!("Wrote report {}", path.display());
        }
    }
    Ok(())
}

// Single entry point for every command that ends in isostat, so standalone
// cleanup and all workflow sources write the same files in the same order.
// `--quiet` silences these lines and nothing else, as it does for `--report`.
// The report goes after the library call to keep its existing position in
// stdout, ahead of the summary table.
pub(crate) fn run_isostat_stage(
    input: &Path,
    output: &Path,
    report_output: &Option<std::path::PathBuf>,
    options: &IsostatOptions,
    outputs: &IsostatOutputs,
    quiet: bool,
) -> Result<IsostatRun> {
    let run = run_isostat_outputs(input, output, report_output.as_deref(), options, outputs)?;
    write_optional_report(report_output, &run.result, input, output, quiet)?;
    if !quiet {
        for (label, path) in &run.written {
            println!("Wrote {} {}", label, path.display());
        }
    }
    Ok(run)
}

// The table and the final `Wrote` line are a stdout contract. A sweep only adds
// its block between them when one was requested, so runs without it print
// exactly what they always did.
pub(crate) fn print_isostat_summary(run: &IsostatRun, output: &Path) {
    print!("{}", summary_table(&run.result));
    if let Some(table) = run.sweep_table() {
        print!("{}", table);
    }
    println!("\nWrote {}", output.display());
}
