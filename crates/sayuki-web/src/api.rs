//! The calls a page makes into Rust: JSON in, JSON out.
//!
//! A page embeds core compiled to wasm (`crates/sayuki-wasm`), and every number it
//! shows after a person changes a setting comes from here, never from the page's
//! script (docs/v1-overhaul.zh.md, section 9.2). The interface is one function
//! over strings, so the wasm module needs no bindings generator and the page no
//! glue beyond copying bytes: `call(op, input)` answers `{"ok": ...}` or
//! `{"error": "..."}`. It is ordinary Rust, so the native tests exercise exactly
//! what the page runs.
//!
//! The documents are part of no contract: each page is built with the module it
//! embeds, and the two change together.
//!
//! Calls:
//! - `version`: the SayukiClus version the module was built from, which the page
//!   compares with its own so a page never runs a mismatched module.
//! - `select`: the selection after a step (`sayuki_core::keep::select`) on
//!   structures the page holds, with `keep` as `job.toml` writes it, a preset and
//!   the numbers that differ, read by the same `KeepTable::rules`. Coordinates come
//!   as the page stores them, integers in units of `1/scale` Å, so the page sends
//!   what it has; the result is what `go` keeps with that line, up to that
//!   rounding, which only matters within 0.001 Å of an RMSD threshold.
//! - `read`, `frames`, `rotors`, `torsions`, `assemble`, `dedup`: the workbench's
//!   calls (`crate::workbench`). Each takes a file's name and text as the page
//!   holds them, so it reads the file exactly as the command line would. Only
//!   `call` answers them; `report_call`, which the report's smaller module is
//!   built over, does not.

