//! The job commands and `sayukiclus site`, end to end with fake programs from
//! `common::job`, which says how they stand in for the real ones.

mod common;

use common::job::*;
use common::{bin, temp_dir};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[cfg(unix)]
#[test]
fn quick_route_holds_a_broken_conformer_and_ranks_the_rest() {
    let dir = temp_dir("job-quick");
    let home = dir.join("home");
    let crest = fake_crest(&dir);
    write_site(&home, &[("crest", &crest)]);
    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();

    let created = stdout(&sayukiclus(&dir, &home, &["new", "butane.xyz", "--quick"]));
    assert!(
        created.contains("Route: sample (crest sample)"),
        "{created}"
    );
    let job = dir.join("butane");
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    assert!(
        toml.contains("charge = 0  # butane.xyz does not say"),
        "{toml}"
    );
    assert!(toml.contains("preset = \"quick\""), "{toml}");
    // A large molecule's CREST run needs -mquick to finish in its time limit.
    fs::write(
        job.join("job.toml"),
        format!("{toml}\n[[step]]\nname = \"sample\"\noptions = \"-mquick\"\n"),
    )
    .unwrap();

    let check = stdout(&sayukiclus(&job, &home, &["check"]));
    assert!(
        check.contains("ok    step sample (crest sample): method gfn2, options -mquick, keep wide"),
        "{check}"
    );
    assert!(check.contains("ok    CREST: found"), "{check}");

    let ran = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        ran.contains("5 conformers: 4 converged, 1 suspicious; kept 4"),
        "{ran}"
    );
    assert!(
        ran.contains("sample c005 suspicious  bond C3-C4 broken (1.53 -> 3.13 A)"),
        "{ran}"
    );
    // The final keep has a 3 kcal/mol window, so c004 at 3.1 kcal/mol is dropped
    // there, after passing the sampling step's 6 kcal/mol window.
    assert!(
        ran.contains("Final (E = sample.E, 298.15 K): 3 structures"),
        "{ran}"
    );
    assert!(ran.contains("The route is finished."), "{ran}");

    let script = fs::read_to_string(job.join(".sayuki/sample/input/run.sh")).unwrap();
    assert!(
        script.contains("input.xyz --gfn2 --chrg 0 --uhf 0 -T 1 -mquick > run.log 2>&1"),
        "{script}"
    );
    let methods = fs::read_to_string(job.join("results/methods.txt")).unwrap();
    assert!(methods.contains("level gfn2, options -mquick"), "{methods}");

    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    let ids = ensemble
        .lines()
        .filter_map(|line| line.strip_prefix("0 1 id="))
        .map(|line| line.split_whitespace().next().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, ["c001", "c002", "c003"]);
    assert!(
        ensemble.contains("0 1 id=c001 E=-13.1000000000 dE_kcal=0.000"),
        "{ensemble}"
    );

    let state = state(&job);
    assert_eq!(state["structures"]["c005"]["parent"], "input");
    assert_eq!(state["steps"][0]["results"]["c005"]["state"], "suspicious");
    assert_eq!(state["steps"][0]["kept"].as_array().unwrap().len(), 4);
    assert_eq!(
        state["final_result"]["dropped"]["c004"],
        "more than 3 kcal/mol above the lowest"
    );

    let again = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(again.contains("Every step of butane has run"), "{again}");
    let status = stdout(&sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains("done     sample (crest sample)"),
        "{status}"
    );
    assert!(status.contains("Held structures:"), "{status}");

    // A keep rule tried in the report takes effect at the next `go`, here a wider
    // final window that keeps c004 too.
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        format!("{toml}\n[final]\nenergy = \"sample.E\"\nkeep = {{ preset = \"final\", energy_window = 4.0 }}\n"),
    )
    .unwrap();
    let status = stdout(&sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains("[final] keep changed in job.toml; run `sayukiclus go` to select again"),
        "{status}"
    );
    let reselected = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        reselected.contains("The final ensemble was selected again with keep { preset = \"final\", energy_window = 4.0 }: 4 structures, 3 before."),
        "{reselected}"
    );
    assert!(
        reselected.contains("Final (E = sample.E, 298.15 K): 4 structures"),
        "{reselected}"
    );
    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    assert!(ensemble.contains("id=c004"), "{ensemble}");
    // The latest step is selected again too, and the final ensemble follows it.
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        toml.replace(
            "options = \"-mquick\"",
            "options = \"-mquick\"\nkeep = { preset = \"wide\", energy_window = 3.0 }",
        ),
    )
    .unwrap();
    let reselected = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        reselected.contains("Step sample selected again with keep { preset = \"wide\", energy_window = 3.0 }: 3 kept, 4 before."),
        "{reselected}"
    );
    assert!(
        reselected.contains("The final ensemble was selected again with keep { preset = \"final\", energy_window = 4.0 }: 3 structures, 4 before."),
        "{reselected}"
    );
    let again = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(again.contains("Every step of butane has run"), "{again}");
}

#[cfg(unix)]
#[test]
fn standard_route_holds_saddle_points_and_unconverged_structures() {
    let dir = temp_dir("job-standard");
    let home = dir.join("home");
    let crest = fake_crest(&dir);
    let gaussian = fake_gaussian_optfreq(&dir);
    let orca = fake_orca(&dir);
    write_site(
        &home,
        &[("crest", &crest), ("gaussian", &gaussian), ("orca", &orca)],
    );
    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();
    stdout(&sayukiclus(
        &dir,
        &home,
        &["new", "butane.xyz", "--solvent", "water"],
    ));
    let job = dir.join("butane");

    let first = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(first.contains("for step dft (4 structures)"), "{first}");
    let status = stdout(&sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains("next     dft (gaussian optfreq): 4 structures to run"),
        "{status}"
    );

    let dft = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        dft.contains("2 converged, 1 unconverged, 1 suspicious; kept 2"),
        "{dft}"
    );
    assert!(
        dft.contains("dft c002 suspicious  1 imaginary frequency, lowest -303.7 cm-1"),
        "{dft}"
    );
    assert!(
        dft.contains("dft c003 unconverged Gaussian optimization ran out of cycles"),
        "{dft}"
    );
    // Halfway, results/ ranks what the latest step kept, without final columns,
    // and has no ensemble yet.
    let summary = fs::read_to_string(job.join("results/summary.csv")).unwrap();
    assert!(
        summary.contains("\n1,c001,,,,-13.10000000,-158.12345600,"),
        "{summary}"
    );
    assert!(summary.contains("\n2,c004,,,,"), "{summary}");
    assert!(!job.join("results/ensemble.xyz").exists());
    assert!(!job.join("results/structures").exists());
    assert!(job.join("results/held/held.xyz").exists());
    // The page offers dft's selection, which picks what ORCA runs, among the two
    // structures that passed; the held ones are not candidates.
    let report = report_data(&fs::read_to_string(job.join("results/report.html")).unwrap());
    let selection = &report["selection"];
    assert_eq!(selection["target"], "dft");
    assert_eq!(selection["keep"]["preset"], "standard");
    assert_eq!(selection["free_energy"], false);
    assert_eq!(selection["kept"], serde_json::json!(["c001", "c004"]));
    let candidates = selection["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|candidate| candidate["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(candidates, ["c001", "c004"]);
    // From the folder above, with a second job there, `status` is one table that
    // counts held structures by what held them.
    fs::create_dir_all(dir.join("second")).unwrap();
    fs::write(dir.join("second/butane.xyz"), xyz(&butane(), "second")).unwrap();
    stdout(&sayukiclus(
        &dir.join("second"),
        &home,
        &["new", "butane.xyz", "-o", "."],
    ));
    let table = stdout(&sayukiclus(&dir, &home, &["status"]));
    assert!(
        table.contains("\nbutane  2/3 dft done     2 converged, 1 unconverged, 1 imaginary freq  you: review, then sayukiclus go butane\n"),
        "{table}"
    );
    assert!(table.contains("\nsecond  0/3 sample next  -"), "{table}");
    let input = fs::read_to_string(job.join(".sayuki/dft/c001/input.gjf")).unwrap();
    assert!(
        input.contains("#P PBE1PBE/6-31G(d,p) EmpiricalDispersion=GD3BJ Int=UltraFine Opt Freq SCRF=(IEFPCM,Solvent=Water)"),
        "{input}"
    );
    assert!(input.contains("butane dft c001\n\n0 1\n"), "{input}");

    let sp = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        sp.contains("Final (G = sp.E + dft.Gcorr, 298.15 K): 2 structures"),
        "{sp}"
    );
    // Only the structures that passed the Gaussian step reach ORCA.
    assert_eq!(
        fs::read_to_string(dir.join("orca-runs")).unwrap(),
        "c001\nc004\n"
    );
    let input = fs::read_to_string(job.join(".sayuki/sp/c001/input.inp")).unwrap();
    assert!(
        input.starts_with("! wB97M-V def2-TZVPP TightSCF\n%pal nprocs 1 end\n"),
        "{input}"
    );
    assert!(input.contains("SMDsolvent \"water\""), "{input}");

    let state = state(&job);
    let dft = &state["steps"][1]["results"];
    assert_eq!(dft["c002"]["state"], "suspicious");
    assert_eq!(dft["c003"]["state"], "unconverged");
    let gcorr = dft["c001"]["thermo"]["gcorr"].as_f64().unwrap();
    let final_g = state["final_result"]["entries"][0]["energy_hartree"]
        .as_f64()
        .unwrap();
    assert!((final_g - (-158.512345678 + gcorr)).abs() < 1e-9);

    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    assert!(ensemble.contains("id=c001 G="), "{ensemble}");
    assert!(ensemble.contains("id=c004 G="), "{ensemble}");
    assert!(
        !ensemble.contains("c002") && !ensemble.contains("c003"),
        "{ensemble}"
    );

    // results/ (section 9.1): a table Excel opens, one file per final structure,
    // what each step kept, the held structures with their logs and paths, the
    // outputs of the lowest structures, and the methods.
    let summary = fs::read_to_string(job.join("results/summary.csv")).unwrap();
    let mut rows = summary.lines();
    assert_eq!(
        rows.next().unwrap(),
        "\u{feff}rank,id,dG_kcal,population_pct,G_hartree,sample_E_hartree,dft_E_hartree,dft_G_hartree,sp_E_hartree,imaginary,frame,vmd_frame"
    );
    let first = rows.next().unwrap();
    assert!(first.starts_with("1,c001,0.00,"), "{summary}");
    assert!(first.contains(",-158.12345600,"), "{summary}");
    assert!(first.contains(",-158.51234568,"), "{summary}");
    assert!(first.ends_with(",0,1,0"), "{summary}");
    assert!(
        rows.next().unwrap().starts_with("2,c004,0.93,"),
        "{summary}"
    );
    assert_eq!(rows.next(), None, "{summary}");

    let gjf = fs::read_to_string(job.join("results/structures/01_c001_dG0.00.gjf")).unwrap();
    assert!(
        gjf.starts_with("#\n\nc001 rank 1 dG 0.00 kcal/mol G -158.39"),
        "{gjf}"
    );
    assert!(gjf.contains("\n\n0 1\nC      0.00000000"), "{gjf}");
    assert!(gjf.ends_with("\n\n"), "{gjf}");
    assert!(job.join("results/structures/01_c001_dG0.00.xyz").exists());
    assert!(job.join("results/structures/02_c004_dG0.93.gjf").exists());

    let kept = fs::read_to_string(job.join("results/steps/2-dft.xyz")).unwrap();
    assert!(
        kept.contains("id=c001 step=dft E=-158.1234560000 dE_kcal=0.000 G=-158.01"),
        "{kept}"
    );
    assert!(
        kept.contains("standard_state=molar standard_concentration_m=1"),
        "{kept}"
    );
    assert!(kept.contains("id=c004 step=dft"), "{kept}");
    assert!(!kept.contains("c002") && !kept.contains("c003"), "{kept}");
    assert!(job.join("results/steps/1-sample.xyz").exists());
    assert!(job.join("results/steps/3-sp.xyz").exists());

    let held = fs::read_to_string(job.join("results/held/held.xyz")).unwrap();
    assert!(
        held.contains("id=c002 step=dft state=suspicious geometry=last reason=\"1 imaginary frequency, lowest -303.7 cm-1\""),
        "{held}"
    );
    assert!(
        held.contains("id=c003 step=dft state=unconverged geometry=last reason=\"Gaussian optimization ran out of cycles\""),
        "{held}"
    );
    let log = fs::read_to_string(job.join("results/held/c003_dft.log")).unwrap();
    assert!(log.contains("Number of steps exceeded"), "{log}");
    // The fake Gaussian prints c002's orientation twice and c003's once.
    let path = fs::read_to_string(job.join("results/held/c002_dft_trj.xyz")).unwrap();
    assert!(path.contains("id=c002 step=dft geometry=2/2"), "{path}");
    let path = fs::read_to_string(job.join("results/held/c003_dft_trj.xyz")).unwrap();
    assert!(path.contains("id=c003 step=dft geometry=1/1"), "{path}");

    for log in [
        "01_c001_dft.log",
        "01_c001_sp.log",
        "02_c004_dft.log",
        "02_c004_sp.log",
    ] {
        assert!(job.join("results/logs").join(log).exists(), "{log}");
    }

    let methods = fs::read_to_string(job.join("results/methods.txt")).unwrap();
    for line in [
        "Structure: butane.xyz, 14 atoms, charge 0, multiplicity 1",
        "2. dft: Gaussian, optimization and frequencies, #P PBE1PBE/6-31G(d,p) EmpiricalDispersion=GD3BJ Int=UltraFine Opt Freq SCRF=(IEFPCM,Solvent=Water) (built-in). Keep \"standard\": energy window 3 kcal/mol, duplicates removed at RMSD 0.2 Å.",
        "3. sp: ORCA, single point, ! wB97M-V def2-TZVPP TightSCF (built-in) [%cpcm | smd true | SMDsolvent \"water\" | end].",
        "Final energy: G = sp.E + dft.Gcorr, kept with \"final\"",
        "2. dft (gaussian optfreq): 2 converged, 1 unconverged, 1 suspicious; kept 2",
    ] {
        assert!(methods.contains(line), "{line}\n{methods}");
    }

    // report.html (section 9.2) holds the same ranking and held structures as the
    // files beside it, as data the page only draws, and loads nothing.
    let page = fs::read_to_string(job.join("results/report.html")).unwrap();
    assert!(page.contains("default-src 'none'"));
    assert!(!page.contains("<script src") && !page.contains("https://"));
    let report = report_data(&page);
    assert_eq!(report["job"], "butane");
    assert_eq!(report["formula"], "C4H10");
    assert_eq!(report["energy_key"], "G");
    assert_eq!(report["finished"], true);
    assert_eq!(report["ensemble"][0]["id"], "c001");
    assert_eq!(report["ensemble"][1]["id"], "c004");
    assert_eq!(
        report["ensemble"][0]["files"],
        serde_json::json!([
            "structures/01_c001_dG0.00.gjf",
            "structures/01_c001_dG0.00.xyz",
            "logs/01_c001_dft.log",
            "logs/01_c001_sp.log"
        ])
    );
    assert_eq!(
        report["steps"][1]["outcome"],
        "2 converged, 1 unconverged, 1 imaginary freq; kept 2"
    );
    let held = report["held"].as_array().unwrap();
    // A conformer CREST broke is drawn with that bond, against the structure it
    // was sampled from: atoms C3 and C4, 0-based 2 and 3.
    let c005 = held.iter().find(|held| held["id"] == "c005").unwrap();
    assert_eq!(c005["step"], "sample");
    assert_eq!(c005["checks"], serde_json::json!(["bond change"]));
    let picture = &report["structures"][c005["picture"].as_u64().unwrap() as usize];
    assert_eq!(picture["broken"], serde_json::json!([2, 3]));
    assert_eq!(picture["formed"], serde_json::json!([]));
    let c002 = held.iter().find(|held| held["id"] == "c002").unwrap();
    assert_eq!(c002["checks"], serde_json::json!(["imaginary freq"]));
    assert!((c002["imaginary_cm"][0].as_f64().unwrap() + 303.73).abs() < 0.01);
    assert_eq!(
        c002["files"],
        serde_json::json!(["held/c002_dft.log", "held/c002_dft_trj.xyz"])
    );
    let c003 = held.iter().find(|held| held["id"] == "c003").unwrap();
    assert_eq!(c003["state"], "unconverged");
    assert_eq!(c003["geometry"], "last");
    // Under each held structure, the geometry the gate compared it with, fitted
    // onto it: c005's parent has C3-C4 bonded, c005 does not.
    let ghost = &report["structures"][c005["overlay"].as_u64().unwrap() as usize];
    let bonds = ghost["bonds"].as_array().unwrap();
    assert!(bonds.chunks(2).any(|pair| pair == [2, 3]), "{ghost}");
    assert!(c005["overlay_rmsd"].as_f64().unwrap() > 0.0);
    assert!(c002["overlay"].is_u64() && c003["overlay"].is_u64());
    // The final ensemble may be selected again in the page, from the two sums
    // the final selection chose among, starting from the rule that chose them.
    let selection = &report["selection"];
    assert_eq!(selection["target"], "final");
    assert_eq!(selection["keep"]["preset"], "final");
    assert_eq!(selection["kept"], serde_json::json!(["c001", "c004"]));
    assert_eq!(selection["free_energy"], true);
    assert_eq!(selection["left_out"], 0);
    let candidates = selection["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 2);
    // A candidate's picture is its entry's.
    assert_eq!(candidates[0]["picture"], report["ensemble"][0]["picture"]);
    assert_eq!(selection["presets"].as_array().unwrap().len(), 4);
    // One picture for each final structure and each held one, and one under each
    // held one, all of 14 atoms.
    let pictures = report["structures"].as_array().unwrap();
    assert_eq!(pictures.len(), 8);
    assert!(pictures
        .iter()
        .all(|picture| picture["xyz"].as_array().unwrap().len() == 42));
    assert_eq!(report["symbols"].as_array().unwrap().len(), 14);
    assert!(report["files"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!("summary.csv")));
    assert!(
        report["next"].as_str().unwrap().contains("finished"),
        "{}",
        report["next"]
    );

    // `job results` rebuilds the folder from the state alone.
    fs::remove_dir_all(job.join("results")).unwrap();
    let rebuilt = stdout(&sayukiclus(&job, &home, &["results"]));
    assert!(
        rebuilt.contains("Rebuilt results/ from the final ensemble"),
        "{rebuilt}"
    );
    assert_eq!(
        fs::read_to_string(job.join("results/summary.csv")).unwrap(),
        summary
    );
}

