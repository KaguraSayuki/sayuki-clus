use crate::cli::project_doctor::project_doctor_checks;
use crate::parse_doctor_args;
use sayuki_clus::doctor::{doctor_table, run_doctor, strict_result};
use sayuki_clus::Result;
use std::io::{self, Write};

// The command wrapper combines the generic environment/config doctor report
// with optional project-stage consistency checks. Project-specific validation
// lives in `cli::project_doctor`; this wrapper should stay thin and preserve
// `--strict` behavior.
pub(crate) fn cmd_doctor(args: &[String]) -> Result<()> {
    let options = parse_doctor_args(args)?;
    let mut report = run_doctor(&options);
    if let Some(project_path) = &options.project_path {
        report.checks.extend(project_doctor_checks(project_path));
    }
    print!("{}", doctor_table(&report));
    io::stdout().flush()?;
    if options.strict {
        strict_result(&report)?;
    }
    Ok(())
}