use crate::workbench;
use sayuki_core::keep::{relative_kcal, select_for_job, Candidate, KeepTable, Screening};
use sayuki_core::xyz::Atom;
use sayuki_core::{Result, SayukiError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Runs one of the workbench's calls, or the report's, and answers in JSON. A
/// malformed request is an error answer, never a panic: a panic in wasm traps, and
/// the page would lose its module.
pub fn call(op: &str, input: &str) -> String {
    answer(op, report_op(op, input).or_else(|| workbench_op(op, input)))
}

/// Runs one of `report.html`'s calls, `version` and `select`, and answers every
/// other name as unknown. The report's module is built over this function alone
/// (`crates/sayuki-wasm` without its `workbench` feature), so it carries no file
/// readers and none of the regular expressions behind them, and every
/// `report.html` stays a fifth of the workbench's size.
pub fn report_call(op: &str, input: &str) -> String {
    answer(op, report_op(op, input))
}

fn report_op(op: &str, input: &str) -> Option<Result<Value>> {
    Some(match op {
        "version" => Ok(json!(env!("CARGO_PKG_VERSION"))),
        "select" => parse(input).and_then(|request| select_call(&request)),
        _ => return None,
    })
}

fn workbench_op(op: &str, input: &str) -> Option<Result<Value>> {
    Some(match op {
        "read" => parse(input).and_then(|request| value(workbench::read(&request)?)),
        "frames" => parse(input).and_then(|request| value(workbench::frames_text(&request)?)),
        "rotors" => parse(input).and_then(|request| value(workbench::rotors(&request)?)),
        "torsions" => parse(input).and_then(|request| value(workbench::torsions(&request)?)),
        "assemble" => parse(input).and_then(|request| value(workbench::assemble(&request)?)),
        "dedup" => parse(input).and_then(|request| value(workbench::dedup(&request)?)),
        _ => return None,
    })
}

fn answer(op: &str, result: Option<Result<Value>>) -> String {
    match result {
        Some(Ok(value)) => json!({ "ok": value }).to_string(),
        Some(Err(error)) => json!({ "error": error.to_string() }).to_string(),
        None => json!({ "error": format!("unknown call {op}") }).to_string(),
    }
}

fn value<T: Serialize>(answer: T) -> Result<Value> {
    serde_json::to_value(answer).map_err(|error| SayukiError::new(error.to_string()))
}

fn parse<T: for<'de> Deserialize<'de>>(input: &str) -> Result<T> {
    serde_json::from_str(input).map_err(|error| SayukiError::new(format!("bad request: {error}")))
}

#[derive(Debug, Deserialize)]
struct SelectRequest {
    #[serde(default)]
    protect_stereo: bool,
    /// Element symbols, in the atom order every structure keeps.
    symbols: Vec<String>,
    /// Coordinates are integers in units of `1/scale` Å.
    scale: f64,
    candidates: Vec<SelectCandidate>,
    keep: KeepTable,
    free_energy: bool,
    temperature: f64,
}

#[derive(Debug, Deserialize)]
struct SelectCandidate {
    gibbs_hartree: Option<f64>,
    id: String,
    energy_hartree: f64,
    xyz: Vec<f64>,
}

#[derive(Debug, Serialize)]
struct SelectAnswer {
    ranked_by: &'static str,
    /// Kept structures, lowest first.
    kept: Vec<KeptEntry>,
    /// Removed structures and why.
    dropped: BTreeMap<String, String>,
    /// The value of `keep =` in `job.toml` that selects this way.
    toml: String,
}

#[derive(Debug, Serialize)]
struct KeptEntry {
    id: String,
    relative_kcal: f64,
    population: f64,
}

fn select_call(request: &SelectRequest) -> Result<Value> {
    let rules = request.keep.rules()?;
    if !(request.scale.is_finite() && request.scale > 0.0) {
        return Err(SayukiError::new("scale must be a positive number"));
    }
    if !(request.temperature.is_finite() && request.temperature > 0.0) {
        return Err(SayukiError::new("temperature must be a positive number"));
    }
    let atoms = request
        .candidates
        .iter()
        .map(|candidate| {
            if candidate.xyz.len() != request.symbols.len() * 3 {
                return Err(SayukiError::new(format!(
                    "{} has {} coordinates for {} atoms",
                    candidate.id,
                    candidate.xyz.len(),
                    request.symbols.len()
                )));
            }
            if !candidate.energy_hartree.is_finite() {
                return Err(SayukiError::new(format!(
                    "{} has no finite energy",
                    candidate.id
                )));
            }
            Ok(request
                .symbols
                .iter()
                .zip(candidate.xyz.as_chunks::<3>().0)
                .map(|(symbol, point)| Atom {
                    symbol: symbol.clone(),
                    x: point[0] / request.scale,
                    y: point[1] / request.scale,
                    z: point[2] / request.scale,
                    extra: Vec::new(),
                })
                .collect::<Vec<_>>())
        })
        .collect::<Result<Vec<_>>>()?;
    let candidates = request
        .candidates
        .iter()
        .zip(&atoms)
        .map(|(candidate, atoms)| Candidate {
            id: &candidate.id,
            atoms,
            energy_hartree: candidate.energy_hartree,
            gibbs_hartree: candidate.gibbs_hartree,
        })
        .collect::<Vec<_>>();
    let selection = select_for_job(
        &candidates,
        &rules,
        request.free_energy,
        request.temperature,
        !request.protect_stereo,
    )?;
    let energy_of = |id: &str| {
        request
            .candidates
            .iter()
            .find(|candidate| candidate.id == id)
            .map_or(f64::NAN, |candidate| {
                if rules.quantity == Screening::E {
                    candidate.energy_hartree
                } else {
                    candidate.gibbs_hartree.unwrap_or(f64::NAN)
                }
            })
    };
    let lowest = selection.kept.first().map_or(0.0, |(id, _)| energy_of(id));
    let answer = SelectAnswer {
        ranked_by: if request.free_energy || rules.quantity != Screening::E {
            "G"
        } else {
            "E"
        },
        kept: selection
            .kept
            .iter()
            .map(|(id, population)| KeptEntry {
                id: id.clone(),
                relative_kcal: relative_kcal(energy_of(id), lowest),
                population: *population,
            })
            .collect(),
        dropped: selection.dropped,
        toml: rules.toml_value(),
    };
    serde_json::to_value(answer).map_err(|error| SayukiError::new(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(keep: &str) -> String {
        // Water twice, the second a hair higher, and a bent water 6.3 kcal/mol up,
        // in thousandths of an Å.
        format!(
            r#"{{"symbols":["O","H","H"],"scale":1000,
            "candidates":[
              {{"id":"c001","energy_hartree":-76.0,"xyz":[0,0,0,960,0,0,-240,930,0]}},
              {{"id":"c002","energy_hartree":-75.999999,"xyz":[0,0,0,960,0,0,-240,930,0]}},
              {{"id":"c003","energy_hartree":-75.99,"xyz":[0,0,0,960,0,0,-900,400,0]}}],
            "keep":{keep},"free_energy":false,"temperature":298.15}}"#
        )
    }

    fn answer(op: &str, input: &str) -> Value {
        serde_json::from_str(&call(op, input)).unwrap()
    }

    #[test]
    fn select_keeps_what_the_job_would_and_names_the_line() {
        let value = answer("select", &request(r#"{"preset":"final"}"#));
        let ok = &value["ok"];
        assert_eq!(ok["kept"].as_array().unwrap().len(), 1, "{value}");
        assert_eq!(ok["kept"][0]["id"], "c001");
        assert_eq!(ok["dropped"]["c002"], "duplicate of c001");
        assert_eq!(
            ok["dropped"]["c003"],
            "more than 3 kcal/mol above the lowest"
        );
        assert_eq!(ok["toml"], "\"final\"");

        let value = answer(
            "select",
            &request(r#"{"preset":"final","energy_window":8.0}"#),
        );
        let ok = &value["ok"];
        assert_eq!(ok["kept"].as_array().unwrap().len(), 2, "{value}");
        let gap = ok["kept"][1]["relative_kcal"].as_f64().unwrap();
        assert!((gap - 6.275).abs() < 0.001, "{gap}");
        assert_eq!(ok["toml"], "{ preset = \"final\", energy_window = 8.0 }");
    }

    #[test]
    fn report_uses_g_for_union_ranking_and_explains_missing_g() {
        let mut input: Value = serde_json::from_str(&request(
            r#"{"preset":"all","quantity":"E_or_G","energy_window":1.0}"#,
        ))
        .unwrap();
        input["candidates"][0]["gibbs_hartree"] = (-75.99).into();
        input["candidates"][2]["gibbs_hartree"] = (-76.0).into();
        let value = answer("select", &input.to_string());
        let ok = &value["ok"];
        assert_eq!(ok["ranked_by"], "G");
        assert_eq!(ok["kept"][0]["id"], "c003");
        assert_eq!(ok["kept"][1]["id"], "c001");
        assert!((ok["kept"][1]["relative_kcal"].as_f64().unwrap() - 6.275).abs() < 0.001);
        assert!(ok["dropped"]["c002"].as_str().unwrap().contains("no G"));
    }

    #[test]
    fn bad_requests_are_answers_not_panics() {
        let value = answer("select", "{");
        assert!(value["error"].as_str().unwrap().starts_with("bad request"));
        let value = answer("select", &request(r#"{"preset":"final","rmsd":-1.0}"#));
        assert_eq!(value["error"], "keep rmsd must be a positive number");
        let value = answer("select", &request(r#"{"preset":"final","window":1.0}"#));
        assert!(
            value["error"]
                .as_str()
                .unwrap()
                .contains("unknown field `window`"),
            "{value}"
        );
        let short = request(r#"{"preset":"all"}"#).replace("[0,0,0,960,0,0,-900,400,0]", "[0,0,0]");
        let value = answer("select", &short);
        assert_eq!(value["error"], "c003 has 3 coordinates for 3 atoms");
        assert_eq!(answer("nothing", "")["error"], "unknown call nothing");
        assert_eq!(answer("version", "")["ok"], env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn the_report_answers_only_its_own_calls() {
        let report = |op: &str, input: &str| -> Value {
            serde_json::from_str(&report_call(op, input)).unwrap()
        };
        assert_eq!(report("version", "")["ok"], env!("CARGO_PKG_VERSION"));
        assert_eq!(
            report("select", &request(r#"{"preset":"final"}"#))["ok"]["kept"][0]["id"],
            "c001"
        );
        let read = r#"{"name":"w.xyz","text":"1\n\nO 0 0 0\n"}"#;
        assert_eq!(report("read", read)["error"], "unknown call read");
        assert_eq!(
            answer("read", read)["ok"]["frames"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
}