// An interrupted `go` runs again only the calculations that did not finish. The
// fake Gaussian kills the sayukiclus process (its grandparent) the first time it
// reaches c003, as a lost login session would.
#[cfg(unix)]
#[test]
fn an_interrupted_step_reruns_only_unfinished_calculations() {
    let dir = temp_dir("job-resume");
    let home = dir.join("home");
    let crest = fake_crest(&dir);
    let real = fake_gaussian_optfreq(&dir);
    let gaussian = dir.join("interrupting-g16");
    write_program(
        &gaussian,
        &format!(
            r#"#!/bin/sh
id=$(basename "$PWD")
echo "$id" >> '{runs}'
if [ "$id" = c003 ] && [ ! -e '{marker}' ]; then
  touch '{marker}'
  kill -9 "$(ps -o ppid= -p $PPID | tr -d ' ')"
  exit 1
fi
exec '{real}'
"#,
            runs = dir.join("gaussian-runs").display(),
            marker = dir.join("interrupted").display(),
            real = real.display()
        ),
    );
    write_site(&home, &[("crest", &crest), ("gaussian", &gaussian)]);
    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();
    stdout(&sayukiclus(&dir, &home, &["new", "butane.xyz"]));
    let job = dir.join("butane");
    stdout(&sayukiclus(&job, &home, &["go"]));

    let killed = sayukiclus(&job, &home, &["go"]);
    assert!(!killed.status.success());
    assert!(job.join(".sayuki/dft/c002/exit_code").exists());
    assert!(!job.join(".sayuki/dft/c003/exit_code").exists());
    // The batch was saved before its first calculation, so the next go finds it.
    let batch = &state(&job)["steps"][1]["running"]["ids"];
    assert_eq!(batch.as_array().unwrap().len(), 4, "{batch}");
    let stopped = stdout(&sayukiclus(&job, &home, &["status"]));
    assert!(
        stopped.contains("stopped  dft (gaussian optfreq): 2 of 4 calculations finished"),
        "{stopped}"
    );
    assert!(
        stopped.contains("Next: run `sayukiclus go` to finish step dft, which was interrupted."),
        "{stopped}"
    );

    let resumed = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        resumed.contains("2 converged, 1 unconverged, 1 suspicious; kept 2"),
        "{resumed}"
    );
    assert_eq!(
        fs::read_to_string(dir.join("gaussian-runs")).unwrap(),
        "c001\nc002\nc003\nc003\nc004\n"
    );
}

// A person settles the held structures of the dft step. The unconverged c003 cannot
// be accepted; a retry runs it again from its last geometry and it converges. The
// saddle point c002 is dropped. Converged structures have nothing to retry, and
// once the sp step has started, the dft step can no longer change.
#[cfg(unix)]
#[test]
fn held_structures_are_retried_or_dropped_and_the_gate_still_rules() {
    let (home, job) = standard_job("job-review", |toml| toml);
    stdout(&sayukiclus(&job, &home, &["go"]));
    stdout(&sayukiclus(&job, &home, &["go"]));

    let unconverged = refused(&sayukiclus(
        &job,
        &home,
        &["accept", "c003", "--reason", "close enough"],
    ));
    assert!(
        unconverged.contains("c003 is unconverged in step dft")
            && unconverged.contains("Retry it (`sayukiclus retry c003`) or drop it."),
        "{unconverged}"
    );
    let converged = refused(&sayukiclus(&job, &home, &["retry", "c001"]));
    assert!(
        converged.contains(
            "c001 converged in step dft with the method job.toml gives the step; there is nothing to retry"
        ),
        "{converged}"
    );
    let earlier = refused(&sayukiclus(&job, &home, &["drop", "c005"]));
    assert!(
        earlier.contains("c005 is in step sample, but only the latest step, dft, can change"),
        "{earlier}"
    );
    let no_reason = refused(&sayukiclus(&job, &home, &["accept", "c002"]));
    assert!(no_reason.contains("accept needs a reason"), "{no_reason}");

    // The retry runs with a method changed in job.toml first; the structures that
    // already ran keep theirs in methods.txt (issue #5).
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        toml + "\n[[step]]\nname = \"dft\"\nmethod = \"B3LYP/6-31G(d)\"\n",
    )
    .unwrap();

    // Prepared first: the inputs are written and nothing runs until go.
    let prepared = stdout(&sayukiclus(
        &job,
        &home,
        &["retry", "--all-unconverged", "--prepare"],
    ));
    assert!(
        prepared.contains("A retry of c003 in step dft from the last geometry.\nPrepared without running: .sayuki/dft/c003."),
        "{prepared}"
    );
    assert!(job.join(".sayuki/dft/c003/input.gjf").exists());
    assert!(!job.join(".sayuki/dft/c003/run.log").exists());
    let ready = stdout(&sayukiclus(&job, &home, &["status"]));
    assert!(
        ready.contains("ready    dft (gaussian optfreq): prepared, not started")
            && ready.contains("Next: run `sayukiclus go` to run step dft."),
        "{ready}"
    );
    let retried = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        retried.contains("3 converged, 1 suspicious; kept 3"),
        "{retried}"
    );
    assert!(retried.contains("for step sp (3 structures)"), "{retried}");
    let first_attempt = fs::read_to_string(job.join(".sayuki/dft/c003.attempt1/run.log")).unwrap();
    assert!(first_attempt.contains("NStep"), "{first_attempt}");
    let dft = &state(&job)["steps"][1]["units"];
    assert_eq!(dft["c003"]["attempts"], 2);
    assert_eq!(dft["c003"]["state"], "converged");
    let methods = fs::read_to_string(job.join("results/methods.txt")).unwrap();
    assert!(
        methods.contains("2. dft: Gaussian, optimization and frequencies, #P PBE1PBE/6-31G(d,p) EmpiricalDispersion=GD3BJ Int=UltraFine Opt Freq (built-in) for c001, c002, c004; #P B3LYP/6-31G(d) Opt Freq for c003 (attempt 2). Keep"),
        "{methods}"
    );

    let dropped = stdout(&sayukiclus(
        &job,
        &home,
        &["drop", "c002", "--reason", "saddle point"],
    ));
    assert!(
        dropped.contains("Dropped c002 in step dft: saddle point"),
        "{dropped}"
    );
    assert!(
        dropped.contains("3 converged, 1 suspicious, 1 dropped; kept 3"),
        "{dropped}"
    );
    assert!(!dropped.contains("Held, not passed"), "{dropped}");
    let status = stdout(&sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains("Decided by hand:\n  dft c002 dropped: saddle point"),
        "{status}"
    );

    let sp = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        sp.contains("Final (G = sp.E + dft.Gcorr, 298.15 K): 3 structures"),
        "{sp}"
    );
    let late = refused(&sayukiclus(
        &job,
        &home,
        &["accept", "c002", "--reason", "after all"],
    ));
    assert!(
        late.contains("c002 is in step dft, but only the latest step, sp, can change"),
        "{late}"
    );
}

// `pilot = 2` on the dft step runs the two lowest conformers and stops, whatever
// the advance mode; the next go runs the other two.
#[cfg(unix)]
#[test]
fn a_pilot_runs_the_lowest_structures_first_and_stops() {
    let (home, job) = standard_job("job-pilot", |toml| {
        toml + "\n[[step]]\nname = \"dft\"\npilot = 2\n"
    });
    stdout(&sayukiclus(&job, &home, &["go"]));

    let pilot = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        pilot.contains("1 converged, 1 suspicious; kept 1"),
        "{pilot}"
    );
    assert!(
        pilot.contains("Pilot: 2 of the 4 structures of step dft ran. Check them, then run `sayukiclus go` for the other 2."),
        "{pilot}"
    );
    assert!(job.join(".sayuki/dft/c002").exists());
    assert!(!job.join(".sayuki/dft/c003").exists());
    let status = stdout(&sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains(
            "pilot    dft (gaussian optfreq): 1 converged, 1 suspicious; kept 1; 2 waiting"
        ),
        "{status}"
    );
    assert!(status.contains("later    sp (orca sp)"), "{status}");
    let waiting = refused(&sayukiclus(&job, &home, &["retry", "c003"]));
    assert!(
        waiting.contains("c003 has not run in step dft yet"),
        "{waiting}"
    );

    let rest = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        rest.contains("2 converged, 1 unconverged, 1 suspicious; kept 2"),
        "{rest}"
    );
    assert!(rest.contains("for step sp (2 structures)"), "{rest}");
}

// The first step's pilot runs the lowest structures by the energies the input file
// gives them, whatever their order there; the IDs stay in file order (issue #7).
#[cfg(unix)]
#[test]
fn a_first_step_pilot_runs_the_lowest_input_frames() {
    let dir = temp_dir("job-pilot-input-energies");
    let home = dir.join("home");
    let xtb = dir.join("fake-xtb");
    write_program(
        &xtb,
        r#"#!/bin/sh
cp "$1" xtbopt.xyz
echo "   *** GEOMETRY OPTIMIZATION CONVERGED AFTER 12 ITERATIONS ***"
echo "          | TOTAL ENERGY              -13.100000000000 Eh   |"
echo " normal termination of xtb"
"#,
    );
    write_site(&home, &[("xtb", &xtb)]);
    let job = dir.join("frames");
    fs::create_dir_all(&job).unwrap();
    let frames = [
        xyz(&butane(), "  -13.09000000"),
        xyz(&rotate_c3_end(&butane(), -120.0), "  -13.10500000"),
        xyz(&rotate_c3_end(&butane(), -80.0), "  -13.09500000"),
    ]
    .concat();
    fs::write(job.join("frames.xyz"), frames).unwrap();
    fs::write(
        job.join("job.toml"),
        "schema = 1\n\n[molecule]\nstructure = \"frames.xyz\"\ncharge = 0\nmultiplicity = 1\n\n[route]\npreset = \"custom\"\n\n[[step]]\nname = \"pre\"\nkind = \"opt\"\nprogram = \"xtb\"\nkeep = \"all\"\npilot = 1\n\n[final]\nenergy = \"pre.E\"\n",
    )
    .unwrap();

    let pilot = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        pilot.contains("Pilot: 1 of the 3 structures of step pre ran."),
        "{pilot}"
    );
    assert!(job.join(".sayuki/pre/c002").exists());
    assert!(!job.join(".sayuki/pre/c001").exists());
    let state = state(&job);
    assert_eq!(
        state["steps"][0]["inputs"],
        serde_json::json!(["c002", "c003", "c001"])
    );
    assert_eq!(state["structures"]["c002"]["origin"], "input frame 2");
    assert_eq!(
        state["molecule"],
        serde_json::json!({"charge": 0, "multiplicity": 1})
    );

    // A solvent written into job.toml by hand after the pilot would rank the rest,
    // solvated, with the gas-phase pilot; go refuses until it is taken out again
    // (issue #3).
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        toml.replace(
            "multiplicity = 1\n",
            "multiplicity = 1\nsolvent = \"water\"\n",
        ),
    )
    .unwrap();
    let changed = refused(&sayukiclus(&job, &home, &["go"]));
    assert!(
        changed.contains("the molecule in job.toml changed after its calculations started (solvent Water, was gas phase)"),
        "{changed}"
    );
    assert!(!job.join(".sayuki/pre/c003").exists());
    fs::write(job.join("job.toml"), toml).unwrap();
    let rest = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(rest.contains("pre (xtb opt): 3 converged"), "{rest}");
}

// With advance = "auto", one go runs on until a step holds more than max_held of
// its structures. The sampling step holds 1 of 5 (the broken conformer), which the
// default 0.1 does not allow; at 0.3 the route goes on, retries the unconverged
// c003 once by itself, passes 1 of 4 held in dft, and finishes.
#[cfg(unix)]
#[test]
fn automatic_advance_goes_on_only_while_few_structures_are_held() {
    let (home, job) = standard_job("job-auto", |toml| {
        toml.replacen("advance = \"review\"", "advance = \"auto\"", 1)
    });
    let first = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        first.contains("Automatic advance stopped: step sample holds 1 of its 5 structures, more than max_held 0.10 allows."),
        "{first}"
    );
    assert!(!job.join(".sayuki/dft").exists());

    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        toml.replacen(
            "advance = \"auto\"",
            "advance = \"auto\"\nmax_held = 0.3",
            1,
        ),
    )
    .unwrap();
    let rest = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        rest.contains("Retrying 1 unconverged structure once from its last geometry: c003"),
        "{rest}"
    );
    assert!(
        rest.contains("Advancing automatically to step sp (3 structures)."),
        "{rest}"
    );
    assert!(
        rest.contains("Final (G = sp.E + dft.Gcorr, 298.15 K): 3 structures"),
        "{rest}"
    );
    assert!(rest.contains("The route is finished."), "{rest}");
    let dft = &state(&job)["steps"][1]["units"];
    assert_eq!(dft["c003"]["attempts"], 2);
    assert_eq!(dft["c002"]["state"], "suspicious");
    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    assert!(!ensemble.contains("c002"), "{ensemble}");
}

// A custom route on a transition-metal core: the optimization converges with the
// apical Pd-N bond stretched from 2.20 to 3.05 A, as a real [Pd(NH3)5]2+ run did.
// Gaussian's own converged line is not enough; the topology check holds it.
#[cfg(unix)]
#[test]
fn a_converged_optimization_that_breaks_a_metal_bond_is_held() {
    let dir = temp_dir("job-pd");
    let home = dir.join("home");
    let gaussian = dir.join("fake-g16");
    write_program(
        &gaussian,
        &format!(
            r#"#!/bin/sh
{GAUSSIAN_ORIENTATION}
moved=$(printf '%s\n' "$coords" | awk 'NR==6{{$4="3.050000"}}{{print}}')
echo " Berny optimization."
orientation "$coords"
echo " SCF Done:  E(RPBE1PBE) =  -380.101000     A.U. after   15 cycles"
echo "    -- Stationary point found."
orientation "$moved"
echo " Normal termination of Gaussian 16 at Mon Jan  5 10:00:00 2026."
"#
        ),
    );
    write_site(&home, &[("gaussian", &gaussian)]);
    let job = dir.join("pd");
    fs::create_dir_all(&job).unwrap();
    fs::write(
        job.join("pd.gjf"),
        "%NProcShared=4\n#P PBE1PBE/def2SVP Opt\n\nPd core\n\n2 1\nPd 0.000 0.000 0.000\nN 2.050 0.000 0.000\nN -2.050 0.000 0.000\nN 0.000 2.050 0.000\nN 0.000 -2.050 0.000\nN 0.000 0.000 2.200\n\n",
    )
    .unwrap();
    fs::write(
        job.join("job.toml"),
        "schema = 1\n\n[molecule]\nstructure = \"pd.gjf\"\n\n[route]\npreset = \"custom\"\n\n[[step]]\nname = \"opt\"\nkind = \"opt\"\nprogram = \"gaussian\"\n\n[final]\nenergy = \"opt.E\"\n",
    )
    .unwrap();

    let check = stdout(&sayukiclus(&job, &home, &["check"]));
    assert!(check.contains("charge 2, multiplicity 1"), "{check}");
    assert!(check.contains("method from-input (pd.gjf)"), "{check}");

    let ran = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        ran.contains(
            "opt input suspicious  bond Pd1-N6 broken (2.20 -> 3.05 A); Pd1 coordination 5 -> 4"
        ),
        "{ran}"
    );
    assert!(
        ran.contains("no structure reached the end of the route"),
        "{ran}"
    );
    assert!(!job.join("results/ensemble.xyz").exists());

    // A person who knows the apical ammine leaves in this intermediate accepts it,
    // which finishes the route; a drop takes the ensemble away again, and a second
    // accept undoes the drop.
    let accepted = stdout(&sayukiclus(
        &job,
        &home,
        &[
            "accept",
            "input",
            "--reason",
            "the apical ammine leaves here",
        ],
    ));
    assert!(
        accepted.contains("Accepted input in step opt: the apical ammine leaves here"),
        "{accepted}"
    );
    assert!(
        accepted.contains("1 suspicious, 1 accepted; kept 1"),
        "{accepted}"
    );
    assert!(
        accepted.contains("Final (E = opt.E, 298.15 K): 1 structures"),
        "{accepted}"
    );
    assert!(job.join("results/ensemble.xyz").exists());
    stdout(&sayukiclus(&job, &home, &["drop", "input"]));
    assert!(!job.join("results/ensemble.xyz").exists());
    stdout(&sayukiclus(
        &job,
        &home,
        &["accept", "input", "--reason", "dropped by mistake"],
    ));
    assert!(job.join("results/ensemble.xyz").exists());

    let input = fs::read_to_string(job.join(".sayuki/opt/input/input.gjf")).unwrap();
    // Link 0 lines of the uploaded file are dropped: cores and memory are the site's.
    assert!(
        input.starts_with(
            "%NProcShared=1\n%Mem=3072MB\n#P PBE1PBE/def2SVP Opt\n\npd opt input\n\n2 1\n"
        ),
        "{input}"
    );
}

