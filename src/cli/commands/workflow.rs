use crate::cli::output::{
    print_isostat_plan, print_run_batch_result, print_sample_split_outputs, write_optional_report,
};
use crate::cli::parse::WorkflowSource;
use crate::parse_workflow_args;
use sayuki_clus::isostat::{run_isostat, summary_table};
use sayuki_clus::run::{
    plan_batch, plan_table, run_batch_detailed, scheduler_plan_table, RunBatchMode, RunScheduler,
};
use sayuki_clus::sample::{plan_sample, run_sample, sample_plan_table};
use sayuki_clus::thermo::run_thermo;
use sayuki_clus::{Result, SayukiError};

// Workflow is the config-first orchestration command. It deliberately composes
// the public run/sample/thermo/isostat planners and executors instead of owning
// backend chemistry or file-format logic itself. That keeps the standalone
// commands and workflow dry-runs reviewing the same planned operations.
pub(crate) fn cmd_workflow(args: &[String]) -> Result<()> {
    let workflow = parse_workflow_args(args)?;
    match workflow.source {
        WorkflowSource::Run => {
            if workflow.run_options.dry_run {
                let plans = plan_batch(&workflow.run_options)?;
                print!("{}", plan_table(&plans));
                print!("{}", scheduler_plan_table(&workflow.run_options, &plans)?);
                print_isostat_plan(
                    &workflow.run_options.output_path,
                    &workflow.cluster_output,
                    workflow.report_output.as_deref(),
                    &workflow.iso_options,
                );
                println!(
                    "Dry run only; no frame directories were created and no commands were executed."
                );
                return Ok(());
            }
            // Slurm/PBS workflows are asynchronous. Once jobs are prepared or
            // submitted, the user must collect completed frame directories
            // before final isostat can run; otherwise workflow would sort an
            // incomplete or non-existent `isomers.xyz`.
            if workflow.run_options.scheduler != RunScheduler::Local
                && !workflow.run_options.scheduler_submit
                && !workflow.run_options.scheduler_collect
            {
                return Err(SayukiError::new(
                    "workflow with slurm/pbs scheduler cannot continue to isostat until jobs are collected; run scheduler submit first, then rerun workflow with --scheduler-collect",
                ));
            }
            let run_result = run_batch_detailed(&workflow.run_options)?;
            if matches!(
                run_result.mode,
                RunBatchMode::SchedulerPrepared | RunBatchMode::SchedulerSubmitted
            ) {
                if !workflow.quiet {
                    print_run_batch_result(&run_result, &workflow.run_options);
                    println!("Collect with --scheduler-collect after scheduler jobs finish.");
                }
                return Ok(());
            }
            let result = run_isostat(
                &workflow.run_options.output_path,
                &workflow.cluster_output,
                &workflow.iso_options,
            )?;
            write_optional_report(
                &workflow.report_output,
                &result,
                &workflow.run_options.output_path,
                &workflow.cluster_output,
                workflow.quiet,
            )?;
            if !workflow.quiet {
                print_run_batch_result(&run_result, &workflow.run_options);
                print!("{}", summary_table(&result));
                println!("\nWrote {}", workflow.cluster_output.display());
            }
        }
        WorkflowSource::Sample => {
            if workflow.sample_options.dry_run {
                let plan = plan_sample(&workflow.sample_options)?;
                print!("{}", sample_plan_table(&plan));
                println!("Workflow source: {}", workflow.source.as_str());
                print_isostat_plan(
                    &workflow.sample_options.output_path,
                    &workflow.cluster_output,
                    workflow.report_output.as_deref(),
                    &workflow.iso_options,
                );
                println!(
                    "Dry run only; no sample directory was created and no command was executed."
                );
                return Ok(());
            }
            let sample = run_sample(&workflow.sample_options)?;
            let result = run_isostat(
                &workflow.sample_options.output_path,
                &workflow.cluster_output,
                &workflow.iso_options,
            )?;
            write_optional_report(
                &workflow.report_output,
                &result,
                &workflow.sample_options.output_path,
                &workflow.cluster_output,
                workflow.quiet,
            )?;
            if !workflow.quiet {
                println!("Workflow source: {}", workflow.source.as_str());
                println!("Sampled {} frame(s)", sample.frame_count);
                if sample.reused {
                    println!(
                        "Reused existing CREST output in {}",
                        sample.workdir.display()
                    );
                }
                println!("Workdir {}", sample.workdir.display());
                println!("Wrote {}", sample.output_path.display());
                print_sample_split_outputs(&sample.split_outputs);
                print!("{}", summary_table(&result));
                println!("\nWrote {}", workflow.cluster_output.display());
            }
        }
        WorkflowSource::Isostat => {
            if workflow.dry_run {
                println!("Workflow source: {}", workflow.source.as_str());
                print_isostat_plan(
                    &workflow.isostat_input,
                    &workflow.cluster_output,
                    workflow.report_output.as_deref(),
                    &workflow.iso_options,
                );
                println!("Dry run only; no isostat output was written.");
                return Ok(());
            }
            let result = run_isostat(
                &workflow.isostat_input,
                &workflow.cluster_output,
                &workflow.iso_options,
            )?;
            write_optional_report(
                &workflow.report_output,
                &result,
                &workflow.isostat_input,
                &workflow.cluster_output,
                workflow.quiet,
            )?;
            if !workflow.quiet {
                println!("Workflow source: {}", workflow.source.as_str());
                print!("{}", summary_table(&result));
                println!("\nWrote {}", workflow.cluster_output.display());
            }
        }
        WorkflowSource::Thermo => {
            if workflow.thermo_options.dry_run {
                println!("Workflow source: {}", workflow.source.as_str());
                println!(
                    "Workflow dry run: thermo would read {} and write {}",
                    workflow.thermo_options.input_path.display(),
                    workflow.thermo_options.output_path.display()
                );
                print_isostat_plan(
                    &workflow.thermo_options.output_path,
                    &workflow.cluster_output,
                    workflow.report_output.as_deref(),
                    &workflow.iso_options,
                );
                println!("Dry run only; no thermo or isostat output was written.");
                return Ok(());
            }
            let thermo = run_thermo(&workflow.thermo_options)?;
            let result = run_isostat(
                &workflow.thermo_options.output_path,
                &workflow.cluster_output,
                &workflow.iso_options,
            )?;
            write_optional_report(
                &workflow.report_output,
                &result,
                &workflow.thermo_options.output_path,
                &workflow.cluster_output,
                workflow.quiet,
            )?;
            if !workflow.quiet {
                println!("Workflow source: {}", workflow.source.as_str());
                println!("Thermo wrote {} frame(s)", thermo.frame_count);
                println!("Wrote {}", workflow.thermo_options.output_path.display());
                print!("{}", summary_table(&result));
                println!("\nWrote {}", workflow.cluster_output.display());
            }
        }
    }
    Ok(())
}
