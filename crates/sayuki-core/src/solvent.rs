//! The built-in solvent table. A job names its solvent once (`[molecule] solvent`),
//! and each program gets its own spelling from here (docs/v1-overhaul.zh.md,
//! section 6.2).
//!
//! Program spellings differ on purpose. Gaussian's come from its SCRF keyword
//! list, ORCA's from its solvent table (SMD-capable entries only), and CREST and
//! xTB take xTB's ALPB names, whose list leaves out several common solvents. That
//! is why the table is short: it holds the solvents all four programs share.
//! `dichloromethane` is the ALPB spelling the 0.4 project's CREST template was
//! validated with. The 0.4 menu reads the same table.

use crate::{Result, SayukiError};

#[derive(Debug)]
pub struct Solvent {
    /// The name shown to people.
    pub name: &'static str,
    /// Other names a person may type, compared without case.
    pub aliases: &'static [&'static str],
    pub gaussian: &'static str,
    pub orca: &'static str,
    /// The ALPB name for xTB and CREST.
    pub crest: &'static str,
}

pub const SOLVENTS: &[Solvent] = &[
    Solvent {
        name: "Dichloromethane",
        aliases: &["dcm", "ch2cl2", "methylene chloride"],
        gaussian: "Dichloromethane",
        orca: "CH2Cl2",
        crest: "dichloromethane",
    },
    Solvent {
        name: "Water",
        aliases: &["h2o"],
        gaussian: "Water",
        orca: "water",
        crest: "water",
    },
    Solvent {
        name: "Methanol",
        aliases: &["meoh"],
        gaussian: "Methanol",
        orca: "methanol",
        crest: "methanol",
    },
    Solvent {
        name: "Acetonitrile",
        aliases: &["mecn", "acn", "ch3cn"],
        gaussian: "Acetonitrile",
        orca: "acetonitrile",
        crest: "acetonitrile",
    },
    Solvent {
        name: "Chloroform",
        aliases: &["chcl3"],
        gaussian: "Chloroform",
        orca: "chloroform",
        crest: "chcl3",
    },
    Solvent {
        name: "Toluene",
        aliases: &[],
        gaussian: "Toluene",
        orca: "toluene",
        crest: "toluene",
    },
    Solvent {
        name: "Tetrahydrofuran",
        aliases: &["thf"],
        gaussian: "TetraHydroFuran",
        orca: "THF",
        crest: "thf",
    },
    Solvent {
        name: "DMSO",
        aliases: &["dimethylsulfoxide", "dimethyl sulfoxide"],
        gaussian: "DiMethylSulfoxide",
        orca: "DMSO",
        crest: "dmso",
    },
];

/// Words that mean no solvent.
const GAS_PHASE: &[&str] = &["", "gas", "none", "vacuum"];

/// Finds a solvent by name or alias. `Ok(None)` is the gas phase.
pub fn find_solvent(raw: &str) -> Result<Option<&'static Solvent>> {
    let wanted = raw.trim().to_ascii_lowercase();
    if GAS_PHASE.contains(&wanted.as_str()) {
        return Ok(None);
    }
    SOLVENTS
        .iter()
        .find(|solvent| {
            solvent.name.eq_ignore_ascii_case(&wanted)
                || solvent.aliases.iter().any(|alias| *alias == wanted)
                || solvent.gaussian.eq_ignore_ascii_case(&wanted)
                || solvent.orca.eq_ignore_ascii_case(&wanted)
                || solvent.crest.eq_ignore_ascii_case(&wanted)
        })
        .map(Some)
        .ok_or_else(|| {
            SayukiError::new(format!(
                "unknown solvent {}; known solvents: {}, or gas",
                raw.trim(),
                SOLVENTS
                    .iter()
                    .map(|solvent| solvent.name.to_ascii_lowercase())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_solvents_by_any_spelling() {
        for name in ["dichloromethane", "DCM", "CH2Cl2", " Dichloromethane "] {
            assert_eq!(find_solvent(name).unwrap().unwrap().orca, "CH2Cl2");
        }
        assert_eq!(
            find_solvent("thf").unwrap().unwrap().gaussian,
            "TetraHydroFuran"
        );
        assert!(find_solvent("gas").unwrap().is_none());
        assert!(find_solvent("").unwrap().is_none());
        let error = find_solvent("ethanol").unwrap_err().to_string();
        assert!(error.contains("unknown solvent ethanol"));
        assert!(error.contains("dichloromethane"));
    }
}