// An open-shell single point whose <S**2> is far from S(S+1): 0.9594 is what UHF
// gave for the allyl radical, against 0.75.
#[cfg(unix)]
#[test]
fn spin_contamination_holds_an_open_shell_structure() {
    let dir = temp_dir("job-spin");
    let home = dir.join("home");
    let gaussian = dir.join("fake-g16");
    write_program(
        &gaussian,
        "#!/bin/sh\ncat >/dev/null\necho ' SCF Done:  E(UHF) =  -115.873000     A.U. after   20 cycles'\necho ' <Sx>= 0.0000 <Sy>= 0.0000 <Sz>= 0.5000 <S**2>= 0.9594 S= 0.5997'\necho ' Normal termination of Gaussian 16 at Mon Jan  5 10:00:00 2026.'\n",
    );
    write_site(&home, &[("gaussian", &gaussian)]);
    let job = dir.join("allyl");
    fs::create_dir_all(&job).unwrap();
    fs::write(
        job.join("allyl.xyz"),
        "8\nallyl radical\nC 0.000 0.000 0.000\nC 1.230 0.700 0.000\nC -1.230 0.700 0.000\nH 0.000 -1.080 0.000\nH 2.150 0.130 0.000\nH 1.280 1.780 0.000\nH -2.150 0.130 0.000\nH -1.280 1.780 0.000\n",
    )
    .unwrap();
    fs::write(
        job.join("job.toml"),
        "schema = 1\n\n[molecule]\nstructure = \"allyl.xyz\"\ncharge = 0\nmultiplicity = 2\n\n[route]\npreset = \"custom\"\n\n[[step]]\nname = \"sp\"\nkind = \"sp\"\nprogram = \"gaussian\"\nmethod = \"UHF/3-21G\"\n\n[final]\nenergy = \"sp.E\"\n",
    )
    .unwrap();
    let ran = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        ran.contains("sp input suspicious  <S**2> 0.9594, expected 0.7500 for multiplicity 2"),
        "{ran}"
    );
    let input = fs::read_to_string(job.join(".sayuki/sp/input/input.gjf")).unwrap();
    assert!(
        input.contains("#P UHF/3-21G\n\nallyl sp input\n\n0 2\n"),
        "{input}"
    );
}

#[cfg(unix)]
#[test]
fn go_refuses_to_start_a_program_it_cannot_find() {
    let dir = temp_dir("job-missing");
    let home = dir.join("home");
    write_site(&home, &[("crest", &dir.join("no-such-crest"))]);
    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();
    stdout(&sayukiclus(&dir, &home, &["new", "butane.xyz", "--quick"]));
    let job = dir.join("butane");
    let output = sayukiclus(&job, &home, &["go"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("step sample cannot start"), "{stderr}");
    assert!(stderr.contains("FAIL  CREST:"), "{stderr}");
    assert!(!job.join(".sayuki/sample").exists());

    let again = sayukiclus(&dir, &home, &["new", "butane.xyz", "--quick"]);
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("already exists; pass --force"));
}

#[test]
fn site_export_carries_templates_to_another_user() {
    let dir = temp_dir("site-export");
    let home = dir.join("home");
    fs::create_dir_all(home.join("methods")).unwrap();
    fs::write(
        home.join("methods/pbe0.gjf"),
        "#P PBE1PBE/def2SVP Opt Freq\n\n{title}\n\n{charge} {multiplicity}\n{coordinates}\n\n",
    )
    .unwrap();
    fs::write(
        home.join("site.toml"),
        "schema = 1\n\n[programs.gaussian]\nload = \"module load gaussian/16\"\n\n[methods]\n\"PBE0/def2-SVP\" = \"methods/pbe0.gjf\"\n",
    )
    .unwrap();
    let shown = stdout(&sayukiclus(&dir, &home, &["site", "show"]));
    assert!(shown.contains("module load gaussian/16"), "{shown}");
    assert!(shown.contains("#P PBE1PBE/def2SVP Opt Freq"), "{shown}");

    let exported = stdout(&sayukiclus(
        &dir,
        &home,
        &["site", "export", "-o", "group-site.toml"],
    ));
    assert!(
        exported.contains("sayukiclus site import group-site.toml"),
        "{exported}"
    );

    let other = dir.join("other-home");
    let imported = stdout(&sayukiclus(
        &dir,
        &other,
        &["site", "import", "group-site.toml"],
    ));
    assert!(imported.contains("Imported group-site.toml"), "{imported}");
    let copy = fs::read_to_string(other.join("site.toml")).unwrap();
    assert!(copy.contains("#P PBE1PBE/def2SVP Opt Freq"), "{copy}");
    let shown = stdout(&sayukiclus(&dir, &other, &["site", "show"]));
    assert!(shown.contains("module load gaussian/16"), "{shown}");
}

// A custom route from a multi-structure file through the xTB and ORCA adapters. The
// frames become c001.. in file order. xTB leaves `xtbopt.xyz`, an energy, and a
// normal termination behind when it runs out of cycles, as 6.7.1 does, so only its
// own "FAILED TO CONVERGE" line tells c002 apart; the result file must not pass it
// on. ORCA's optimized geometry is read from its log.
#[cfg(unix)]
#[test]
fn xtb_and_orca_optimizations_need_their_converged_lines() {
    let dir = temp_dir("job-xtb-orca");
    let home = dir.join("home");
    let xtb = dir.join("fake-xtb");
    write_program(
        &xtb,
        r#"#!/bin/sh
id=$(basename "$PWD")
cp "$1" xtbopt.xyz
case "$id" in
  c001) e=-13.100000000000 ;;
  c002) e=-13.098000000000 ;;
  *) e=-13.097000000000 ;;
esac
if [ "$id" = c002 ]; then
  echo "   *** FAILED TO CONVERGE GEOMETRY OPTIMIZATION IN 3 ITERATIONS ***"
else
  echo "   *** GEOMETRY OPTIMIZATION CONVERGED AFTER 12 ITERATIONS ***"
fi
echo "          | TOTAL ENERGY              $e Eh   |"
echo " normal termination of xtb"
"#,
    );
    let orca = dir.join("fake-orca");
    write_program(
        &orca,
        r#"#!/bin/sh
id=$(basename "$PWD")
coords=$(awk '/^\* *xyz/{f=1;next} f&&/^\*/{exit} f{print}' "$1")
case "$id" in
  c001) e=-158.300000000 ;;
  *) e=-158.299000000 ;;
esac
echo "                     *       Geometry Optimization Run      *"
echo "               *                SCF CONVERGED AFTER  10 CYCLES     *"
echo "                    ***        THE OPTIMIZATION HAS CONVERGED     ***"
echo "---------------------------------"
echo "CARTESIAN COORDINATES (ANGSTROEM)"
echo "---------------------------------"
printf '%s\n' "$coords" | awk '{printf "  %-2s %12.6f %12.6f %12.6f\n", $1, $2, $3 + 0.01, $4}'
echo ""
echo "FINAL SINGLE POINT ENERGY      $e"
echo "                             ****ORCA TERMINATED NORMALLY****"
"#,
    );
    write_site(&home, &[("xtb", &xtb), ("orca", &orca)]);
    let job = dir.join("frames");
    fs::create_dir_all(&job).unwrap();
    let ensemble = crest_ensemble();
    let three = ensemble.lines().take(3 * 16).collect::<Vec<_>>().join("\n") + "\n";
    fs::write(job.join("frames.xyz"), three).unwrap();
    fs::write(
        job.join("job.toml"),
        "schema = 1\n\n[molecule]\nstructure = \"frames.xyz\"\ncharge = 0\nmultiplicity = 1\n\n[route]\npreset = \"custom\"\n\n[[step]]\nname = \"pre\"\nkind = \"opt\"\nprogram = \"xtb\"\nkeep = \"all\"\n\n[[step]]\nname = \"dft\"\nkind = \"opt\"\nprogram = \"orca\"\nmethod = \"r2SCAN-3c\"\n\n[final]\nenergy = \"dft.E\"\n",
    )
    .unwrap();

    let pre = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        pre.contains("pre (xtb opt): 2 converged, 1 unconverged; kept 2"),
        "{pre}"
    );
    assert!(
        pre.contains("pre c002 unconverged xTB optimization ran out of cycles"),
        "{pre}"
    );
    let script = fs::read_to_string(job.join(".sayuki/pre/c001/run.sh")).unwrap();
    assert!(
        script.contains("input.xyz --opt --gfn 2 --chrg 0 --uhf 0 -P 1 > run.log 2>&1"),
        "{script}"
    );

    let dft = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(dft.contains("dft (orca opt): 2 converged; kept 2"), "{dft}");
    assert!(!job.join(".sayuki/dft/c002").exists());
    let input = fs::read_to_string(job.join(".sayuki/dft/c001/input.inp")).unwrap();
    assert!(
        input.starts_with("! r2SCAN-3c Opt\n%pal nprocs 1 end\n"),
        "{input}"
    );

    let state = state(&job);
    assert_eq!(state["structures"]["c003"]["origin"], "input frame 3");
    let moved = state["steps"][1]["results"]["c001"]["atoms"][0]["y"]
        .as_f64()
        .unwrap();
    assert!((moved - 0.01).abs() < 1e-9, "{moved}");
    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    assert!(ensemble.contains("id=c001 E=-158.3000000000"), "{ensemble}");
}

// A killed xTB leaves `xtbopt.xyz` cut off mid-line. c002 is killed with SIGKILL
// after writing part of it, and c003 prints its converged line but leaves the same
// cut file. Each fails on its own, and the batch is wrapped up rather than left
// running for every later wrap-up to stop at the same file (issue #4).
#[cfg(unix)]
#[test]
fn a_damaged_xtb_result_fails_its_structure_and_not_the_batch() {
    let dir = temp_dir("job-xtb-damaged");
    let home = dir.join("home");
    let xtb = dir.join("fake-xtb");
    write_program(
        &xtb,
        r#"#!/bin/sh
id=$(basename "$PWD")
if [ "$id" = c001 ]; then
  cp "$1" xtbopt.xyz
else
  head -c 60 "$1" > xtbopt.xyz
fi
[ "$id" = c002 ] && kill -9 $$
echo "   *** GEOMETRY OPTIMIZATION CONVERGED AFTER 12 ITERATIONS ***"
echo "          | TOTAL ENERGY              -13.100000000000 Eh   |"
echo " normal termination of xtb"
"#,
    );
    write_site(&home, &[("xtb", &xtb)]);
    let job = dir.join("frames");
    fs::create_dir_all(&job).unwrap();
    let ensemble = crest_ensemble();
    let three = ensemble.lines().take(3 * 16).collect::<Vec<_>>().join("\n") + "\n";
    fs::write(job.join("frames.xyz"), three).unwrap();
    fs::write(
        job.join("job.toml"),
        "schema = 1\n\n[molecule]\nstructure = \"frames.xyz\"\ncharge = 0\nmultiplicity = 1\n\n[route]\npreset = \"custom\"\n\n[[step]]\nname = \"pre\"\nkind = \"opt\"\nprogram = \"xtb\"\nkeep = \"all\"\n\n[final]\nenergy = \"pre.E\"\n",
    )
    .unwrap();

    let ran = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        ran.contains("pre (xtb opt): 1 converged, 2 failed; kept 1"),
        "{ran}"
    );
    assert!(ran.contains("exit status 137"), "{ran}");
    assert!(
        ran.contains("xTB left a result geometry that cannot be read: xtbopt.xyz"),
        "{ran}"
    );
    let state = state(&job);
    assert!(state["steps"][0].get("running").is_none(), "{state}");
    assert_eq!(state["steps"][0]["results"]["c002"]["state"], "failed");
    assert_eq!(state["steps"][0]["results"]["c003"]["state"], "failed");

    stdout(&sayukiclus(
        &job,
        &home,
        &["retry", "--all-failed", "--prepare"],
    ));
    let state = common::job::state(&job);
    assert_eq!(
        state["steps"][0]["running"]["ids"],
        serde_json::json!(["c002", "c003"])
    );
}

// The state names directories that commands clear and copy from. A damaged or
// hand-edited state.json that names one outside its step is refused before
// anything changes, and a calculation directory that is a link is never cleared
// through (issues #8 and #11).
#[cfg(unix)]
#[test]
fn a_state_that_points_outside_its_step_is_refused() {
    let dir = temp_dir("job-state-paths");
    let home = dir.join("home");
    let xtb = dir.join("fake-xtb");
    write_program(
        &xtb,
        r#"#!/bin/sh
cp "$1" xtbopt.xyz
echo "   *** GEOMETRY OPTIMIZATION CONVERGED AFTER 12 ITERATIONS ***"
echo "          | TOTAL ENERGY              -13.100000000000 Eh   |"
echo " normal termination of xtb"
"#,
    );
    write_site(&home, &[("xtb", &xtb)]);
    let job = dir.join("frames");
    fs::create_dir_all(&job).unwrap();
    let frames = [
        xyz(&butane(), "  -13.10000000"),
        xyz(&rotate_c3_end(&butane(), -120.0), "  -13.09000000"),
    ]
    .concat();
    fs::write(job.join("frames.xyz"), frames).unwrap();
    fs::write(
        job.join("job.toml"),
        "schema = 1\n\n[molecule]\nstructure = \"frames.xyz\"\ncharge = 0\nmultiplicity = 1\n\n[route]\npreset = \"custom\"\n\n[[step]]\nname = \"pre\"\nkind = \"opt\"\nprogram = \"xtb\"\nkeep = \"all\"\npilot = 1\n\n[final]\nenergy = \"pre.E\"\n",
    )
    .unwrap();
    stdout(&sayukiclus(&job, &home, &["go"]));
    let state_path = job.join(".sayuki/state.json");
    let good = fs::read_to_string(&state_path).unwrap();
    let victim = dir.join("victim");
    fs::create_dir_all(&victim).unwrap();
    fs::write(victim.join("keep.txt"), "mine").unwrap();
    fs::write(victim.join("run.log"), "not a log of this job").unwrap();

    // A batch that names a directory above the step.
    let mut state: serde_json::Value = serde_json::from_str(&good).unwrap();
    state["steps"][0]["waiting"] = serde_json::json!(["../../../victim"]);
    fs::write(&state_path, state.to_string()).unwrap();
    let damaged = refused(&sayukiclus(&job, &home, &["go"]));
    assert!(
        damaged.contains("is damaged: \"../../../victim\" is not a structure ID"),
        "{damaged}"
    );
    assert!(victim.join("keep.txt").exists());

    // A result whose work directory lies outside the job.
    let mut state: serde_json::Value = serde_json::from_str(&good).unwrap();
    state["steps"][0]["results"]["c001"]["workdir"] = serde_json::json!("../victim");
    fs::write(&state_path, state.to_string()).unwrap();
    let damaged = refused(&sayukiclus(&job, &home, &["results"]));
    assert!(
        damaged.contains("has work directory \"../victim\", which is not one of the step's"),
        "{damaged}"
    );

    // A calculation directory replaced by a link is not cleared through.
    fs::write(&state_path, &good).unwrap();
    let workdir = job.join(".sayuki/pre/c002");
    if workdir.exists() {
        fs::remove_dir_all(&workdir).unwrap();
    }
    std::os::unix::fs::symlink(&victim, &workdir).unwrap();
    let mut state: serde_json::Value = serde_json::from_str(&good).unwrap();
    state["steps"][0]["waiting"] = serde_json::json!([]);
    state["steps"][0]["running"] = serde_json::json!({"ids": ["c002"]});
    fs::write(&state_path, state.to_string()).unwrap();
    let linked = refused(&sayukiclus(&job, &home, &["go"]));
    assert!(
        linked.contains("is a link, not a directory SayukiClus made"),
        "{linked}"
    );
    assert!(victim.join("keep.txt").exists());
}

