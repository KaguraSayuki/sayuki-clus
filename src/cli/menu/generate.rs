use super::ui::{MenuResult, Ui};
use crate::cli::commands::generate::cmd_generate;
use crate::cli::input_resolver::InputCandidate;
use std::path::{Path, PathBuf};

// Starting structures for people who have one molecule and want several, or have
// several molecules and want clusters of them. It only asks a few questions and calls
// `generate`, so everything it can do is a command someone could type. Its output is
// a multi-structure file in this folder, which the start screen then offers like any
// other, so this owns no route of its own.
const DEFAULT_COUNT: usize = 24;

// Rejects frames that differ from an accepted one by less than this RMS distance in
// Angstrom, which is well below what a single torsion step produces.
const DEDUP_THRESHOLD: &str = "0.1";

pub(super) fn generate_screen(ui: &Ui, molecules: &[InputCandidate]) -> MenuResult<()> {
    println!();
    println!("Generate starting structures:");
    println!("  1) Rotate the bonds of one molecule");
    println!("  2) Assemble molecules into clusters");
    println!("   0) Back");
    match ui.pick(0..=2, 1)? {
        1 => rotate_bonds(ui, molecules),
        2 => assemble(ui, molecules),
        _ => Ok(()),
    }
}

fn pick_molecule<'a>(ui: &Ui, molecules: &'a [InputCandidate]) -> MenuResult<&'a InputCandidate> {
    if let [only] = molecules {
        return Ok(only);
    }
    println!();
    println!("Which molecule?");
    for (index, item) in molecules.iter().enumerate() {
        println!("  {}) {}", index + 1, item.config_value);
    }
    Ok(&molecules[ui.pick(1..=molecules.len(), 1)? - 1])
}

fn unused_file(stem: &str) -> String {
    let first = format!("{}.xyz", stem);
    if !Path::new(&first).exists() {
        return first;
    }
    (2..)
        .map(|number| format!("{}-{}.xyz", stem, number))
        .find(|name| !Path::new(name).exists())
        .expect("an unused file name exists")
}

fn stem_of(item: &InputCandidate) -> String {
    PathBuf::from(&item.config_value)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("structures")
        .to_string()
}

// `chemical` is the mode that leaves amide and conjugated bonds alone, and partial
// output is on because a small molecule may have fewer states than the count.
fn rotate_bonds(ui: &Ui, molecules: &[InputCandidate]) -> MenuResult<()> {
    let molecule = pick_molecule(ui, molecules)?;
    let count = ui.ask_value("How many structures at most", DEFAULT_COUNT, |v| *v >= 1)?;
    let output = unused_file(&format!("{}-conformers", stem_of(molecule)));
    let args = [
        "gentor",
        "-i",
        &molecule.config_value,
        "-o",
        &output,
        "--auto-torsions",
        "--rotor-mode",
        "chemical",
        "--count",
        &count.to_string(),
        "--dedup-thresh",
        DEDUP_THRESHOLD,
        "--allow-partial",
    ]
    .map(str::to_string);
    cmd_generate(&args)?;
    Ok(())
}

fn assemble(ui: &Ui, molecules: &[InputCandidate]) -> MenuResult<()> {
    println!();
    println!("How many copies of each molecule? Enter keeps the number in brackets.");
    let mut args = ["genmer", "--placement-preset", "cluster"]
        .map(str::to_string)
        .to_vec();
    let mut stems = Vec::new();
    for (index, item) in molecules.iter().enumerate() {
        let first = usize::from(index == 0);
        let copies = ui.ask_value(&item.config_value, first, |_| true)?;
        if copies > 0 {
            args.extend([
                "--fragment".to_string(),
                item.config_value.clone(),
                "--copies".to_string(),
                copies.to_string(),
            ]);
            stems.push(stem_of(item));
        }
    }
    if stems.is_empty() {
        println!("No molecule was chosen, so nothing was generated.");
        return Ok(());
    }
    let count = ui.ask_value("How many structures at most", DEFAULT_COUNT, |v| *v >= 1)?;
    let output = unused_file(&format!("{}-cluster", stems.join("-")));
    args.extend(
        [
            "-o",
            &output,
            "--count",
            &count.to_string(),
            "--dedup-thresh",
            DEDUP_THRESHOLD,
            "--allow-partial",
        ]
        .map(str::to_string),
    );
    cmd_generate(&args)?;
    Ok(())
}
