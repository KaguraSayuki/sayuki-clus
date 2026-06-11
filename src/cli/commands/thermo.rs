use crate::{parse_thermo_args, ThermoCommand};
use sayuki_clus::thermo::{
    combine_sp_thermo, import_thermo_table, run_thermo, run_thermo_ensemble,
    thermo_ensemble_report_text, ThermoStandardState,
};
use sayuki_clus::Result;

// Thermochemistry calculations, table import, SP+correction combination, and
// ensemble statistics stay in the library. This wrapper owns the stable CLI
// subcommand dispatch and printed summaries so future formula changes do not
// accidentally reshape user-facing diagnostics or smoke-test output.
pub(crate) fn cmd_thermo(args: &[String]) -> Result<()> {
    let (command, quiet) = parse_thermo_args(args)?;
    match command {
        ThermoCommand::Compute(options) => {
            let result = run_thermo(&options)?;
            if !quiet {
                let standard_state = match options.standard_state {
                    ThermoStandardState::Gas => "gas".to_string(),
                    ThermoStandardState::Molar => {
                        format!("{:.6} M", options.concentration_molar)
                    }
                };
                println!(
                    "Thermo source: {} {}, frames={}, T={} K, P={} atm, standard_state={}",
                    options.engine.label(),
                    options.model.label(),
                    result.frame_count,
                    options.temperature,
                    options.pressure_atm,
                    standard_state
                );
                for frame in &result.frames {
                    println!(
                        "Frame {}: G={:.12} H={:.12} Gcorr={:.12} ZPE={:.12} S={:.6} imag_freqs={} from {}",
                        frame.index,
                        frame.properties.g_hartree,
                        frame.properties.h_hartree,
                        frame.properties.g_correction_hartree,
                        frame.properties.zpe_hartree,
                        frame.properties.entropy_j_mol_k,
                        frame.properties.imaginary_frequency_count,
                        frame.log_path.display()
                    );
                }
                if result.dry_run {
                    println!(
                        "Dry run only; thermo output would write {}",
                        result.output_path.display()
                    );
                } else {
                    println!("Wrote {}", result.output_path.display());
                }
            }
        }
        ThermoCommand::Import(options) => {
            let result = import_thermo_table(&options)?;
            if !quiet {
                println!(
                    "Thermo import: table={}, frames={}, energy_key={}",
                    result.table_path.display(),
                    result.frame_count,
                    result.energy_key
                );
                if let Some(key) = &result.align_by {
                    println!("Alignment: {key}");
                }
                for frame in &result.frames {
                    if let Some(id) = &frame.alignment_id {
                        println!(
                            "Frame {} [{}]: {}={:.12}",
                            frame.index, id, result.energy_key, frame.value_hartree
                        );
                    } else {
                        println!(
                            "Frame {}: {}={:.12}",
                            frame.index, result.energy_key, frame.value_hartree
                        );
                    }
                }
                if result.dry_run {
                    println!(
                        "Dry run only; thermo import output would write {}",
                        result.output_path.display()
                    );
                } else {
                    println!("Wrote {}", result.output_path.display());
                }
            }
        }
        ThermoCommand::Combine(options) => {
            let result = combine_sp_thermo(&options)?;
            if !quiet {
                println!(
                    "Thermo combine: input={}, corrections={}, frames={}, {}={}+{}",
                    result.input_path.display(),
                    result.correction_path.display(),
                    result.frame_count,
                    result.output_key,
                    result.sp_energy_key,
                    result.correction_key
                );
                if let Some(key) = &result.align_by {
                    println!("Alignment: {key}");
                }
                for frame in &result.frames {
                    if let Some(id) = &frame.alignment_id {
                        println!(
                            "Frame {} [{} <- {}]: {}={:.12} {}={:.12} {}={:.12}",
                            frame.index,
                            id,
                            frame.correction_index,
                            result.sp_energy_key,
                            frame.sp_energy_hartree,
                            result.correction_key,
                            frame.correction_hartree,
                            result.output_key,
                            frame.value_hartree
                        );
                    } else {
                        println!(
                            "Frame {}: {}={:.12} {}={:.12} {}={:.12}",
                            frame.index,
                            result.sp_energy_key,
                            frame.sp_energy_hartree,
                            result.correction_key,
                            frame.correction_hartree,
                            result.output_key,
                            frame.value_hartree
                        );
                    }
                }
                if result.dry_run {
                    println!(
                        "Dry run only; thermo combine output would write {}",
                        result.output_path.display()
                    );
                } else {
                    println!("Wrote {}", result.output_path.display());
                }
            }
        }
        ThermoCommand::Ensemble(options) => {
            let result = run_thermo_ensemble(&options)?;
            if !quiet {
                if result.dry_run {
                    println!(
                        "Thermo ensemble: input={}, energy_key={}, T={} K",
                        result.input_path.display(),
                        result.energy_key,
                        result.temperature
                    );
                    if let Some(report_path) = &result.report_path {
                        println!(
                            "Dry run only; ensemble report would write {}",
                            report_path.display()
                        );
                    } else {
                        println!("Dry run only; ensemble report would print to stdout");
                    }
                } else if let Some(report_path) = &result.report_path {
                    println!(
                        "Thermo ensemble: input={}, frames={}, energy_key={}, T={} K",
                        result.input_path.display(),
                        result.frame_count,
                        result.energy_key,
                        result.temperature
                    );
                    if let (Some(index), Some(energy)) =
                        (result.min_frame_index, result.min_energy_hartree)
                    {
                        println!(
                            "Minimum: frame {} {}={:.12}",
                            index, result.energy_key, energy
                        );
                    }
                    if let Some(value) = result.ensemble_free_energy_hartree {
                        println!("Ensemble free energy: {:.12}", value);
                    }
                    println!("Wrote {}", report_path.display());
                } else {
                    println!("{}", thermo_ensemble_report_text(&result));
                }
            }
        }
    }
    Ok(())
}