// Calculations that fail for a reason outside the molecule: c002's ORCA cannot
// find mpirun, with the lines of a real ORCA 6.1.1 log under Slurm (paths
// replaced), and c003 is killed with SIGKILL, as a job's memory limit kills it,
// so `run.sh` ends with status 137 and the log just stops. Both are failed with
// what to change, not unconverged, so automatic advance leaves them alone.
#[cfg(unix)]
#[test]
fn environment_failures_are_failed_with_what_to_change() {
    let dir = temp_dir("job-environment-failures");
    let home = dir.join("home");
    let orca = dir.join("fake-orca");
    write_program(
        &orca,
        r#"#!/bin/sh
id=$(basename "$PWD")
case "$id" in
  c002)
    echo "Atom  23H    basis set group =>   3"
    echo "sh: 1: mpirun: not found"
    echo ""
    echo "ORCA finished by error termination in Startup"
    echo "Calling Command: mpirun -np 4  /PATH/orca_startup_mpi orca-final-sp.int.tmp orca-final-sp"
    exit 1 ;;
  c003)
    echo "               *                SCF ITERATIONS                  *"
    kill -9 $$ ;;
esac
echo "               *                SCF CONVERGED AFTER  12 CYCLES     *"
echo "FINAL SINGLE POINT ENERGY      -158.512345678"
echo "                             ****ORCA TERMINATED NORMALLY****"
"#,
    );
    write_site(&home, &[("orca", &orca)]);
    let job = dir.join("frames");
    fs::create_dir_all(&job).unwrap();
    let ensemble = crest_ensemble();
    let three = ensemble.lines().take(3 * 16).collect::<Vec<_>>().join("\n") + "\n";
    fs::write(job.join("frames.xyz"), three).unwrap();
    fs::write(
        job.join("job.toml"),
        "schema = 1\n\n[molecule]\nstructure = \"frames.xyz\"\ncharge = 0\nmultiplicity = 1\n\n[route]\npreset = \"custom\"\nadvance = \"auto\"\nmax_held = 1.0\n\n[[step]]\nname = \"sp\"\nkind = \"sp\"\nprogram = \"orca\"\nmethod = \"HF-3c\"\nkeep = \"all\"\n\n[final]\nenergy = \"sp.E\"\n",
    )
    .unwrap();

    let go = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(go.contains("sp (orca sp): 1 converged, 2 failed"), "{go}");
    assert!(
        go.contains("sp c002 failed      ORCA log: \"sh: 1: mpirun: not found\". ORCA runs in parallel through mpirun"),
        "{go}"
    );
    assert!(go.contains("[programs.orca] in site.toml"), "{go}");
    assert!(
        go.contains("sp c003 failed      the program was killed (exit status 137)"),
        "{go}"
    );
    // Automatic advance retries unconverged structures only.
    assert!(!job.join(".sayuki/sp/c002.attempt1").exists());
    assert!(!job.join(".sayuki/sp/c003.attempt1").exists());
    let state = state(&job);
    assert_eq!(state["steps"][0]["results"]["c002"]["state"], "failed");
    assert_eq!(state["steps"][0]["results"]["c003"]["state"], "failed");
}

// A fake Slurm for the scheduler tests. `sbatch` queues a script and prints its job
// ID as `--parsable` asks, `squeue` prints a queued job's state or Slurm's "Invalid
// job id" for one that has left, and `scontrol` records what it was asked.
// `FakeSlurm::run` plays the scheduler for one job, an array once per task; running
// jobs in ID order keeps every `afterany` dependency. A file `refuse-dependency` in
// the queue makes `sbatch` refuse `--dependency`, as a site without job
// dependencies would, and `kill-submitter` makes it kill the command that asked
// for a wrap-up job, as a lost login session would. `sbatch --test-only` queues nothing and answers as Slurm
// does, or, with a file `refuse-node-submit`, refuses inside a job as a site whose
// compute nodes may not submit. `scontrol show config` prints a MailProg.
//
// With `pbs` set (`fake_pbs`) the same queue answers as PBS Pro does: `qsub` prints
// `1001.pbs01`, or `1001[].pbs01` for an array, and takes `-W depend=afterany:ID`;
// `qstat ID` prints its table with the state letter Q, or says the job has
// finished; `qdel` forgets a job. `run` reads `#PBS -J` and sets PBS's variables.
#[cfg(unix)]
struct FakeSlurm {
    bin: PathBuf,
    queue: PathBuf,
    pbs: bool,
}

#[cfg(unix)]
fn fake_slurm(dir: &Path) -> FakeSlurm {
    let bin = dir.join("slurm-bin");
    let queue = dir.join("slurm-queue");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&queue).unwrap();
    let queue_text = queue.display();
    write_program(
        &bin.join("sbatch"),
        &format!(
            r#"#!/bin/sh
queue='{queue_text}'
dependency=
script=
test_only=
for arg in "$@"; do
  case "$arg" in
    --dependency=*) dependency=${{arg#--dependency=}} ;;
    --test-only) test_only=1 ;;
    -*) ;;
    *) script=$arg ;;
  esac
done
if [ -n "$test_only" ]; then
  if [ -n "$SLURM_JOB_ID" ] && [ -e "$queue/refuse-node-submit" ]; then
    echo "sbatch: error: Batch job submission failed: Access/permission denied" >&2
    exit 1
  fi
  echo "sbatch: Job 9999 to start at 2026-01-05T10:00:00 using 1 processors on nodes node01 in partition cpu" >&2
  exit 0
fi
if [ -n "$dependency" ] && [ -e "$queue/refuse-dependency" ]; then
  echo "sbatch: error: dependencies are not accepted here" >&2
  exit 1
fi
if [ -n "$dependency" ] && [ -e "$queue/kill-submitter" ]; then
  kill -9 $PPID
  exit 1
fi
id=$(( $(cat "$queue/last" 2>/dev/null || echo 1000) + 1 ))
echo "$id" > "$queue/last"
cp "$script" "$queue/$id.sh"
pwd > "$queue/$id.cwd"
echo "$dependency" > "$queue/$id.dependency"
echo PENDING > "$queue/$id.state"
echo "$id"
"#
        ),
    );
    write_program(
        &bin.join("squeue"),
        &format!(
            r#"#!/bin/sh
queue='{queue_text}'
while [ $# -gt 0 ]; do
  if [ "$1" = -j ]; then id=$2; fi
  shift
done
state=$(cat "$queue/$id.state" 2>/dev/null)
if [ -z "$state" ] || [ "$state" = DONE ]; then
  echo "slurm_load_jobs error: Invalid job id specified" >&2
  exit 1
fi
echo "$state"
"#
        ),
    );
    // scancel forgets a job at once; one already gone is an error, as in Slurm.
    write_program(
        &bin.join("scancel"),
        &format!(
            r#"#!/bin/sh
queue='{queue_text}'
for id in "$@"; do
  echo "$id" >> "$queue/scancel"
  state=$(cat "$queue/$id.state" 2>/dev/null)
  if [ -z "$state" ] || [ "$state" = DONE ]; then
    echo "scancel: error: Kill job error on job id $id: Invalid job id specified" >&2
    exit 1
  fi
  echo DONE > "$queue/$id.state"
done
"#
        ),
    );
    write_program(
        &bin.join("scontrol"),
        &format!(
            "#!/bin/sh\nif [ \"$1 $2\" = \"show config\" ]; then\n  echo 'MailProg                = /usr/sbin/sendmail'\n  exit 0\nfi\necho \"$@\" >> '{queue_text}/scontrol'\n"
        ),
    );
    FakeSlurm {
        bin,
        queue,
        pbs: false,
    }
}

#[cfg(unix)]
fn fake_pbs(dir: &Path) -> FakeSlurm {
    let bin = dir.join("pbs-bin");
    let queue = dir.join("pbs-queue");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&queue).unwrap();
    let queue_text = queue.display();
    write_program(
        &bin.join("qsub"),
        &format!(
            r#"#!/bin/sh
queue='{queue_text}'
dependency=
script=
while [ $# -gt 0 ]; do
  case "$1" in
    -W) dependency=${{2#depend=}}; shift ;;
    -*) ;;
    *) script=$1 ;;
  esac
  shift
done
if [ -n "$dependency" ] && [ -e "$queue/refuse-dependency" ]; then
  echo "qsub: Illegal attribute or resource value" >&2
  exit 1
fi
id=$(( $(cat "$queue/last" 2>/dev/null || echo 1000) + 1 ))
echo "$id" > "$queue/last"
cp "$script" "$queue/$id.sh"
pwd > "$queue/$id.cwd"
echo "$dependency" > "$queue/$id.dependency"
echo Q > "$queue/$id.state"
if grep -q '^#PBS -J' "$script"; then echo "$id[].pbs01"; else echo "$id.pbs01"; fi
"#
        ),
    );
    write_program(
        &bin.join("qstat"),
        &format!(
            r#"#!/bin/sh
queue='{queue_text}'
id=$1
n=${{id%%[.[]*}}
state=$(cat "$queue/$n.state" 2>/dev/null)
if [ -z "$state" ]; then
  echo "qstat: Unknown Job Id $id" >&2
  exit 153
fi
if [ "$state" = F ]; then
  echo "qstat: $id Job has finished, use -x or -H to obtain historical job information" >&2
  exit 35
fi
echo "Job id            Name             User              Time Use S Queue"
echo "----------------  ---------------- ----------------  -------- - -----"
printf '%-17s %-16s %-17s %8s %s %s\n' "$id" butane user 0 "$state" workq
"#
        ),
    );
    write_program(
        &bin.join("qdel"),
        &format!(
            r#"#!/bin/sh
queue='{queue_text}'
for id in "$@"; do
  echo "$id" >> "$queue/qdel"
  n=${{id%%[.[]*}}
  state=$(cat "$queue/$n.state" 2>/dev/null)
  if [ -z "$state" ] || [ "$state" = F ]; then
    echo "qdel: Unknown Job Id $id" >&2
    exit 153
  fi
  echo F > "$queue/$n.state"
done
"#
        ),
    );
    FakeSlurm {
        bin,
        queue,
        pbs: true,
    }
}

#[cfg(unix)]
impl FakeSlurm {
    fn path(&self) -> std::ffi::OsString {
        let mut path = self.bin.clone().into_os_string();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        path
    }

    fn sayukiclus(&self, dir: &Path, home: &Path, args: &[&str]) -> Output {
        Command::new(bin())
            .args(args)
            .current_dir(dir)
            .env("SAYUKICLUS_HOME", home)
            .env_remove("SAYUKICLUS_SITE")
            .env("PATH", self.path())
            .output()
            .unwrap()
    }

    fn file(&self, name: &str) -> String {
        fs::read_to_string(self.queue.join(name)).unwrap_or_default()
    }

    fn pending(&self) -> Vec<u32> {
        let mut ids = fs::read_dir(&self.queue)
            .unwrap()
            .filter_map(|entry| {
                let name = entry.unwrap().file_name().into_string().unwrap();
                let id = name.strip_suffix(".state")?.parse().ok()?;
                matches!(self.file(&name).trim(), "PENDING" | "Q").then_some(id)
            })
            .collect::<Vec<u32>>();
        ids.sort_unstable();
        ids
    }

    // Runs job `id` as Slurm would and leaves it DONE; array tasks in `skip` never
    // start, as on a node that failed. Returns what the job printed.
    fn run(&self, id: u32, home: &Path, skip: &[usize]) -> String {
        let script = self.queue.join(format!("{id}.sh"));
        let text = fs::read_to_string(&script).unwrap();
        let tasks = text
            .lines()
            .find_map(|line| {
                line.strip_prefix("#SBATCH --array=1-")
                    .or_else(|| line.strip_prefix("#PBS -J 1-"))
            })
            .map(|range| range.split('%').next().unwrap().parse::<usize>().unwrap());
        let (job_variable, task_variable) = if self.pbs {
            ("PBS_JOBID", "PBS_ARRAY_INDEX")
        } else {
            ("SLURM_JOB_ID", "SLURM_ARRAY_TASK_ID")
        };
        let mut printed = String::new();
        for task in 1..=tasks.unwrap_or(1) {
            if skip.contains(&task) {
                continue;
            }
            let mut command = Command::new("sh");
            command
                .arg(&script)
                .current_dir(self.file(&format!("{id}.cwd")).trim())
                .env("PATH", self.path())
                .env("SAYUKICLUS_HOME", home)
                .env_remove("SAYUKICLUS_SITE")
                .env(job_variable, id.to_string());
            if tasks.is_some() {
                command.env(task_variable, task.to_string());
            }
            let output = command.output().unwrap();
            printed.push_str(&String::from_utf8_lossy(&output.stdout));
            printed.push_str(&String::from_utf8_lossy(&output.stderr));
        }
        let done = if self.pbs { "F\n" } else { "DONE\n" };
        fs::write(self.queue.join(format!("{id}.state")), done).unwrap();
        printed
    }

    fn run_all(&self, home: &Path) -> String {
        let mut printed = String::new();
        while let Some(&id) = self.pending().first() {
            printed.push_str(&self.run(id, home, &[]));
        }
        printed
    }
}

// A standard-route butane job on a site with the fake Slurm.
#[cfg(unix)]
fn slurm_job(
    name: &str,
    scheduler: &str,
    edit: impl FnOnce(String) -> String,
) -> (FakeSlurm, PathBuf, PathBuf) {
    let (home, job) = standard_job(name, edit);
    let site = home.join("site.toml");
    let text = fs::read_to_string(&site).unwrap();
    fs::write(&site, format!("{text}\n[scheduler]\n{scheduler}")).unwrap();
    let slurm = fake_slurm(job.parent().unwrap());
    (slurm, home, job)
}

// Each step goes to Slurm as an array and a wrap-up job that waits for it. The
// wrap-up decides the states, stops for review, and names itself with a summary
// for the end-of-job mail. A calculation whose array task never ran is failed.
#[cfg(unix)]
#[test]
fn slurm_runs_each_step_as_an_array_and_a_wrap_up_job() {
    let (slurm, home, job) = slurm_job(
        "job-slurm",
        "kind = \"slurm\"\nnotify = \"mail\"\nmax_queued_jobs = 2\n",
        |toml| toml,
    );
    let check = stdout(&slurm.sayukiclus(&job, &home, &["check"]));
    assert!(
        check.contains("ok    scheduler: Slurm, sbatch found"),
        "{check}"
    );

    let submitted = stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    assert!(
        submitted.contains("Submitted step sample: 1 calculation as Slurm job 1001, and wrap-up job 1002 after it."),
        "{submitted}"
    );
    assert_eq!(slurm.file("1002.dependency"), "afterany:1001\n");
    let wrapup = slurm.file("1002.sh");
    assert!(
        wrapup.contains("#SBATCH --mail-type=END,FAIL\n"),
        "{wrapup}"
    );
    assert!(
        wrapup.contains(" dev wrapup '") && wrapup.ends_with(" --batch '1001'\n"),
        "{wrapup}"
    );
    assert!(!slurm.file("1001.sh").contains("--array"));

    let status = stdout(&slurm.sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains(
            "running  sample (crest sample): Slurm job 1001 PENDING, 0 of 1 calculations finished"
        ),
        "{status}"
    );
    assert!(
        status.contains(
            "Wait: step sample is running as Slurm job 1001; wrap-up job 1002 runs after it."
        ),
        "{status}"
    );
    let early = stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    assert!(
        early.contains("Step sample is still running: Slurm job 1001 is PENDING; 0 of 1 calculations finished."),
        "{early}"
    );

    slurm.run(1001, &home, &[]);
    let wrapped = slurm.run(1002, &home, &[]);
    assert!(
        wrapped.contains("sample (crest sample): 5 conformers: 4 converged, 1 suspicious; kept 4"),
        "{wrapped}"
    );
    assert!(wrapped.contains("for step dft (4 structures)"), "{wrapped}");
    assert!(
        slurm.file("scontrol").contains(
            "update JobId=1002 JobName=butane sample: 4 converged, 1 suspicious, kept 4; review"
        ),
        "{}",
        slurm.file("scontrol")
    );

    let dft = stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    assert!(
        dft.contains(
            "Submitted step dft: 4 calculations as Slurm job 1003, and wrap-up job 1004 after it."
        ),
        "{dft}"
    );
    let array = slurm.file("1003.sh");
    assert!(
        array.contains("#SBATCH --array=1-4%2\n") && array.contains("#SBATCH --mem=4G\n"),
        "{array}"
    );
    slurm.run(1003, &home, &[4]);
    let wrapped = slurm.run(1004, &home, &[]);
    assert!(
        wrapped.contains("1 converged, 1 unconverged, 1 suspicious, 1 failed; kept 1"),
        "{wrapped}"
    );
    assert!(
        wrapped.contains("dft c004 failed      the calculation never ran or left no log"),
        "{wrapped}"
    );

    // A prepared retry writes its inputs and submits nothing; the next go does.
    let prepared = stdout(&slurm.sayukiclus(
        &job,
        &home,
        &["retry", "--all-unconverged", "--all-failed", "--prepare"],
    ));
    assert!(
        prepared.contains("A retry of c003, c004 in step dft from the last geometry.\nPrepared without running: .sayuki/dft/c003, .sayuki/dft/c004."),
        "{prepared}"
    );
    assert!(job.join(".sayuki/dft/c003/input.gjf").exists());
    assert!(job.join(".sayuki/dft/c003.attempt1/run.log").exists());
    assert_eq!(slurm.file("last").trim(), "1004");
    let ready = stdout(&slurm.sayukiclus(&job, &home, &["status"]));
    assert!(
        ready.contains("prepared, not started")
            && ready.contains("Next: run `sayukiclus go` to submit step dft."),
        "{ready}"
    );
    let resubmitted = stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    assert!(
        resubmitted.contains(
            "Submitted step dft: 2 calculations as Slurm job 1005, and wrap-up job 1006 after it."
        ),
        "{resubmitted}"
    );
}

// Where Slurm takes no job with a dependency, the array still runs and `status`
// wraps the step up once it has ended.
#[cfg(unix)]
#[test]
fn without_job_dependencies_status_wraps_the_step_up() {
    let (slurm, home, job) = slurm_job("job-nodeps", "kind = \"slurm\"\n", |toml| toml);
    fs::write(slurm.queue.join("refuse-dependency"), "").unwrap();
    let submitted = stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    assert!(
        submitted.contains("The scheduler took no wrap-up job that waits for it (sbatch said: sbatch: error: dependencies are not accepted here), so `sayukiclus status` or `go` wraps the step up once the calculations end."),
        "{submitted}"
    );
    let waiting = stdout(&slurm.sayukiclus(&job, &home, &["status"]));
    assert!(
        waiting.contains("Wait: step sample is running as Slurm job 1001; `sayukiclus status` wraps it up once it ends."),
        "{waiting}"
    );

    slurm.run(1001, &home, &[]);
    let status = stdout(&slurm.sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains(
            "Wrapped up step sample here, because the scheduler took no wrap-up job for it."
        ),
        "{status}"
    );
    assert!(
        status.contains(
            "done     sample (crest sample): 5 conformers: 4 converged, 1 suspicious; kept 4"
        ),
        "{status}"
    );
    assert!(status.contains("for step dft (4 structures)"), "{status}");
}

// A `go` that dies after the scheduler took the array, before the wrap-up job,
// has already recorded the array: the next `go` waits for it instead of clearing
// its directories and submitting it again, and `status` wraps it up (issue #15).
#[cfg(unix)]
#[test]
fn an_array_in_the_queue_is_recorded_before_its_wrap_up_job() {
    let (slurm, home, job) = slurm_job("job-slurm-killed", "kind = \"slurm\"\n", |toml| toml);
    fs::write(slurm.queue.join("kill-submitter"), "").unwrap();
    let killed = slurm.sayukiclus(&job, &home, &["go"]);
    assert!(!killed.status.success());
    let recorded = state(&job);
    assert_eq!(
        recorded["steps"][0]["running"]["submitted"]["array_job"],
        "1001"
    );
    assert!(recorded["steps"][0]["running"]["submitted"]
        .get("wrapup_job")
        .is_none());
    fs::remove_file(slurm.queue.join("kill-submitter")).unwrap();

    let again = stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    assert!(again.contains("1001"), "{again}");
    assert_eq!(slurm.file("last").trim(), "1001");
    slurm.run(1001, &home, &[]);
    let status = stdout(&slurm.sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains(
            "Wrapped up step sample here, because the scheduler took no wrap-up job for it."
        ),
        "{status}"
    );
    assert_eq!(slurm.file("last").trim(), "1001");
}

// What an array task reads and runs is the submitting user's and writable by no
// one else: `go` takes group and other write permission from its own files when it
// submits, and a task finds a `run.sh` someone could change afterwards and runs
// nothing; the wrap-up then fails that calculation (issue #10).
#[cfg(unix)]
#[test]
fn an_array_task_runs_nothing_others_may_change() {
    use std::os::unix::fs::PermissionsExt;
    let (slurm, home, job) = slurm_job("job-slurm-modes", "kind = \"slurm\"\n", |toml| toml);
    fs::create_dir_all(job.join(".sayuki")).unwrap();
    fs::set_permissions(job.join(".sayuki"), fs::Permissions::from_mode(0o777)).unwrap();
    stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    for path in [
        ".sayuki",
        ".sayuki/jobs/sample-1",
        ".sayuki/jobs/sample-1/ids",
        ".sayuki/jobs/sample-1/array.sh",
        ".sayuki/jobs/sample-1/wrapup.sh",
        ".sayuki/sample",
        ".sayuki/sample/input",
        ".sayuki/sample/input/run.sh",
    ] {
        let mode = fs::metadata(job.join(path)).unwrap().permissions().mode();
        assert_eq!(mode & 0o022, 0, "{path} {mode:o}");
    }

    let script = job.join(".sayuki/sample/input/run.sh");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o666)).unwrap();
    let printed = slurm.run(1001, &home, &[]);
    assert!(
        printed.contains("run.sh: it is not yours, or other users may change it"),
        "{printed}"
    );
    assert!(!job.join(".sayuki/sample/input/started").exists());
    slurm.run(1002, &home, &[]);
    let wrapped = state(&job);
    assert_eq!(wrapped["steps"][0]["units"]["input"]["state"], "failed");
}

// In auto mode each wrap-up job submits what comes next: the dft step, a retry of
// its unconverged structure, then the sp step, until the route is finished.
#[cfg(unix)]
#[test]
fn automatic_advance_under_slurm_submits_from_the_wrap_up_job() {
    let (slurm, home, job) = slurm_job("job-slurm-auto", "kind = \"slurm\"\n", |toml| {
        toml.replacen(
            "advance = \"review\"",
            "advance = \"auto\"\nmax_held = 0.3",
            1,
        )
    });
    stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    let printed = slurm.run_all(&home);
    assert!(
        printed.contains("Advancing automatically to step dft (4 structures).\nSubmitted step dft: 4 calculations as Slurm job 1003, and wrap-up job 1004 after it."),
        "{printed}"
    );
    assert!(
        printed.contains("Retrying 1 unconverged structure once from its last geometry: c003\nSubmitted step dft: 1 calculation as Slurm job 1005"),
        "{printed}"
    );
    assert!(
        printed.contains("the final ensemble is results/ensemble.xyz, ranked in results/summary.csv. The route is finished."),
        "{printed}"
    );
    let status = stdout(&slurm.sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains("Final (G = sp.E + dft.Gcorr, 298.15 K): 3 structures"),
        "{status}"
    );
    assert_eq!(state(&job)["steps"][1]["units"]["c003"]["attempts"], 2);
    assert_eq!(slurm.file("last").trim(), "1008");
}

// A calculation Slurm stops partway, by a time limit, `scancel`, or a failed node,
// leaves a log but no `exit_code`. The wrap-up calls it failed, whatever the
// partial log shows, and automatic advance retries only the unconverged c003:
// rerunning a stopped calculation is a person's decision. c001 is stopped during
// its frequencies, after an optimization that converged.
#[cfg(unix)]
#[test]
fn a_calculation_the_scheduler_stopped_is_failed_and_not_retried_by_itself() {
    let (slurm, home, job) = slurm_job("job-slurm-stopped", "kind = \"slurm\"\n", |toml| {
        toml.replacen(
            "advance = \"review\"",
            "advance = \"auto\"\nmax_held = 0.5",
            1,
        )
    });
    stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    slurm.run(1001, &home, &[]);
    let sampled = slurm.run(1002, &home, &[]);
    assert!(
        sampled.contains("Submitted step dft: 4 calculations as Slurm job 1003"),
        "{sampled}"
    );
    slurm.run(1003, &home, &[]);
    let unit = job.join(".sayuki/dft/c001");
    let log = fs::read_to_string(unit.join("run.log")).unwrap();
    let cut = log.find(" Harmonic frequencies").unwrap();
    fs::write(unit.join("run.log"), &log[..cut]).unwrap();
    fs::remove_file(unit.join("exit_code")).unwrap();

    let wrapped = slurm.run(1004, &home, &[]);
    assert!(
        wrapped.contains("dft c001 failed      the calculation was stopped before it ended (time limit, cancel, or node failure); retry or drop it"),
        "{wrapped}"
    );
    assert!(
        wrapped.contains("Retrying 1 unconverged structure once from its last geometry: c003\n"),
        "{wrapped}"
    );
    let dft = &state(&job)["steps"][1]["units"];
    assert_eq!(dft["c001"]["state"], "failed");
    assert_eq!(dft["c001"]["attempts"], 1);
}

// `stop` cancels the wrap-up job before the array, so nothing advances behind the
// person's back; `status` then wraps the step up, and the calculations that never
// ran are failed, for a person to retry or drop.
#[cfg(unix)]
#[test]
fn stop_cancels_a_running_step_and_status_wraps_it_up() {
    let (slurm, home, job) = slurm_job("job-stop", "kind = \"slurm\"\n", |toml| toml);
    stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    slurm.run(1001, &home, &[]);
    slurm.run(1002, &home, &[]);
    let submitted = stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    assert!(
        submitted.contains("Slurm job 1003, and wrap-up job 1004"),
        "{submitted}"
    );

    let stopped = stdout(&slurm.sayukiclus(&job, &home, &["stop"]));
    assert!(
        stopped.contains("Asked Slurm to cancel jobs 1004 and 1003 of step dft."),
        "{stopped}"
    );
    assert_eq!(slurm.file("scancel"), "1004\n1003\n");

    let status = stdout(&slurm.sayukiclus(&job, &home, &["status"]));
    assert!(status.contains("Wrapped up step dft here"), "{status}");
    assert!(
        status.contains("dft c001 failed      the calculation never ran or left no log"),
        "{status}"
    );
    let again = stdout(&slurm.sayukiclus(&job, &home, &["stop"]));
    assert!(again.contains("Nothing is running in butane."), "{again}");
}

// The same route under PBS: `qsub` IDs carry the server name, an array's also
// `[]`, the wrap-up waits with `-W depend=afterany:`, the array script reads
// PBS_ARRAY_INDEX, and `stop` cancels with `qdel`. PBS itself has not run this; the
// fake answers as PBS Pro's documentation and messages say.
#[cfg(unix)]
#[test]
fn pbs_runs_each_step_as_an_array_and_a_wrap_up_job() {
    let (home, job) = standard_job("job-pbs", |toml| toml);
    let site = home.join("site.toml");
    let text = fs::read_to_string(&site).unwrap();
    fs::write(
        &site,
        format!("{text}\n[scheduler]\nkind = \"pbs\"\nqueue = \"workq\"\n"),
    )
    .unwrap();
    let pbs = fake_pbs(job.parent().unwrap());

    let check = stdout(&pbs.sayukiclus(&job, &home, &["check"]));
    assert!(
        check.contains("ok    scheduler: PBS, qsub found; PBS is experimental in 1.0"),
        "{check}"
    );

    let submitted = stdout(&pbs.sayukiclus(&job, &home, &["go"]));
    assert!(
        submitted.contains("Submitted step sample: 1 calculation as PBS job 1001.pbs01, and wrap-up job 1002.pbs01 after it."),
        "{submitted}"
    );
    assert_eq!(pbs.file("1002.dependency"), "afterany:1001.pbs01\n");
    let status = stdout(&pbs.sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains("PBS job 1001.pbs01 queued, 0 of 1 calculations finished"),
        "{status}"
    );

    pbs.run(1001, &home, &[]);
    let wrapped = pbs.run(1002, &home, &[]);
    assert!(
        wrapped.contains("sample (crest sample): 5 conformers: 4 converged, 1 suspicious; kept 4"),
        "{wrapped}"
    );

    let dft = stdout(&pbs.sayukiclus(&job, &home, &["go"]));
    assert!(
        dft.contains("Submitted step dft: 4 calculations as PBS job 1003[].pbs01, and wrap-up job 1004.pbs01 after it."),
        "{dft}"
    );
    let array = pbs.file("1003.sh");
    assert!(
        array.contains("#PBS -J 1-4\n") && array.contains("#PBS -q workq\n"),
        "{array}"
    );
    assert_eq!(pbs.file("1004.dependency"), "afterany:1003[].pbs01\n");
    let running = stdout(&pbs.sayukiclus(&job, &home, &["status"]));
    assert!(running.contains("PBS job 1003[].pbs01 queued"), "{running}");

    pbs.run(1003, &home, &[4]);
    let wrapped = pbs.run(1004, &home, &[]);
    assert!(
        wrapped.contains("1 converged, 1 unconverged, 1 suspicious, 1 failed; kept 1"),
        "{wrapped}"
    );

    // A retry runs as a new batch, and `stop` cancels it, wrap-up first.
    stdout(&pbs.sayukiclus(&job, &home, &["retry", "c003"]));
    let resubmitted = stdout(&pbs.sayukiclus(&job, &home, &["go"]));
    assert!(resubmitted.contains("PBS job 1005"), "{resubmitted}");
    let stopped = stdout(&pbs.sayukiclus(&job, &home, &["stop"]));
    assert!(
        stopped.contains("Asked PBS to cancel jobs 1006.pbs01 and 1005"),
        "{stopped}"
    );
    let status = stdout(&pbs.sayukiclus(&job, &home, &["status"]));
    assert!(status.contains("Wrapped up step dft here"), "{status}");
}

// A wrap-up job submitted before an upgrade runs `sayukiclus job wrapup`, which
// still works.
#[cfg(unix)]
#[test]
fn a_wrap_up_job_from_before_the_upgrade_still_runs() {
    let (slurm, home, job) = slurm_job("job-old-wrapup", "kind = \"slurm\"\n", |toml| toml);
    stdout(&slurm.sayukiclus(&job, &home, &["go"]));
    let script = slurm.queue.join("1002.sh");
    let text = fs::read_to_string(&script).unwrap();
    assert!(text.contains(" dev wrapup "), "{text}");
    fs::write(&script, text.replace(" dev wrapup ", " job wrapup ")).unwrap();
    slurm.run(1001, &home, &[]);
    let wrapped = slurm.run(1002, &home, &[]);
    assert!(
        wrapped.contains("sample (crest sample): 5 conformers"),
        "{wrapped}"
    );
}

// `new` makes one job per file, and `go` and `status` in the folder above run
// and show every job, each under its directory.
#[cfg(unix)]
#[test]
fn new_makes_a_job_per_file_and_go_runs_them_from_the_folder_above() {
    let dir = temp_dir("job-many");
    let home = dir.join("home");
    let crest = fake_crest(&dir);
    write_site(&home, &[("crest", &crest)]);
    let empty = refused(&sayukiclus(&dir, &home, &["status"]));
    assert!(
        empty.contains("this directory has no job.toml")
            && empty.contains("`sayukiclus new <structure>`"),
        "{empty}"
    );
    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();
    fs::write(dir.join("other.xyz"), xyz(&butane(), "other")).unwrap();
    let listed = stdout(&sayukiclus(&dir, &home, &["new"]));
    assert!(listed.contains("butane.xyz  14 atoms"), "{listed}");

    let made = stdout(&sayukiclus(
        &dir,
        &home,
        &["new", "butane.xyz", "other.xyz", "--quick"],
    ));
    assert!(made.contains("Created butane/job.toml"), "{made}");
    assert!(made.contains("Created other/job.toml"), "{made}");
    assert!(
        made.contains("Next: `sayukiclus go` here runs the first step of each job"),
        "{made}"
    );
    let table = stdout(&sayukiclus(&dir, &home, &["status"]));
    assert!(
        table.starts_with("JOB     STEP             RESULT  NEXT\nbutane  0/1 sample next  -       you: sayukiclus go butane\nother "),
        "{table}"
    );
    let ran = stdout(&sayukiclus(&dir, &home, &["go"]));
    assert!(
        ran.starts_with("== butane\n") && ran.contains("\n== other\n"),
        "{ran}"
    );
    assert_eq!(ran.matches("The route is finished.").count(), 2, "{ran}");
    let table = stdout(&sayukiclus(&dir, &home, &["status"]));
    assert!(table.contains("\nother   1/1 sample done  "), "{table}");
    assert!(table.contains("finished: other/results/\n"), "{table}");
    let status = stdout(&sayukiclus(&dir, &home, &["status", "other"]));
    assert!(
        status.contains("done     sample (crest sample)"),
        "{status}"
    );

    // A 0.4 project is named as one, not as a directory without a job.
    let project = dir.join("old-project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("sayuki.project.toml"), "[project]\n").unwrap();
    let old = refused(&sayukiclus(&project, &home, &["go"]));
    assert!(
        old.contains("this directory is a SayukiClus 0.4 project, not a job"),
        "{old}"
    );
}

// Ubuntu desktops put the GNOME screen reader at /usr/bin/orca. The stub carries the
// start of that real file, so this breaks if the signature stops matching it.
const GNOME_ORCA_HEAD: &str = "#! /usr/bin/python3\n#\n# Orca\n#\n# Copyright 2010-2012 The Orca Team\n# Copyright 2012 Igalia, S.L.\n#\n";

// `check` reads the file the site's orca command names and refuses the screen
// reader without running it.
#[cfg(unix)]
#[test]
fn check_refuses_the_gnome_screen_reader_as_orca() {
    let (home, job) = standard_job("job-gnome-orca", |toml| toml);
    let reader = job.parent().unwrap().join("orca");
    write_program(&reader, &format!("{GNOME_ORCA_HEAD}raise SystemExit(1)\n"));
    let site = home.join("site.toml");
    let text = fs::read_to_string(&site).unwrap();
    let orca = text
        .lines()
        .skip_while(|line| *line != "[programs.orca]")
        .nth(1)
        .unwrap()
        .to_string();
    fs::write(
        &site,
        text.replace(&orca, &format!("command = '{}'", reader.display())),
    )
    .unwrap();
    let output = sayukiclus(&job, &home, &["check"]);
    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(!output.status.success(), "{printed}");
    assert!(printed.contains("is the GNOME screen reader"), "{printed}");
}

// A template that sets its own solvent is warned when [molecule] says another, or
// none: CREST and ORCA follow [molecule], so the Gaussian step alone would run in
// water. The warning does not stop `go`.
#[test]
fn check_warns_when_a_template_solvent_differs_from_the_job() {
    let (home, job) = standard_job("job-template-solvent", |toml| {
        toml + "\n[[step]]\nname = \"dft\"\nmethod = \"dft.gjf\"\n"
    });
    fs::write(
        job.join("dft.gjf"),
        "%NProcShared={nproc}\n%Mem={mem}\n#P B3LYP/6-31G(d) Opt Freq SCRF=(SMD,Solvent=Water)\n\n{title}\n\n{charge} {multiplicity}\n{coordinates}\n\n",
    )
    .unwrap();
    let check = stdout(&sayukiclus(&job, &home, &["check"]));
    assert!(
        check.contains("warn  step dft: method dft.gjf: the template sets a solvent, but [molecule] solvent is not set"),
        "{check}"
    );
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        toml.replace("[route]", "solvent = \"water\"\n\n[route]"),
    )
    .unwrap();
    let check = stdout(&sayukiclus(&job, &home, &["check"]));
    assert!(!check.contains("solvent is"), "{check}");
    assert!(!check.contains("sets a solvent"), "{check}");
}

// ORCA 7's MOIST solvation counts as a template's own solvent. MOIST beside SMD,
// DRACO, or a %cpcm block fails, because ORCA 7 stops on it, and that includes a
// keyword method in a solvent, which SayukiClus writes as SMD in a %cpcm block.
// `{solvent}` beside a MOIST model is warned: MOIST would add both models.
#[test]
fn check_reads_orca_7_moist_solvation() {
    let (home, job) = standard_job("job-moist", |toml| {
        toml + "\n[[step]]\nname = \"sp\"\nmethod = \"sp.inp\"\n"
    });
    let template = |keywords: &str| {
        format!("! r2SCAN-3c {keywords}\n* xyz {{charge}} {{multiplicity}}\n{{coordinates}}\n*\n")
    };
    fs::write(job.join("sp.inp"), template("IEFPCM(water)")).unwrap();
    let check = stdout(&sayukiclus(&job, &home, &["check"]));
    assert!(
        check.contains("warn  step sp: method sp.inp: the template sets a solvent, but [molecule] solvent is not set"),
        "{check}"
    );

    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        toml.replace("[route]", "solvent = \"water\"\n\n[route]"),
    )
    .unwrap();
    let check = stdout(&sayukiclus(&job, &home, &["check"]));
    assert!(!check.contains("step sp: method sp.inp:"), "{check}");

    fs::write(job.join("sp.inp"), template("{solvent} IEFPCM(water)")).unwrap();
    let check = stdout(&sayukiclus(&job, &home, &["check"]));
    assert!(
        check.contains("warn  step sp: method sp.inp: the template's {solvent} adds CPCM(water) beside its MOIST solvation (IEFPCM(water))"),
        "{check}"
    );
    // The manual's first MOIST example: CPCM on a MOIST cavity.
    fs::write(job.join("sp.inp"), template("{solvent} SVDW-DROP")).unwrap();
    let check = stdout(&sayukiclus(&job, &home, &["check"]));
    assert!(!check.contains("step sp: method sp.inp:"), "{check}");

    fs::write(job.join("sp.inp"), template("ISODENSITY SMD(water)")).unwrap();
    let refused = sayukiclus(&job, &home, &["check"]);
    assert!(!refused.status.success());
    let printed = String::from_utf8_lossy(&refused.stdout);
    assert!(
        printed.contains("FAIL  step sp: method sp.inp combines ORCA 7's MOIST solvation (ISODENSITY) with SMD(water), which ORCA 7 stops on."),
        "{printed}"
    );

    let toml = fs::read_to_string(job.join("job.toml")).unwrap().replace(
        "method = \"sp.inp\"",
        "method = \"r2SCAN-3c IEFPCM(water)\"",
    );
    fs::write(job.join("job.toml"), toml).unwrap();
    let refused = sayukiclus(&job, &home, &["check"]);
    assert!(!refused.status.success());
    let printed = String::from_utf8_lossy(&refused.stdout);
    assert!(
        printed.contains("FAIL  step sp: method r2SCAN-3c IEFPCM(water) combines ORCA 7's MOIST solvation (IEFPCM(water)) with a %cpcm block, which ORCA 7 stops on. A method given as keywords gets [molecule] solvent as SMD in a %cpcm block"),
        "{printed}"
    );
}

// ORCA 7.0.0's manual says range-separated hybrids give wrong energies on the
// GPU, and such a run would end normally, so `check` refuses one with UseGPU. Any
// other UseGPU is warned with what the GPU needs, which SayukiClus does not ask
// the scheduler for.
#[test]
fn check_refuses_a_range_separated_hybrid_on_the_gpu() {
    let (home, job) = standard_job("job-orca-gpu", |toml| {
        toml + "\n[[step]]\nname = \"sp\"\nmethod = \"sp.inp\"\n"
    });
    let template = |keywords: &str| {
        format!("! {keywords} def2-SVP RIJK\n%method\n  UseGPU true\nend\n* xyz {{charge}} {{multiplicity}}\n{{coordinates}}\n*\n")
    };
    fs::write(job.join("sp.inp"), template("wB97M-V")).unwrap();
    let refused = sayukiclus(&job, &home, &["check"]);
    assert!(!refused.status.success());
    let printed = String::from_utf8_lossy(&refused.stdout);
    assert!(
        printed.contains("FAIL  step sp: method sp.inp runs wB97M-V, a range-separated hybrid, with UseGPU true; ORCA 7.0.0's manual says such energies are not correct on the GPU"),
        "{printed}"
    );

    fs::write(job.join("sp.inp"), template("PBE0")).unwrap();
    let check = stdout(&sayukiclus(&job, &home, &["check"]));
    assert!(
        check.contains("warn  step sp: method sp.inp: sets UseGPU true: it needs ORCA's CUDA build, and SayukiClus asks the scheduler for no GPU"),
        "{check}"
    );
}

#[test]
fn gpu_preflight_reads_active_method_assignments() {
    let (home, job) = standard_job("orca-gpu-assignments", |toml| {
        toml + "\n[[step]]\nname = \"sp\"\nmethod = \"sp.inp\"\n"
    });
    let cases = [
        ("CAM-B3LYP", "%method UseGPU = true; end", false),
        ("CAM-B3LYP", "# UseGPU true", true),
        (
            "CAM-B3LYP",
            "%method # UseGPU false # UseGPU=true; end",
            false,
        ),
        ("CAM-B3LYP", "%method UseGPU=true; UseGPU=false; end", true),
        (
            "RIJK",
            "%method\n Method DFT\n Functional = hyb_gga_xc_cam_b3lyp;\n UseGPU true\nend",
            false,
        ),
        (
            "RIJK",
            "%method Functional hyb_gga_xc_b3lyp; UseGPU true end",
            true,
        ),
    ];
    for (keywords, block, allowed) in cases {
        let template = format!("! {keywords} def2-SVP\n{block}\n* xyz {{charge}} {{multiplicity}}\n{{coordinates}}\n*\n");
        fs::write(job.join("sp.inp"), template).unwrap();
        let output = sayukiclus(&job, &home, &["check"]);
        let printed = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.success(), allowed, "{block}: {printed}");
        assert_eq!(
            printed.contains("not correct on the GPU"),
            !allowed,
            "{printed}"
        );
    }
}

// ORCA 7.0.0 with a regular xtb as otool_xtb runs GFN2-xTB for `! g-xTB` and
// ends normally (tests/fixtures/orca7/gxtb.out), so `check` warns until the site's
// ORCA load lines name the g-xTB binary through XTBEXE.
#[test]
fn check_warns_on_g_xtb_without_its_binary() {
    let (home, job) = standard_job("job-orca-gxtb", |toml| {
        toml + "\n[[step]]\nname = \"sp\"\nmethod = \"sp.inp\"\n"
    });
    fs::write(
        job.join("sp.inp"),
        "! g-xTB\n* xyz {charge} {multiplicity}\n{coordinates}\n*\n",
    )
    .unwrap();
    let check = stdout(&sayukiclus(&job, &home, &["check"]));
    assert!(
        check.contains("warn  step sp: method sp.inp: asks for g-xTB: ORCA 7 runs it only through the g-xTB binary from the Grimme group"),
        "{check}"
    );
}

// A CREST that prints only a version line, which is all the probe asks of it.
#[cfg(unix)]
fn fake_crest_version(dir: &Path) -> PathBuf {
    let path = dir.join("fake-crest-version");
    write_program(
        &path,
        "#!/bin/sh\necho ' Version 3.0.2, Mon Jan  5 10:00:00 2026'\n",
    );
    path
}

#[cfg(unix)]
fn is_root() -> bool {
    Command::new("id")
        .arg("-u")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim() == "0")
        .unwrap_or(false)
}

// `site init --from` writes the settings a job script holds, then updates them key
// by key: what a person added stays. Without a scheduler the probe runs here at
// once: Gaussian and ORCA each run one single point with the site's cores and
// memory, CREST prints its version, and a program behind a missing or closed
// directory is named with the directory and its fix.
#[cfg(unix)]
#[test]
fn site_init_reads_a_job_script_and_probes_the_programs() {
    let dir = temp_dir("site-init");
    let home = dir.join("home");
    fs::write(
        dir.join("g16.sh"),
        "#!/bin/bash\n#SBATCH -p cpu\n#SBATCH -A chem\n#SBATCH --ntasks-per-node=32\n#SBATCH --mem=128G\n#SBATCH --mail-user=someone@example.org\nmodule load gaussian/16\nmodule load crest xtb\ng16 < mol.gjf > mol.log\n",
    )
    .unwrap();
    let init = ["site", "init", "--from", "g16.sh", "--no-probe"];
    let wrote = stdout(&sayukiclus(&dir, &home, &init));
    assert!(
        wrote.contains("Read g16.sh: Slurm, queue cpu, account chem, 32 cores, 128 GB, mail to someone@example.org; load lines for Gaussian, xTB, CREST. Not in it: time limit (set under [scheduler] in site.toml); load lines for ORCA (set under [programs] where one is not on PATH)."),
        "{wrote}"
    );
    let site = fs::read_to_string(home.join("site.toml")).unwrap();
    assert!(
        site.contains("kind = \"slurm\"\nqueue = \"cpu\"\naccount = \"chem\"\ncores = 32\nmemory_gb = 128\nnotify = \"someone@example.org\""),
        "{site}"
    );
    assert!(
        site.contains("[programs.xtb]\nload = \"module load crest xtb\""),
        "{site}"
    );
    let again = refused(&sayukiclus(&dir, &home, &init));
    assert!(
        again.contains("already exists; pass --force to update it"),
        "{again}"
    );
    fs::write(
        home.join("site.toml"),
        format!("{site}\n# Our group's method.\n[methods]\nPBE0 = {{ program = \"gaussian\", keywords = \"PBE1PBE/6-31G(d)\" }}\n")
            .replace("queue = \"cpu\"", "queue = \"old\""),
    )
    .unwrap();
    let updated = stdout(&sayukiclus(
        &dir,
        &home,
        &["site", "init", "--from", "g16.sh", "--no-probe", "--force"],
    ));
    assert!(
        updated.contains("the old file is kept as site.toml.bak"),
        "{updated}"
    );
    let site = fs::read_to_string(home.join("site.toml")).unwrap();
    assert!(site.contains("queue = \"cpu\""), "{site}");
    assert!(site.contains("# Our group's method."), "{site}");
    assert!(site.contains("PBE1PBE/6-31G(d)"), "{site}");
    assert!(fs::read_to_string(home.join("site.toml.bak"))
        .unwrap()
        .contains("queue = \"old\""));

    let probe_home = dir.join("probe-home");
    let gaussian = fake_gaussian_optfreq(&dir);
    let orca = fake_orca(&dir);
    let crest = fake_crest_version(&dir);
    let closed = dir.join("closed");
    fs::create_dir_all(&closed).unwrap();
    write_site(
        &probe_home,
        &[("gaussian", &gaussian), ("orca", &orca), ("crest", &crest)],
    );
    let site = probe_home.join("site.toml");
    let text = fs::read_to_string(&site).unwrap();
    fs::write(
        &site,
        format!(
            "{text}\n[programs.xtb]\nload = \"export PATH='{}/bin':$PATH\"\n\n[scheduler]\ncores = 2\n",
            closed.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let probed = sayukiclus(&dir, &probe_home, &["site", "init"]);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    let probed = stdout(&probed);
    assert!(
        probed.contains("Probing on this machine; each program runs one short calculation.\nProbe 1 (this machine, "),
        "{probed}"
    );
    assert!(
        probed.contains("): 2 cores, 4 GB, dopamine (22 atoms)."),
        "{probed}"
    );
    assert!(
        probed.contains(&format!(
            "ok    Gaussian: {} ran HF/3-21G on dopamine (22 atoms) with 2 cores in ",
            gaussian.display()
        )),
        "{probed}"
    );
    assert!(
        probed.contains(&format!(
            "ok    ORCA: {} ran HF-3c on dopamine",
            orca.display()
        )),
        "{probed}"
    );
    assert!(
        probed.contains(&format!(
            "FAIL  xTB: not found here; its load lines put {}/bin on PATH, but ",
            closed.display()
        )),
        "{probed}"
    );
    // Root enters every directory, so for root the closed one only lacks bin/.
    if is_root() {
        assert!(
            probed.contains("on PATH, but that directory does not exist here"),
            "{probed}"
        );
    } else {
        assert!(
            probed.contains(&format!(
                "{} is closed to you (d---------",
                closed.display()
            )),
            "{probed}"
        );
        assert!(
            probed.contains(&format!("`chmod u+x {}`", closed.display())),
            "{probed}"
        );
    }
    assert!(
        probed.contains(&format!(
            "ok    CREST: {} runs (Version 3.0.2",
            crest.display()
        )),
        "{probed}"
    );
    assert!(
        probed.contains("ok    scheduler: none; steps run on this machine"),
        "{probed}"
    );
    assert!(probed.contains("1 problem to fix in site.toml"), "{probed}");
    let probe_dir = probe_home.join("probe/1");
    let gjf = fs::read_to_string(probe_dir.join("gaussian/input.gjf")).unwrap();
    assert!(
        gjf.starts_with("%NProcShared=2\n%Mem=3072MB\n#P HF/3-21G\n"),
        "{gjf}"
    );
    let inp = fs::read_to_string(probe_dir.join("orca/input.inp")).unwrap();
    assert!(
        inp.starts_with("! HF-3c\n%pal nprocs 2 end\n%maxcore 1536\n"),
        "{inp}"
    );
    let shown = stdout(&sayukiclus(&dir, &probe_home, &["site", "probe"]));
    assert!(probed.ends_with(&shown), "{shown}");
}

// Under Slurm the probe is a job, and a second job shaped like a wrap-up waits for
// it. The report reads what the probe left: sayukiclus and each program on the
// node, whether the dependency held, the mail Slurm was asked for, and whether the
// node could submit, which a job with automatic advance is then warned about.
#[cfg(unix)]
#[test]
fn site_probe_under_slurm_checks_dependencies_mail_and_submission() {
    let dir = temp_dir("site-probe-slurm");
    let home = dir.join("home");
    let crest = fake_crest(&dir);
    let gaussian = fake_gaussian_optfreq(&dir);
    let broken_orca = dir.join("broken-orca");
    write_program(
        &broken_orca,
        "#!/bin/sh\necho '               *                SCF CONVERGED AFTER  12 CYCLES     *'\necho 'ORCA finished by error termination in MPI'\nexit 1\n",
    );
    write_site(
        &home,
        &[
            ("crest", &crest),
            ("gaussian", &gaussian),
            ("orca", &broken_orca),
        ],
    );
    let site = home.join("site.toml");
    let text = fs::read_to_string(&site).unwrap();
    fs::write(
        &site,
        format!("{text}\n[scheduler]\nkind = \"slurm\"\nqueue = \"cpu\"\ncores = 4\nmemory_gb = 8\nnotify = \"someone@example.org\"\n"),
    )
    .unwrap();
    let slurm = fake_slurm(&dir);
    fs::write(slurm.queue.join("refuse-node-submit"), "").unwrap();

    let started = stdout(&slurm.sayukiclus(&dir, &home, &["site", "init"]));
    assert!(
        started.contains("Submitted probe job 1001 to Slurm: 4 cores, 8 GB, at most 30 minutes, to try Gaussian, ORCA, xTB, CREST on a compute node with dopamine (22 atoms).\nJob 1002 waits for it, as each step's wrap-up job will."),
        "{started}"
    );
    let probe_script = slurm.file("1001.sh");
    assert!(
        probe_script.contains("#SBATCH --ntasks=4\n#SBATCH --cpus-per-task=1\n#SBATCH --mem=8G\n#SBATCH --time=00:30:00\n#SBATCH --partition=cpu\n"),
        "{probe_script}"
    );
    assert!(
        probe_script
            .contains("#SBATCH --mail-type=END,FAIL\n#SBATCH --mail-user=someone@example.org\n"),
        "{probe_script}"
    );
    assert!(
        probe_script.contains("sbatch --test-only --wrap=true --partition='cpu'"),
        "{probe_script}"
    );
    assert_eq!(slurm.file("1002.dependency").trim(), "afterany:1001");
    assert!(slurm
        .file("1002.sh")
        .contains("#SBATCH --mail-user=someone@example.org"));
    assert!(
        slurm
            .file("1002.sh")
            .contains("#SBATCH --cpus-per-task=1\n#SBATCH --mem=2G\n#SBATCH --time=01:00:00\n"),
        "{}",
        slurm.file("1002.sh")
    );

    let waiting = stdout(&slurm.sayukiclus(&dir, &home, &["site", "probe"]));
    assert!(
        waiting.contains(
            "Probe 1: Slurm job 1001 is PENDING. Run `sayukiclus site probe` again once it ends."
        ),
        "{waiting}"
    );
    assert!(
        waiting.contains("warn  mail: probe jobs 1001 and 1002 requested mail to someone@example.org; Slurm lists /usr/sbin/sendmail as MailProg. Mail should arrive as each job ends."),
        "{waiting}"
    );

    slurm.run_all(&home);
    let report = stdout(&slurm.sayukiclus(&dir, &home, &["site", "probe"]));
    assert!(report.contains("Probe 1 (Slurm job 1001 on "), "{report}");
    assert!(
        report.contains(&format!(
            "ok    sayukiclus {} runs on the compute node, so each step's wrap-up can run there as a job",
            env!("CARGO_PKG_VERSION")
        )),
        "{report}"
    );
    assert!(
        report.contains(&format!(
            "ok    Gaussian: {} ran HF/3-21G on dopamine (22 atoms) with 4 cores",
            gaussian.display()
        )),
        "{report}"
    );
    assert!(
        report.contains(&format!(
            "FAIL  ORCA: {} ran HF-3c and failed: ORCA finished by error termination in MPI (",
            broken_orca.display()
        )),
        "{report}"
    );
    assert!(
        report.contains("ok    job dependencies: job 1002 waited for the probe"),
        "{report}"
    );
    assert!(
        report.contains("warn  submission from compute nodes: sbatch refused (sbatch: error: Batch job submission failed: Access/permission denied), so advance = \"auto\" then waits for `sayukiclus go`"),
        "{report}"
    );
    assert!(
        report.ends_with("1 problem to fix in site.toml (`sayukiclus site show` prints it); then `sayukiclus site init` probes again.\n"),
        "{report}"
    );

    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();
    stdout(&slurm.sayukiclus(&dir, &home, &["new", "butane.xyz"]));
    let job = dir.join("butane");
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        toml.replacen("advance = \"review\"", "advance = \"auto\"", 1),
    )
    .unwrap();
    let check = stdout(&slurm.sayukiclus(&job, &home, &["check"]));
    assert!(
        check.contains("warn  advance = \"auto\": the last site probe found that compute nodes cannot run sbatch"),
        "{check}"
    );

    fs::write(slurm.queue.join("refuse-dependency"), "").unwrap();
    let again = stdout(&slurm.sayukiclus(&dir, &home, &["site", "init"]));
    assert!(
        again.contains("Submitted probe job 1003 to Slurm"),
        "{again}"
    );
    assert!(
        again.contains("Slurm took no job that waits for another (sbatch said: sbatch: error: dependencies are not accepted here), so `sayukiclus status` or `go` will wrap each step up instead of a wrap-up job."),
        "{again}"
    );
}

// The data a results/report.html page embeds, as the page's script reads it.
fn report_data(page: &str) -> serde_json::Value {
    let start = page
        .find("id=\"report-data\">")
        .map(|at| at + "id=\"report-data\">".len())
        .expect("report data block");
    let end = start + page[start..].find("</script>").expect("end of report data");
    serde_json::from_str(&page[start..end]).expect("report data is JSON")
}

// `dev bundle` after a step that held two structures: the files a maintainer asks
// for first, the held calculations' work directories, nothing binary and no link
// followed, the job left as it was, and a broken job.toml still bundled.
#[cfg(unix)]
#[test]
fn bundle_packs_what_a_maintainer_needs_and_changes_nothing() {
    use sayuki_engine::job::bundle::zip::entries;

    let (home, job) = standard_job("bundle", |toml| toml);
    stdout(&sayukiclus(&job, &home, &["go"]));
    stdout(&sayukiclus(&job, &home, &["go"]));
    let held = job.join(".sayuki/dft/c002");
    fs::write(held.join("gaussian.chk"), [0u8, 1, 2, 3]).unwrap();
    let outside = job.parent().unwrap().join("private.txt");
    fs::write(&outside, "not the job's").unwrap();
    std::os::unix::fs::symlink(&outside, held.join("linked.txt")).unwrap();
    let mut large = String::from(" Entering Gaussian System\n");
    while large.len() < 3 * 1024 * 1024 {
        large.push_str(" Step number   1 out of a maximum of  100\n");
    }
    large.push_str(" Error termination via Lnk1e\n");
    fs::write(held.join("big.log"), &large).unwrap();
    let before = fs::read(job.join(".sayuki/state.json")).unwrap();

    let printed = stdout(&sayukiclus(&job, &home, &["dev", "bundle"]));
    assert!(printed.contains("Wrote butane-bundle.zip"), "{printed}");
    assert!(
        printed.contains("send it to your group's maintainer"),
        "{printed}"
    );
    assert_eq!(fs::read(job.join(".sayuki/state.json")).unwrap(), before);

    let archive = fs::read(job.join("butane-bundle.zip")).unwrap();
    let files = entries(&archive).unwrap();
    let names = files
        .iter()
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>();
    let text = |name: &str| {
        let (_, bytes) = files
            .iter()
            .find(|(found, _)| found == &format!("butane-bundle/{name}"))
            .unwrap_or_else(|| panic!("{name} is missing: {names:?}"));
        String::from_utf8_lossy(bytes).into_owned()
    };
    assert!(text("README.txt").contains(env!("CARGO_PKG_VERSION")));
    assert!(text("status.txt").contains("Held structures:"));
    assert!(text("check.txt").contains("gaussian"));
    assert!(text("job.toml").contains("[molecule]"));
    assert!(text("butane.xyz").contains("butane"));
    assert_eq!(text("sayuki/state.json").as_bytes(), before.as_slice());
    assert!(text("site/site.toml").contains("[programs.gaussian]"));
    assert!(text("site/sources.txt").contains("site.toml"));
    for id in ["c002", "c003"] {
        assert!(
            names
                .iter()
                .any(|name| name.starts_with(&format!("butane-bundle/sayuki/dft/{id}/"))),
            "{id}: {names:?}"
        );
    }
    assert!(
        !names.iter().any(|name| name.contains("/dft/c001/")),
        "a converged calculation is not held: {names:?}"
    );
    assert!(!names.iter().any(|name| name.ends_with("gaussian.chk")));
    assert!(!names.iter().any(|name| name.ends_with("linked.txt")));
    let cut = text("sayuki/dft/c002/big.log");
    assert!(cut.len() < 1024 * 1024, "{}", cut.len());
    assert!(cut.starts_with(" Entering Gaussian System"));
    assert!(cut.contains("bytes left out by sayukiclus dev bundle"));
    assert!(cut.ends_with(" Error termination via Lnk1e\n"));
    let readme = text("README.txt");
    assert!(
        readme.contains("sayuki/dft/c002/gaussian.chk: left out, not a text file"),
        "{readme}"
    );
    assert!(
        readme.contains("sayuki/dft/c002/big.log: cut to"),
        "{readme}"
    );
    if Command::new("unzip").arg("-v").output().is_ok() {
        let tested = Command::new("unzip")
            .args(["-tq", "butane-bundle.zip"])
            .current_dir(&job)
            .output()
            .unwrap();
        assert!(
            tested.status.success(),
            "{}",
            String::from_utf8_lossy(&tested.stdout)
        );
    }

    // A job.toml that no longer reads is when a bundle is wanted most.
    fs::write(job.join("job.toml"), "schema = 1\n[molecule\n").unwrap();
    let out = job.parent().unwrap().join("broken.zip");
    stdout(&sayukiclus(
        &job,
        &home,
        &["dev", "bundle", "-o", out.to_str().unwrap()],
    ));
    let files = entries(&fs::read(&out).unwrap()).unwrap();
    let readme = String::from_utf8_lossy(&files[0].1).into_owned();
    assert!(readme.contains("the job could not be read"), "{readme}");
    assert!(files
        .iter()
        .any(|(name, bytes)| name == "butane-bundle/job.toml"
            && bytes.starts_with(b"schema = 1\n[molecule")));
    assert!(!files.iter().any(|(name, _)| name.ends_with("status.txt")));
    assert!(files
        .iter()
        .any(|(name, _)| name.ends_with("sayuki/state.json")));

    // Only a directory without a job is refused.
    let empty = temp_dir("bundle-nothing");
    let said = refused(&sayukiclus(&empty, &home, &["dev", "bundle"]));
    assert!(said.contains("has no job.toml"), "{said}");
}

// T2: cluster seeds from `gen assemble` are already the ensemble, so `new --quick`
// on them makes a job that optimizes each with xTB and ranks by that, instead of a
// job with no steps.
#[cfg(unix)]
#[test]
fn quick_on_cluster_seeds_optimizes_each_with_xtb() {
    let dir = temp_dir("job-quick-seeds");
    let home = dir.join("home");
    let xtb = dir.join("fake-xtb");
    write_program(
        &xtb,
        r#"#!/bin/sh
cp "$1" xtbopt.xyz
echo "   *** GEOMETRY OPTIMIZATION CONVERGED AFTER 9 ITERATIONS ***"
echo "          | TOTAL ENERGY              -21.300000000000 Eh   |"
echo " normal termination of xtb"
"#,
    );
    write_site(&home, &[("xtb", &xtb)]);
    fs::write(
        dir.join("water.xyz"),
        "3\nwater\nO 0.000 0.000 0.000\nH 0.957 0.000 0.000\nH -0.240 0.927 0.000\n",
    )
    .unwrap();
    stdout(&sayukiclus(
        &dir,
        &home,
        &[
            "gen",
            "assemble",
            "--fragment",
            "water.xyz",
            "--copies",
            "3",
            "--count",
            "3",
            "--seed",
            "1",
            "-o",
            "seeds.xyz",
        ],
    ));
    stdout(&sayukiclus(&dir, &home, &["new", "--quick", "seeds.xyz"]));
    let job = dir.join("seeds");
    let check = stdout(&sayukiclus(&job, &home, &["check"]));
    assert!(check.contains("opt"), "{check}");
    let ran = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(ran.contains("opt (xtb opt): 3 converged"), "{ran}");
    let state = state(&job);
    assert_eq!(state["steps"][0]["name"], "opt");
    assert_eq!(state["final_result"]["expression"], "opt.E");
}

// A job computes every structure with one charge and multiplicity, so a file whose
// frames state different ones is refused, by `new` and by a job that names it,
// rather than the first frame's being applied to all of them (issue #27).
#[test]
fn frames_that_state_different_charges_are_refused() {
    let dir = temp_dir("job-mixed-states");
    let home = dir.join("home");
    write_site(&home, &[]);
    let mixed = format!(
        "{}{}",
        xyz(&butane(), "1 2 cation"),
        xyz(&butane(), "0 1 neutral")
    );
    fs::write(dir.join("states.xyz"), &mixed).unwrap();
    let refusal = refused(&sayukiclus(&dir, &home, &["new", "states.xyz"]));
    assert!(
        refusal.contains("states.xyz gives frame 1 charge 1 and frame 2 charge 0; a job computes all its structures with one charge and multiplicity"),
        "{refusal}"
    );
    assert!(!dir.join("states").exists());

    // A job whose structure file was changed to such a file refuses to load.
    let same = format!(
        "{}{}",
        xyz(&butane(), "0 1 first"),
        xyz(&butane(), "0 1 second")
    );
    fs::write(dir.join("pair.xyz"), same).unwrap();
    stdout(&sayukiclus(&dir, &home, &["new", "--quick", "pair.xyz"]));
    fs::write(dir.join("pair/pair.xyz"), &mixed).unwrap();
    let refusal = refused(&sayukiclus(&dir.join("pair"), &home, &["check"]));
    assert!(
        refusal.contains("pair.xyz gives frame 1 charge 1 and frame 2 charge 0"),
        "{refusal}"
    );
}

// A template that writes numbers where `{charge} {multiplicity}` belong would
// compute another species than the job records, so `check` and `go` refuse it
// (issue #28).
#[cfg(unix)]
#[test]
fn a_template_with_another_charge_is_refused() {
    let (home, job) = standard_job("job-template-charge", |toml| {
        toml + "\n[[step]]\nname = \"sp\"\nmethod = \"sp.inp\"\n"
    });
    fs::write(job.join("sp.inp"), "! HF-3c\n* xyz 1 2\n{coordinates}\n*\n").unwrap();
    let check = sayukiclus(&job, &home, &["check"]);
    assert!(!check.status.success());
    let printed = String::from_utf8_lossy(&check.stdout);
    assert!(
        printed.contains("step sp: method sp.inp asks ORCA for charge 1 and multiplicity 2, but the job is charge 0 and multiplicity 1; write {charge} {multiplicity} there"),
        "{printed}"
    );
    // `go` runs the steps before it, then refuses to start ORCA.
    stdout(&sayukiclus(&job, &home, &["go"]));
    stdout(&sayukiclus(&job, &home, &["go"]));
    let refusal = refused(&sayukiclus(&job, &home, &["go"]));
    assert!(refusal.contains("asks ORCA for charge 1"), "{refusal}");
    assert!(!job.join(".sayuki/sp").exists());

    fs::write(
        job.join("sp.inp"),
        "! HF-3c\n* xyz {charge} {multiplicity}\n{coordinates}\n*\n",
    )
    .unwrap();
    stdout(&sayukiclus(&job, &home, &["check"]));
    stdout(&sayukiclus(&job, &home, &["go"]));
}

// Methods written as papers write them stopped the real programs in the rc.1
// validation (Gaussian's QPErr on def2-SVP, ORCA's refusal of D3(BJ)), so `check`
// fails on them with the program's own name, before anything is queued.
#[cfg(unix)]
#[test]
fn paper_notation_in_a_method_is_refused_with_the_native_name() {
    let (home, job) = standard_job("job-paper-notation", |toml| {
        toml + "\n[[step]]\nname = \"dft\"\nmethod = \"B3LYP/def2-SVP\"\n\n[[step]]\nname = \"sp\"\nmethod = \"B3LYP-D3(BJ)/def2-TZVP\"\n"
    });
    let check = sayukiclus(&job, &home, &["check"]);
    assert!(!check.status.success());
    let printed = String::from_utf8_lossy(&check.stdout);
    assert!(
        printed.contains("FAIL  step dft: method B3LYP/def2-SVP writes def2-SVP, which Gaussian stops on with QPErr; Gaussian names def2 basis sets without the hyphen, so write Def2SVP"),
        "{printed}"
    );
    assert!(
        printed.contains("FAIL  step sp: method B3LYP-D3(BJ)/def2-TZVP writes D3(BJ), which ORCA does not read; write D3BJ as a word of its own"),
        "{printed}"
    );

    let toml = fs::read_to_string(job.join("job.toml"))
        .unwrap()
        .replace("B3LYP/def2-SVP", "B3LYP/Def2SVP EmpiricalDispersion=GD3BJ")
        .replace("B3LYP-D3(BJ)/def2-TZVP", "B3LYP D3BJ def2-TZVP");
    fs::write(job.join("job.toml"), toml).unwrap();
    stdout(&sayukiclus(&job, &home, &["check"]));
}

// ORCA's own process count on a `!` line, `PALn` or ORCA 7's `PALn(ixj)`, would
// disagree with the %pal SayukiClus writes from the step's cores, which is also
// what the scheduler gives, so `check` refuses it before anything is queued.
#[cfg(unix)]
#[test]
fn an_orca_process_count_in_a_method_is_refused() {
    let (home, job) = standard_job("job-orca-pal", |toml| {
        toml + "\n[[step]]\nname = \"sp\"\nmethod = \"r2SCAN-3c PAL8(4x2) TightSCF\"\n"
    });
    let check = sayukiclus(&job, &home, &["check"]);
    assert!(!check.status.success());
    let printed = String::from_utf8_lossy(&check.stdout);
    assert!(
        printed.contains("FAIL  step sp: method r2SCAN-3c PAL8(4x2) TightSCF writes PAL8(4x2), a process count of its own beside the %pal nprocs SayukiClus writes from the step's cores"),
        "{printed}"
    );

    let toml = fs::read_to_string(job.join("job.toml"))
        .unwrap()
        .replace(" PAL8(4x2)", "");
    fs::write(job.join("job.toml"), toml).unwrap();
    stdout(&sayukiclus(&job, &home, &["check"]));
}

// A finished job follows job.toml's [thermo] and [final] energy at the next go:
// the frequency logs are read again at the new temperature before anything is
// summed, so no sum mixes two temperatures (issue #17), and the final ensemble is
// summed and selected again with the new expression, which results/ names (issue
// #18). `dft.G - dft.Gcorr` is dft's electronic energy, so the ensemble is ranked
// by E (issue #40). The files of results/ carry the job's charge and multiplicity
// and a free energy's temperature, so they can be read back (issues #41 and #46).
#[cfg(unix)]
#[test]
fn a_finished_job_follows_changes_to_thermo_and_the_final_energy() {
    let (home, job) = standard_job("job-thermo-change", |toml| toml);
    for _ in 0..3 {
        stdout(&sayukiclus(&job, &home, &["go"]));
    }
    let before = state(&job);
    let g_298 = before["steps"][1]["results"]["c001"]["thermo"]["g"]
        .as_f64()
        .unwrap();
    assert_eq!(
        before["steps"][1]["results"]["c001"]["thermo"]["basis"]["temperature"],
        298.15
    );
    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    assert!(ensemble.contains("\n0 1 id=c001 G="), "{ensemble}");
    assert!(
        ensemble.contains(" standard_state=gas standard_pressure_atm=1 T=298.15\n"),
        "{ensemble}"
    );
    let steps = fs::read_to_string(job.join("results/steps/2-dft.xyz")).unwrap();
    assert!(steps.contains(" T=298.15\n"), "{steps}");
    let structure = fs::read_to_string(job.join("results/structures/01_c001_dG0.00.xyz")).unwrap();
    assert!(structure.starts_with("14\n0 1 c001 rank 1"), "{structure}");

    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        toml.clone() + "\n[thermo]\ntemperature = 350.0\n",
    )
    .unwrap();
    let status = stdout(&sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains("Next: [thermo] changed in job.toml; run `sayukiclus go`"),
        "{status}"
    );
    let again = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        again.contains("Thermochemistry of step dft computed again for"),
        "{again}"
    );
    assert!(again.contains("350"), "{again}");
    let after = state(&job);
    let thermo = &after["steps"][1]["results"]["c001"]["thermo"];
    assert_eq!(thermo["basis"]["temperature"], 350.0);
    assert!(thermo["g"].as_f64().unwrap() < g_298);
    assert_eq!(after["final_result"]["temperature"], 350.0);
    let gcorr = thermo["gcorr"].as_f64().unwrap();
    let final_g = after["final_result"]["entries"][0]["energy_hartree"]
        .as_f64()
        .unwrap();
    assert!((final_g - (-158.512345678 + gcorr)).abs() < 1e-9);
    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    assert!(ensemble.contains(" T=350.00\n"), "{ensemble}");
    let methods = fs::read_to_string(job.join("results/methods.txt")).unwrap();
    assert!(methods.contains("Thermochemistry at 350.00 K"), "{methods}");
    let status = stdout(&sayukiclus(&job, &home, &["status"]));
    assert!(status.contains("The route is finished"), "{status}");

    fs::write(
        job.join("job.toml"),
        toml + "\n[thermo]\ntemperature = 350.0\n\n[final]\nenergy = \"dft.G - dft.Gcorr\"\n",
    )
    .unwrap();
    let status = stdout(&sayukiclus(&job, &home, &["status"]));
    assert!(status.contains("Next: [final] energy changed"), "{status}");
    let again = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(
        again.contains("The final energy is now dft.G - dft.Gcorr"),
        "{again}"
    );
    let after = state(&job);
    assert_eq!(after["final_result"]["expression"], "dft.G - dft.Gcorr");
    assert_eq!(after["final_result"]["free_energy"], false);
    let final_e = after["final_result"]["entries"][0]["energy_hartree"]
        .as_f64()
        .unwrap();
    assert!((final_e - -158.123456).abs() < 1e-9, "{final_e}");
    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    assert!(
        ensemble.contains("\n0 1 id=c001 E=-158.1234560000"),
        "{ensemble}"
    );
    assert!(!ensemble.contains(" T="), "{ensemble}");
    let methods = fs::read_to_string(job.join("results/methods.txt")).unwrap();
    assert!(
        methods.contains("Final energy: E = dft.G - dft.Gcorr"),
        "{methods}"
    );

    // A job made from the ensemble reads the charge and multiplicity back.
    let copy = job.parent().unwrap().join("again");
    fs::create_dir_all(&copy).unwrap();
    fs::copy(job.join("results/ensemble.xyz"), copy.join("ensemble.xyz")).unwrap();
    stdout(&sayukiclus(
        &copy,
        &home,
        &["new", "--quick", "ensemble.xyz"],
    ));
    let toml = fs::read_to_string(copy.join("ensemble/job.toml")).unwrap();
    assert!(
        toml.contains(
            "# charge is read from ensemble.xyz\n# multiplicity is read from ensemble.xyz\n"
        ),
        "{toml}"
    );
}

// A step's method changed after its pilot ran. Energies of two methods are never
// ranked together, so `go` refuses to run the rest of the step until the pilot
// runs again with the new method, which `retry` allows although it converged
// (issue #35).
#[cfg(unix)]
#[test]
fn a_method_changed_after_a_pilot_runs_the_pilot_again_first() {
    let (home, job) = standard_job("job-pilot-method", |toml| {
        toml + "\n[[step]]\nname = \"dft\"\npilot = 2\n"
    });
    stdout(&sayukiclus(&job, &home, &["go"]));
    stdout(&sayukiclus(&job, &home, &["go"]));
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        toml.replace(
            "pilot = 2\n",
            "pilot = 2\nmethod = \"B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ\"\n",
        ),
    )
    .unwrap();

    let refusal = refused(&sayukiclus(&job, &home, &["go"]));
    assert!(
        refusal.contains("the method of step dft changed after c001 ran")
            && refusal.contains("sayukiclus retry c001"),
        "{refusal}"
    );
    let status = stdout(&sayukiclus(&job, &home, &["status"]));
    assert!(
        status.contains("run `sayukiclus retry c001` to run the pilot with it"),
        "{status}"
    );
    // The retry runs the pilot's converged structure with the new method, and
    // stops for the pilot to be checked again; once it has, it is not stale.
    let retried = stdout(&sayukiclus(&job, &home, &["retry", "c001"]));
    assert!(
        retried.contains("Pilot: 2 of the 4 structures of step dft ran."),
        "{retried}"
    );
    let input = fs::read_to_string(job.join(".sayuki/dft/c001/input.gjf")).unwrap();
    assert!(input.contains("B3LYP/6-31G(d)"), "{input}");
    assert!(job.join(".sayuki/dft/c001.attempt1").exists());
    let again = refused(&sayukiclus(&job, &home, &["retry", "c001"]));
    assert!(again.contains("there is nothing to retry"), "{again}");

    let rest = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(rest.contains("for step sp (2 structures)"), "{rest}");
    let input = fs::read_to_string(job.join(".sayuki/dft/c004/input.gjf")).unwrap();
    assert!(input.contains("B3LYP/6-31G(d)"), "{input}");
}

#[test]
fn a_new_job_from_an_isostat_cluster_keeps_the_electronic_state() {
    let dir = temp_dir("cluster-charge-spin");
    let home = dir.join("home");
    write_site(&home, &[]);
    fs::write(dir.join("ion.xyz"), "2\n1 2 E=-1\nH 0 0 0\nH 0 0 0.9\n").unwrap();
    stdout(&sayukiclus(
        &dir,
        &home,
        &["isostat", "-i", "ion.xyz", "-o", "cluster.xyz"],
    ));
    stdout(&sayukiclus(&dir, &home, &["new", "--quick", "cluster.xyz"]));
    let toml = fs::read_to_string(dir.join("cluster/job.toml")).unwrap();
    assert!(toml.contains("# charge is read from cluster.xyz"), "{toml}");
    assert!(
        toml.contains("# multiplicity is read from cluster.xyz"),
        "{toml}"
    );
    let frames = sayuki_engine::xyz::read_xyz(dir.join("cluster.xyz"), None).unwrap();
    assert_eq!(
        (frames[0].charge, frames[0].multiplicity),
        (Some(1), Some(2))
    );
}

#[cfg(unix)]
#[test]
fn a_pilot_uses_the_orca_basis_block_and_final_populations_use_the_current_temperature() {
    let dir = temp_dir("pilot-basis");
    let home = dir.join("home");
    write_site(&home, &[("orca", &fake_orca(&dir))]);
    fs::write(
        dir.join("frames.xyz"),
        xyz(&butane(), "first") + &xyz(&butane(), "second"),
    )
    .unwrap();
    let toml = "schema=1\n[molecule]\nstructure='frames.xyz'\ncharge=0\nmultiplicity=1\n[route]\npreset='custom'\n[[step]]\nname='sp'\nprogram='orca'\nkind='sp'\nmethod='basis.inp'\npilot=1\nkeep='all'\n[final]\nenergy='sp.E'\nkeep='all'\n";
    fs::write(dir.join("job.toml"), toml).unwrap();
    let template = "! PBE\n%basis\n Basis \"def2-SVP\"\nend\n* xyz {charge} {multiplicity}\n{coordinates}\n*\n";
    fs::write(dir.join("basis.inp"), template).unwrap();
    stdout(&sayukiclus(&dir, &home, &["go"]));
    fs::write(dir.join("basis.inp"), template.replace("SVP", "TZVP")).unwrap();
    let error = refused(&sayukiclus(&dir, &home, &["go"]));
    assert!(error.contains("retry c001"), "{error}");
    assert!(!dir.join(".sayuki/sp/c002").exists());
    // A pilot created by rc.1 has only the short method name in state, but
    // still has the real input from before the method was changed.
    let mut old = state(&dir);
    for map in ["units", "results"] {
        old["steps"][0][map]["c001"]
            .as_object_mut()
            .unwrap()
            .remove("input_details");
    }
    fs::write(
        dir.join(".sayuki/state.json"),
        serde_json::to_vec(&old).unwrap(),
    )
    .unwrap();
    assert!(refused(&sayukiclus(&dir, &home, &["go"])).contains("retry c001"));
    stdout(&sayukiclus(&dir, &home, &["retry", "c001"]));
    stdout(&sayukiclus(&dir, &home, &["go"]));
    let population = || {
        state(&dir)["final_result"]["entries"][0]["population"]
            .as_f64()
            .unwrap()
    };
    let cold = population();
    fs::write(
        dir.join("job.toml"),
        format!("{toml}\n[thermo]\ntemperature=600\n"),
    )
    .unwrap();
    stdout(&sayukiclus(&dir, &home, &["go"]));
    assert!(population() < cold);
    assert_eq!(state(&dir)["final_result"]["temperature"], 600.0);
    // Rebuilding is allowed after an edit; the exported electronic state is
    // that of the calculations, even when the input file has no charge labels.
    fs::write(
        dir.join("job.toml"),
        toml.replace("charge=0", "charge=1")
            .replace("multiplicity=1", "multiplicity=2"),
    )
    .unwrap();
    stdout(&sayukiclus(&dir, &home, &["results"]));
    assert!(fs::read_to_string(dir.join("results/ensemble.xyz"))
        .unwrap()
        .contains("\n0 1 id=c001"));
}

#[cfg(unix)]
#[test]
fn an_unreadable_legacy_log_cannot_lend_g_to_a_new_temperature() {
    let (home, job) = standard_job("legacy-thermo-basis", |toml| toml);
    for _ in 0..3 {
        stdout(&sayukiclus(&job, &home, &["go"]));
    }
    let mut old = state(&job);
    for map in ["units", "results"] {
        for unit in old["steps"][1][map].as_object_mut().unwrap().values_mut() {
            if let Some(thermo) = unit["thermo"].as_object_mut() {
                thermo.remove("basis");
            }
        }
    }
    fs::write(
        job.join(".sayuki/state.json"),
        serde_json::to_vec(&old).unwrap(),
    )
    .unwrap();
    let log = job.join(".sayuki/dft/c004/run.log");
    fs::rename(&log, log.with_extension("saved")).unwrap();
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        format!("{toml}\n[thermo]\ntemperature=600\n"),
    )
    .unwrap();
    let ran = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(ran.contains("could not be computed again"), "{ran}");
    let state = state(&job);
    assert!(state["final_result"]["incomplete"]["c004"].is_string());
    let output = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    assert!(
        output.contains("T=600.00") && !output.contains("id=c004"),
        "{output}"
    );
    fs::rename(log.with_extension("saved"), &log).unwrap();
    stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(fs::read_to_string(job.join("results/ensemble.xyz"))
        .unwrap()
        .contains("id=c004"));
}

#[cfg(unix)]
#[test]
fn an_accepted_partial_hessian_has_an_electronic_result_only() {
    let dir = temp_dir("partial-hessian");
    let home = dir.join("home");
    let gaussian = dir.join("fake-frequencies");
    write_program(&gaussian, "#!/bin/sh\ncat >/dev/null\necho ' SCF Done: E(RHF) = -76.0 A.U.'\necho ' Frequencies -- 1000 2500'\necho ' Normal termination of Gaussian 16'\n");
    write_site(&home, &[("gaussian", &gaussian)]);
    fs::write(
        dir.join("water.xyz"),
        "3\n0 1\nO 0 0 0\nH 0.958 0 0\nH -0.24 0.927 0\n",
    )
    .unwrap();
    let toml = "schema=1\n[molecule]\nstructure='water.xyz'\n[route]\npreset='custom'\n[[step]]\nname='vib'\nprogram='gaussian'\nkind='freq'\n[final]\nenergy='vib.G'\n";
    fs::write(dir.join("job.toml"), toml).unwrap();
    stdout(&sayukiclus(&dir, &home, &["go"]));
    assert_eq!(
        state(&dir)["steps"][0]["results"]["input"]["state"],
        "suspicious"
    );
    stdout(&sayukiclus(
        &dir,
        &home,
        &["accept", "input", "--reason", "intentional partial Hessian"],
    ));
    assert!(state(&dir)["final_result"]["incomplete"]["input"].is_string());
    fs::write(dir.join("job.toml"), toml.replace("vib.G", "vib.E")).unwrap();
    stdout(&sayukiclus(&dir, &home, &["go"]));
    assert_eq!(
        state(&dir)["final_result"]["entries"][0]["energy_hartree"],
        -76.0
    );
}

// `dev evidence` prints what the job model reads from one log, for checking a new
// program version (ORCA 7) against SayukiClus. The log is synthetic, built from
// the markers the readers look for.
#[test]
fn dev_evidence_prints_what_the_job_model_reads_from_a_log() {
    let dir = temp_dir("dev-evidence");
    let log = "---------------------------------\nCARTESIAN COORDINATES (ANGSTROEM)\n---------------------------------\n  O      0.000000    0.000000    0.117000\n  H      0.000000    0.757000   -0.468000\n  H      0.000000   -0.757000   -0.468000\n\nSCF CONVERGED AFTER  10 CYCLES\nFINAL SINGLE POINT ENERGY       -76.100000000000\n                    *** THE OPTIMIZATION HAS CONVERGED ***\n-----------------------\nVIBRATIONAL FREQUENCIES\n-----------------------\n   0:         0.00 cm**-1\n   1:         0.00 cm**-1\n   2:         0.00 cm**-1\n   3:         0.00 cm**-1\n   4:         0.00 cm**-1\n   5:         0.00 cm**-1\n   6:      1595.00 cm**-1\n   7:      3657.00 cm**-1\n   8:      3756.00 cm**-1\n------------\nNORMAL MODES\n------------\nPoint Group: C2v, Symmetry Number: 2\n                             ****ORCA TERMINATED NORMALLY****\n";
    fs::write(dir.join("water.out"), log).unwrap();
    let printed = stdout(&sayukiclus(
        &dir,
        &dir,
        &[
            "dev",
            "evidence",
            "water.out",
            "--program",
            "orca",
            "--task",
            "optfreq",
        ],
    ));
    for line in [
        "log: water.out\n",
        "normal termination: yes\n",
        "optimization: converged\n",
        "energy: -76.1000000000 Eh\n",
        "frequencies: 9 (0 imaginary)\n",
        "verdict: converged\nstate: converged\n",
        "symmetry number 2 (log)\n",
    ] {
        assert!(printed.contains(line), "{line}: {printed}");
    }

    // Cut before its ending, the same log is held, with the reason a person reads.
    fs::write(
        dir.join("cut.out"),
        log.replace("****ORCA TERMINATED NORMALLY****", ""),
    )
    .unwrap();
    let printed = stdout(&sayukiclus(
        &dir,
        &dir,
        &[
            "dev",
            "evidence",
            "cut.out",
            "--program",
            "orca",
            "--task",
            "optfreq",
            "--json",
        ],
    ));
    assert!(
        printed.contains("\"normal_termination\": false"),
        "{printed}"
    );
    assert!(!printed.contains("\"verdict\": \"converged\""), "{printed}");

    let wrong = sayukiclus(
        &dir,
        &dir,
        &[
            "dev",
            "evidence",
            "water.out",
            "--program",
            "orca6",
            "--task",
            "sp",
        ],
    );
    assert_eq!(wrong.status.code(), Some(2));
}
