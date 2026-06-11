use sayuki_clus::config::SayukiConfig;
use sayuki_clus::doctor::{
    doctor_table, run_doctor, strict_result, CheckStatus, DoctorCheck, DoctorOptions,
};
use sayuki_clus::generate::{
    genmer_report_text, gentor_report_text, parse_bond_spec, parse_genmer_acceptance_quota_spec,
    parse_genmer_centroid_region_spec, parse_genmer_distance_window_spec,
    parse_genmer_fixed_fragment_spec, parse_genmer_fragment_label_spec,
    parse_genmer_pair_distance_spec, parse_genmer_pair_distance_window_spec,
    parse_genmer_placement_center_spec, parse_genmer_placement_centers_spec,
    parse_genmer_region_label_spec, parse_genmer_region_requirement_spec, parse_gentor_atom_spec,
    parse_gentor_bond_pattern_spec, parse_torsion_spec, run_genmer, run_gentor, GenmerDedupMode,
    GenmerFragment, GenmerOptions, GenmerPlaneSide, GentorOptions, RotorMode,
};
use sayuki_clus::init::{init_project, template_text, InitOptions, InitTemplate};
use sayuki_clus::isostat::{
    parse_atom_exclusion, parse_atom_selection, parse_dihedral_selection, parse_isostat_mode,
    run_isostat, summary_table, write_report, IsostatOptions, TopologyMode,
};
use sayuki_clus::project::{
    init_project_directory, load_project, project_template_text, ProjectDefinition,
    ProjectInitOptions, ProjectStage, ProjectTemplate,
};
use sayuki_clus::recipe::{
    recipe_list_table, recipe_text, write_recipe, Recipe, RecipeWriteOptions,
};
use sayuki_clus::run::{
    inspect_run, inspect_table, parse_frame_list, parse_run_scheduler, plan_batch, plan_table,
    run_batch_detailed, run_worker, scheduler_plan_table, EnergyUnit, RunBackend, RunBatchMode,
    RunOptions, RunScheduler,
};
use sayuki_clus::sample::{
    parse_crest_runtype, parse_sample_collect, parse_sample_engine, plan_sample, run_sample,
    sample_plan_table, SampleEngine, SampleOptions,
};
use sayuki_clus::script::{script_text, write_script, ScriptWriteOptions};
use sayuki_clus::thermo::{
    combine_sp_thermo, import_thermo_table, parse_thermo_engine, parse_thermo_model,
    parse_thermo_standard_state_setting, run_thermo, run_thermo_ensemble,
    thermo_ensemble_report_text, ThermoCombineOptions, ThermoEnsembleOptions, ThermoImportOptions,
    ThermoOptions, ThermoStandardState,
};
use sayuki_clus::{Result, SayukiError};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

fn print_help() {
    println!(
        "sayukiclus\n\nUSAGE:\n  sayukiclus <COMMAND> [OPTIONS]\n\nCOMMANDS:\n  project   Create and manage project-level workflow templates\n  stage     Run or inspect stages from sayuki.project.toml\n  init      Write a starter sayuki.toml task file\n  recipe    List and write named workflow recipes\n  script    Write Linux/POSIX workflow wrapper scripts\n  generate  Generate initial traj.xyz structures\n  isostat   Deduplicate and sort multi-frame XYZ structures\n  thermo    Compute Shermo-like thermochemistry and write XYZ labels\n  run       Split traj.xyz, run an external command per frame, collect isomers.xyz\n  sample    Run a conformer sampling engine and collect sampled.xyz\n  workflow  Run a source pipeline and then isostat in one step\n  inspect   Inspect a .sayukiclus run directory\n  doctor    Check server environment and planned backend commands\n\nRun 'sayukiclus <COMMAND> --help' for command options."
    );
}

fn print_version() {
    println!("sayukiclus {}", env!("CARGO_PKG_VERSION"));
}

fn print_isostat_help() {
    println!(
        "USAGE:\n  sayukiclus isostat [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n  -i, --input <PATH>          Input multi-frame XYZ [default: isomers.xyz]\n  -o, --output <PATH>         Output clustered XYZ [default: cluster.xyz]\n      --report <PATH>         Write a CREGEN-like text report\n      --dry-run               Print planned isostat input/output without reading or writing XYZ\n      --mode <MODE>           Sorting mode: fast, cregen [default: fast]\n      --geom-thresh <VALUE>   Geometry threshold in Angstrom [default: 0.1]\n      --energy-thresh <VALUE> Energy threshold in kcal/mol [default: 0.25]\n      --energy-window <VALUE> Keep frames within kcal/mol from the minimum energy\n      --rmsd-thresh <VALUE>   Best-fit RMSD threshold in Angstrom\n      --subrmsd-atoms <LIST>  Use 1-based atoms/ranges for geometry and RMSD comparison\n      --pca                   Add PCA coordinates to summary/report\n      --pca-components <N>    Number of PCA components to report [default: 2]\n      --pca-exclude-atoms <LIST>  Exclude 1-based atoms/ranges from PCA setup\n      --dihedral-pca <LIST>   Add explicit 1-based dihedral sin/cos PCA to report\n      --kmeans <N>            Group dihedral PCA coordinates into N report groups\n      --rot-thresh <VALUE>    Relative rotational-constant threshold\n      --boltzmann-thresh <F>  Minimum Boltzmann weight fraction to keep\n      --topology-check <MODE> Topology mode: off, filter [default: off]\n      --topology-scale <VALUE> Bond cutoff scale for topology checks [default: 1.25]\n      --topology-reference <PATH> Reference XYZ for topology filtering\n  -T <VALUE>                  Boltzmann temperature in K [default: 298.15]\n      --top <N>               Keep only first N clusters after energy sorting\n      --energy-key <KEYS>     Comma/space separated comment keys used as energy labels\n  -q, --quiet                 Suppress table output"
    );
}

fn print_thermo_help() {
    println!(
        "USAGE:\n  sayukiclus thermo <orca|gaussian> [OPTIONS]\n  sayukiclus thermo import [OPTIONS]\n  sayukiclus thermo combine [OPTIONS]\n  sayukiclus thermo ensemble [OPTIONS]\n  sayukiclus shermo <orca|gaussian|import|combine|ensemble> [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load [thermo] config before CLI overrides\n  -i, --input <PATH>          XYZ from frequency jobs [default: outputs/isomers.orca-freq.xyz]\n  -o, --output <PATH>         XYZ with thermochemistry labels [default: outputs/isomers.free-energy.xyz]\n      --workdir <PATH>        Run work root containing frame_000001/run.log [default: .sayukiclus/orca-freq]\n      --log-pattern <TEXT>    Log path pattern with {{index}} or {{index:06}}\n  -T, --temperature <K>       Thermochemistry temperature [default: 298.15]\n      --pressure <ATM>        Ideal-gas pressure in atm [default: 1.0]\n      --standard-state <NAME> Standard state: gas, molar [default: gas]\n      --concentration <M>     Molar standard concentration for --standard-state molar [default: 1.0]\n      --thermo-model <NAME>   Thermochemistry model: rrho, qrrho [default: rrho]\n      --freq-scale <VALUE>    Harmonic frequency scale factor [default: 1.0]\n      --freq-floor <CM-1>     Raise positive frequencies below this value [default: 0]\n      --qrrho-cutoff <CM-1>   qRRHO interpolation cutoff [default: 100]\n      --qrrho-alpha <VALUE>   qRRHO damping exponent [default: 4]\n      --symmetry <N>          Rotational symmetry number [default: 1]\n      --dry-run               Print planned thermo write without reading inputs/logs or creating output\n  -q, --quiet                 Suppress per-frame output\n\nIMPORT OPTIONS:\n      --table <PATH>          CSV/TSV table with a thermochemistry column\n      --energy-key <KEY>      Table column and XYZ comment key to import [default: G]\n      --align-by <KEY>        Match table rows by comment metadata key instead of order\n      --source-frame          Shortcut for --align-by source_frame\n  -i, --input <PATH>          Input multi-frame XYZ [default: isomers.xyz]\n  -o, --output <PATH>         Output XYZ with imported labels [default: isomers.gibbs.xyz]\n\nCOMBINE OPTIONS:\n  -i, --input <PATH>          High-level single-point XYZ with E labels [default: outputs/isomers.orca-sp.xyz]\n      --corrections <PATH>    Low-level frequency thermo XYZ with Gcorr labels [default: outputs/isomers.gaussian-thermo.xyz]\n  -o, --output <PATH>         Output XYZ with combined G labels [default: outputs/isomers.final-free-energy.xyz]\n      --sp-energy-key <KEY>   High-level energy key [default: E]\n      --correction-key <KEY>  Thermochemistry correction key [default: Gcorr]\n      --output-key <KEY>      Combined free-energy key [default: G]\n      --sp-method-label <TEXT> Method label for high-level SP provenance\n      --correction-method-label <TEXT> Method label for frequency-correction provenance\n      --align-by <KEY>        Match correction frames by comment metadata key instead of order\n      --source-frame          Shortcut for --align-by source_frame\n\nENSEMBLE OPTIONS:\n  -i, --input <PATH>          Input multi-frame XYZ with energy labels [default: isomers.xyz]\n      --energy-key <KEY>      Comment key used for Boltzmann weights [default: G]\n      --report <PATH>         Write ensemble report instead of printing it\n  -T, --temperature <K>       Boltzmann temperature [default: 298.15]"
    );
    println!(
        "\nSCALE OPTIONS:\n      --freq-scale <VALUE>    Set ZPE, heat, entropy, and CV scales together\n      --zpe-scale <VALUE>     ZPE scale factor; aliases: --sclZPE, --scl-zpe\n      --heat-scale <VALUE>    U/H heating scale factor; aliases: --sclheat, --scl-heat\n      --entropy-scale <VALUE> Entropy scale factor; aliases: --sclS, --scl-s\n      --cv-scale <VALUE>      Reserved CV scale factor; aliases: --sclCV, --scl-cv"
    );
}

fn print_thermo_import_help() {
    println!(
        "USAGE:\n  sayukiclus thermo import [OPTIONS]\n  sayukiclus shermo import [OPTIONS]\n\nOPTIONS:\n  -i, --input <PATH>          Input multi-frame XYZ [default: isomers.xyz]\n  -o, --output <PATH>         Output XYZ with imported labels [default: isomers.gibbs.xyz]\n      --table <PATH>          CSV/TSV table with a thermochemistry column\n      --energy-key <KEY>      Table column and XYZ comment key to import [default: G]\n      --align-by <KEY>        Match table rows by comment metadata key instead of order\n      --source-frame          Shortcut for --align-by source_frame\n      --dry-run               Parse inputs and print planned write without creating output\n  -q, --quiet                 Suppress per-frame output"
    );
}

fn print_thermo_combine_help() {
    println!(
        "USAGE:\n  sayukiclus thermo combine [OPTIONS]\n  sayukiclus shermo combine [OPTIONS]\n\nOPTIONS:\n  -i, --input <PATH>          High-level single-point XYZ with E labels [default: outputs/isomers.orca-sp.xyz]\n      --corrections <PATH>    Low-level frequency thermo XYZ with Gcorr labels [default: outputs/isomers.gaussian-thermo.xyz]\n  -o, --output <PATH>         Output XYZ with combined free-energy labels [default: outputs/isomers.final-free-energy.xyz]\n      --sp-energy-key <KEY>   High-level energy key [default: E]\n      --correction-key <KEY>  Thermochemistry correction key [default: Gcorr]\n      --output-key <KEY>      Combined free-energy key [default: G]\n      --sp-method-label <TEXT> Method label for the high-level SP term in provenance\n      --correction-method-label <TEXT> Method label for the frequency correction term in provenance\n      --align-by <KEY>        Match correction frames by comment metadata key instead of order\n      --source-frame          Shortcut for --align-by source_frame\n      --dry-run               Print planned combine write without reading inputs or creating output\n  -q, --quiet                 Suppress per-frame output"
    );
}

fn print_thermo_ensemble_help() {
    println!(
        "USAGE:\n  sayukiclus thermo ensemble [OPTIONS]\n  sayukiclus shermo ensemble [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load [thermo] config before CLI overrides\n  -i, --input <PATH>          Input multi-frame XYZ with energy labels [default: isomers.xyz]\n      --energy-key <KEY>      Comment key used for Boltzmann weights [default: G]\n  -T, --temperature <K>       Boltzmann temperature in K [default: 298.15]\n      --report <PATH>         Write ensemble report to a file instead of stdout\n      --dry-run               Print planned ensemble analysis without reading input or writing report\n  -q, --quiet                 Suppress stdout; useful with --report"
    );
}

fn print_run_help() {
    println!(
        "USAGE:\n  sayukiclus run [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n  -i, --input <PATH>          Input multi-frame XYZ [default: traj.xyz]\n  -o, --output <PATH>         Output multi-frame XYZ [default: isomers.xyz]\n      --dry-run               Print planned frame commands without running them\n      --command <COMMAND>     Shell command run in each frame directory\n      --backend <NAME>        Backend preset: generic, xtb, orca, gaussian, mopac, ase, maple, openbabel [default: generic]\n      --xtb-bin <COMMAND>     xTB executable used by --backend xtb [default: xtb]\n      --xtb-gfn <N>           xTB GFN parametrization, e.g. 1 or 2\n      --xtb-opt-level <LEVEL> xTB optimization level, e.g. loose/tight/vtight\n      --xtb-acc <REAL>        xTB SCC accuracy, lower is tighter\n      --xtb-etemp <REAL>      xTB electronic temperature in K\n      --xtb-cycles <N>        Max xTB optimization cycles\n      --xtb-parallel <N>      Processes passed to xTB -P/--parallel\n      --xtb-solvent <NAME>    xTB implicit solvent\n      --xtb-solvent-model <M> xTB solvent model: alpb or gbsa [default: alpb]\n      --xtb-solvent-reference <REF>  xTB solvation reference, e.g. reference/bar1M\n      --xtb-input <PATH>      xTB detailed input/xcontrol file\n      --xtb-namespace <NAME>  xTB namespace for generated files\n      --xtb-strict           Turn xTB warnings into errors\n      --xtb-copy-input       Copy xcontrol input into each xTB run\n      --xtb-no-restart       Disable xTB restart file reuse\n      --xtb-args <ARGS>       Extra raw xTB arguments appended last\n      --orca-bin <COMMAND>    ORCA executable used by --backend orca [default: orca]\n      --orca-keywords <TEXT>  ORCA simple input keywords [default: B97-3c Opt XYZFILE]\n      --orca-blocks <TEXT>    Extra ORCA input blocks inserted before coordinates\n      --orca-pal <N>          Write %pal nprocs N end in generated ORCA input\n      --orca-input-name <PATH> Generated ORCA input filename [default: orca.inp]\n      --gaussian-bin <COMMAND> Gaussian executable used by --backend gaussian [default: g16]\n      --gaussian-route <TEXT> Gaussian route section; leading # is optional\n      --gaussian-input-name <PATH> Generated Gaussian input filename [default: gaussian.gjf]\n      --gaussian-title <TEXT> Gaussian title section\n      --gaussian-link0 <TEXT> Extra raw Gaussian Link 0 lines\n      --gaussian-extra-section <TEXT> Extra Gaussian sections after coordinates\n      --gaussian-mem <SIZE>   Write %Mem=SIZE\n      --gaussian-nprocshared <N> Write %NProcShared=N\n      --gaussian-chk <PATH>   Write %Chk=PATH [default: gaussian.chk]\n      --gaussian-no-chk       Do not write a %Chk line\n      --mopac-bin <COMMAND>   MOPAC executable used by --backend mopac [default: mopac]\n      --mopac-keywords <TEXT> MOPAC keyword line [default: PM7]\n      --mopac-input-name <PATH> Generated MOPAC input filename [default: mopac.mop]\n      --mopac-title <TEXT>    MOPAC first comment line\n      --mopac-extra-lines <TEXT> Extra MOPAC lines appended after coordinates\n      --charge <N>            Override per-frame charge\n      --multiplicity <N>      Override per-frame multiplicity\n      --uhf <N>               Override unpaired electron count\n      --result-xyz <PATH>     XYZ file produced by each frame command [default: input.xyz]\n      --workdir <PATH>        Work root [default: .sayukiclus/run-<timestamp>]\n      --first <N>             Only process the first N frames\n      --frames <LIST>         Only process 1-based frames/ranges, e.g. 1,5,9-12\n      --append                Append successful results to existing output XYZ\n      --jobs <N>              Number of local frame jobs to run concurrently [default: 1]\n      --scheduler <NAME>      Frame executor: local, slurm, pbs [default: local]\n      --scheduler-submit      Submit generated Slurm/PBS script with sbatch/qsub\n      --scheduler-collect     Collect finished Slurm/PBS frame directories into output XYZ\n      --scheduler-array-throttle <N>  Max running Slurm/PBS array tasks\n      --scheduler-queue <NAME> Scheduler partition/queue\n      --scheduler-account <NAME> Scheduler account/project\n      --scheduler-time <TIME> Scheduler walltime, e.g. 02:00:00\n      --scheduler-mem <SIZE>  Memory per task, e.g. 8G\n      --scheduler-cpus-per-task <N> CPUs per array task; defaults from backend parallelism\n      --scheduler-nodes <N>   Nodes requested per task\n      --scheduler-prelude <TEXT> Shell prelude inserted before worker execution\n      --scheduler-job-name <NAME> Scheduler job name\n      --scheduler-bin <COMMAND> sayukiclus binary used inside array tasks\n      --resume                Reuse successful frame directories in --workdir\n      --energy-regex <REGEX>  Regex with capture group extracting energy from run.log\n      --energy-unit <UNIT>    Captured energy unit: hartree, kcal/mol, kj/mol, ev [default: hartree]\n  -q, --quiet                 Suppress status output\n\nCOMMAND PLACEHOLDERS:\n  {{input}} {{output}} {{index}} {{frame}} {{workdir}} {{charge}} {{multiplicity}} {{mult}} {{uhf}}"
    );
    println!(
        "\nASE BRIDGE OPTIONS:\n      --backend ase\n      --ase-python <COMMAND>  Python command used to run the bridge [default: python3]\n      --ase-script <PATH>     User ASE bridge script copied into each frame directory\n      --ase-result <PATH>     Result XYZ written by the bridge [default: ase.xyz]\n      --ase-energy-regex <REGEX> Regex extracting energy from run.log [default: ASE_ENERGY=...]\n      --ase-energy-unit <UNIT> Captured ASE energy unit [default: ev]"
    );
    println!(
        "\nMAPLE PRESET OPTIONS:\n      --backend maple\n      --maple-bin <COMMAND>   MAPLE executable [default: maple]\n      --maple-input-name <PATH> Generated MAPLE input filename [default: maple.inp]\n      --maple-model <NAME>    MAPLE model header [default: ani2x]\n      --maple-task <TASK>     MAPLE task: sp, opt, freq [default: opt]\n      --maple-device <DEVICE> Optional MAPLE device header, e.g. cpu or gpu0\n      --maple-opt-method <M>  Optimization method, e.g. lbfgs\n      --maple-opt-level <L>   Optimization convergence level, e.g. medium or tight\n      --maple-opt-max-iter <N> Optimization max_iter parameter\n      --maple-args <ARGS>     Extra raw MAPLE CLI arguments appended after input"
    );
    println!(
        "\nOPEN BABEL PRESET OPTIONS:\n      --backend openbabel|obabel\n      --obabel-bin <COMMAND>  Open Babel executable [default: obabel]\n      --obabel-gen3d          Pass --gen3d\n      --obabel-add-hydrogens  Pass -h\n      --obabel-delete-hydrogens Pass -d\n      --obabel-minimize       Pass --minimize\n      --obabel-ff <NAME>      Force field, e.g. MMFF94 or UFF\n      --obabel-steps <N>      Minimization steps\n      --obabel-crit <VALUE>   Minimization convergence criterion\n      --obabel-sd             Use steepest descent minimization\n      --obabel-newton         Use Newton2Num minimization\n      --obabel-log            Print minimization log\n      --obabel-args <ARGS>    Extra raw Open Babel arguments appended last"
    );
}

fn print_sample_help() {
    println!(
        "USAGE:\n  sayukiclus sample [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n  -i, --input <PATH>          Input XYZ [default: input.xyz]\n  -o, --output <PATH>         Output sampled XYZ [default: sampled.xyz]\n      --engine <NAME>         Sampling engine: crest, ase-md [default: crest]\n      --sample-stride <N>     Keep every Nth collected sample frame [default: 1]\n      --crest-bin <COMMAND>   CREST executable or shell command prefix [default: crest]\n      --crest-input <PATH>    CREST 3 TOML input copied into the sample workdir\n      --crest-cinp <PATH>     CREST xTB constraint input copied into the sample workdir\n      --crest-fix-atoms <LIST>       Generate $fix atoms block in CREST --cinp\n      --crest-constrain-atoms <LIST> Generate $constrain atoms block in CREST --cinp\n      --crest-force-constant <F>     Force constant for generated $constrain block\n      --crest-wall <auto|BOHR>       Generate spherical $wall potential in CREST --cinp\n      --crest-wall-atoms <LIST|all>  Atom selection for generated $wall [default: all]\n      --crest-wall-potential <NAME>  Wall potential [default: logfermi]\n      --crest-cma             Add $cma block for origin-centered wall setup\n      --crest-runtype <TYPE>  CREST runtype: v3, v4, nci, entropy, screen, mdopt\n      --crest-args <ARGS>     Extra raw CREST arguments appended last\n      --ase-python <COMMAND>  Python/shell command used by --engine ase-md [default: python3]\n      --ase-script <PATH>     User ASE sampling script copied into the sample workdir\n      --ase-output <PATH>     ASE script output inside workdir [default: ase_sampled.xyz]\n      --ase-args <ARGS>       Extra raw arguments appended after the ASE sample script\n      --ase-temperature <K>   ASE-MD sampling temperature metadata/env\n      --ase-timestep <FS>     ASE-MD timestep metadata/env\n      --ase-friction <VALUE>  ASE-MD friction metadata/env\n      --ase-model <TEXT>      ASE-MD model label metadata/env\n      --ase-seed <N>          ASE-MD random seed metadata/env\n      --ase-device <TEXT>     ASE-MD device label metadata/env\n      --threads <N>           Threads passed to the sampling engine\n      --charge <N>            Molecular charge passed to the sampling engine\n      --uhf <N>               Unpaired electron count passed to the sampling engine\n      --collect <MODE>        Collect: conformers, rotamers, both [default: conformers]\n      --conformers-output <PATH>  Write collected conformers separately\n      --rotamers-output <PATH>    Write collected rotamers separately\n      --workdir <PATH>        Work root [default: .sayukiclus/sample-<timestamp>]\n      --dry-run               Print the planned sampling command without running it\n      --resume                Reuse existing collected sample output in --workdir\n      --keepdir               Pass --keepdir to CREST\n  -q, --quiet                 Suppress status output"
    );
}

fn print_workflow_help() {
    println!(
        "USAGE:\n  sayukiclus workflow [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n      --source <NAME>         Workflow source: run, sample, thermo, isostat [default: run]\n  -i, --input <PATH>          Source input XYZ [default: traj.xyz for run, input.xyz for sample, outputs/isomers.orca-freq.xyz for thermo, isomers.xyz for isostat]\n  -o, --output <PATH>         Output clustered XYZ [default: cluster.xyz]\n      --report <PATH>         Write a CREGEN-like isostat text report\n      --isomers-output <PATH> Intermediate run or thermo XYZ [default: isomers.xyz or outputs/isomers.free-energy.xyz]\n      --sample-output <PATH>  Intermediate sampled XYZ [default: sampled.xyz]\n      --dry-run               Print planned source/isostat command without running it\n      --workdir <PATH>        Source work root [default: .sayukiclus/run-*, sample-*, or orca-freq]\n      --resume                Reuse completed source work where supported\n      --charge <N>            Override source charge\n      --uhf <N>               Override source unpaired electron count\n\nRUN SOURCE OPTIONS:\n      --command <COMMAND>     Shell command run in each frame directory\n      --backend <NAME>        Backend preset: generic, xtb, orca, gaussian, mopac, ase, maple, openbabel [default: generic]\n      --xtb-*                 xTB preset options accepted by run\n      --orca-*                ORCA preset options accepted by run\n      --gaussian-*            Gaussian preset options accepted by run\n      --mopac-*               MOPAC preset options accepted by run\n      --ase-*                 ASE bridge options accepted by run\n      --maple-*               MAPLE preset options accepted by run\n      --multiplicity <N>      Override per-frame multiplicity\n      --result-xyz <PATH>     XYZ file produced by each frame command [default: input.xyz]\n      --first <N>             Only process the first N frames\n      --frames <LIST>         Only process 1-based frames/ranges, e.g. 1,5,9-12\n      --append                Append successful run results to existing isomers output\n      --jobs <N>              Number of frame jobs to run concurrently [default: 1]\n      --energy-regex <REGEX>  Regex with capture group extracting energy from run.log\n      --energy-unit <UNIT>    Captured energy unit: hartree, kcal/mol, kj/mol, ev\n\nSAMPLE SOURCE OPTIONS:\n      --engine <NAME>         Sampling engine: crest, ase-md [default: crest]\n      --sample-stride <N>     Keep every Nth collected sample frame [default: 1]\n      --crest-bin <COMMAND>   CREST executable or shell command prefix [default: crest]\n      --crest-input <PATH>    CREST 3 TOML input copied into the sample workdir\n      --crest-cinp <PATH>     CREST xTB constraint input copied into the sample workdir\n      --crest-fix-atoms <LIST>       Generate $fix atoms block in CREST --cinp\n      --crest-constrain-atoms <LIST> Generate $constrain atoms block in CREST --cinp\n      --crest-force-constant <F>     Force constant for generated $constrain block\n      --crest-wall <auto|BOHR>       Generate spherical $wall potential in CREST --cinp\n      --crest-wall-atoms <LIST|all>  Atom selection for generated $wall [default: all]\n      --crest-wall-potential <NAME>  Wall potential [default: logfermi]\n      --crest-cma             Add $cma block for origin-centered wall setup\n      --crest-runtype <TYPE>  CREST runtype: v3, v4, nci, entropy, screen, mdopt\n      --crest-args <ARGS>     Extra raw arguments appended last\n      --ase-python <COMMAND>  Python/shell command used by --engine ase-md [default: python3]\n      --ase-script <PATH>     User ASE sampling script copied into the sample workdir\n      --ase-output <PATH>     ASE script output inside workdir [default: ase_sampled.xyz]\n      --ase-args <ARGS>       Extra raw arguments appended after the ASE sample script\n      --ase-temperature <K>   ASE-MD sampling temperature metadata/env\n      --ase-timestep <FS>     ASE-MD timestep metadata/env\n      --ase-friction <VALUE>  ASE-MD friction metadata/env\n      --ase-model <TEXT>      ASE-MD model label metadata/env\n      --ase-seed <N>          ASE-MD random seed metadata/env\n      --ase-device <TEXT>     ASE-MD device label metadata/env\n      --threads <N>           Threads passed to the sampling engine\n      --collect <MODE>        Collect: conformers, rotamers, both [default: conformers]\n      --conformers-output <PATH>  Write collected conformers separately\n      --rotamers-output <PATH>    Write collected rotamers separately\n      --keepdir               Pass --keepdir to CREST\n\nTHERMO SOURCE OPTIONS:\n      --thermo-engine <NAME>  Thermo parser: orca, gaussian [default: orca]\n      --thermo-model <NAME>   Thermochemistry model: rrho, qrrho [default: rrho]\n      --standard-state <NAME> Standard state: gas, molar [default: gas]\n      --concentration <M>     Molar standard concentration for molar state [default: 1.0]\n      --thermo-output <PATH>  XYZ with thermochemistry labels [default: outputs/isomers.free-energy.xyz]\n      --log-pattern <TEXT>    Frequency log path pattern with {{index}} or {{index:06}}\n      --pressure <ATM>        Ideal-gas pressure in atm [default: 1.0]\n      --freq-scale <VALUE>    Harmonic frequency scale factor [default: 1.0]\n      --freq-floor <CM-1>     Raise positive frequencies below this value [default: 0]\n      --qrrho-cutoff <CM-1>   qRRHO interpolation cutoff [default: 100]\n      --qrrho-alpha <VALUE>   qRRHO damping exponent [default: 4]\n      --symmetry <N>          Rotational symmetry number [default: 1]\n\nISOSTAT OPTIONS:\n      --mode <MODE>           Isostat mode: fast, cregen [default: fast]\n      --geom-thresh <VALUE>   Geometry threshold in Angstrom [default: 0.1]\n      --energy-thresh <VALUE> Energy threshold in kcal/mol [default: 0.25]\n      --energy-window <VALUE> Keep frames within kcal/mol from the minimum energy\n      --rmsd-thresh <VALUE>   Best-fit RMSD threshold in Angstrom\n      --subrmsd-atoms <LIST>  Use 1-based atoms/ranges for geometry and RMSD comparison\n      --pca                   Add PCA coordinates to summary/report\n      --pca-components <N>    Number of PCA components to report [default: 2]\n      --pca-exclude-atoms <LIST>  Exclude 1-based atoms/ranges from PCA setup\n      --dihedral-pca <LIST>   Add explicit 1-based dihedral sin/cos PCA to report\n      --kmeans <N>            Group dihedral PCA coordinates into N report groups\n      --rot-thresh <VALUE>    Relative rotational-constant threshold\n      --boltzmann-thresh <F>  Minimum Boltzmann weight fraction to keep\n      --topology-check <MODE> Topology mode: off, filter [default: off]\n      --topology-scale <VALUE> Bond cutoff scale for topology checks [default: 1.25]\n      --topology-reference <PATH> Reference XYZ for topology filtering\n  -T <VALUE>                  Boltzmann/isostat temperature in K [default: 298.15]\n  -q, --quiet                 Suppress status output\n\nRUN COMMAND PLACEHOLDERS:\n  {{input}} {{output}} {{index}} {{frame}} {{workdir}} {{charge}} {{multiplicity}} {{mult}} {{uhf}}"
    );
    println!(
        "\nRUN SCHEDULER OPTIONS:\n      --scheduler <NAME>      Run source executor: local, slurm, pbs [default: local]\n      --scheduler-submit      Submit generated Slurm/PBS script with sbatch/qsub\n      --scheduler-collect     Collect finished Slurm/PBS frame directories before isostat\n      --scheduler-array-throttle <N>  Max running Slurm/PBS array tasks\n      --scheduler-queue <NAME> Scheduler partition/queue\n      --scheduler-account <NAME> Scheduler account/project\n      --scheduler-time <TIME> Scheduler walltime\n      --scheduler-mem <SIZE>  Memory per task\n      --scheduler-cpus-per-task <N> CPUs per array task; defaults from backend parallelism\n      --scheduler-prelude <TEXT> Shell prelude inserted before worker execution\n      --scheduler-bin <COMMAND> sayukiclus binary used inside array tasks"
    );
    println!(
        "\nTHERMO SCALE OPTIONS:\n      --freq-scale <VALUE>    Set ZPE, heat, entropy, and CV scales together\n      --zpe-scale <VALUE>     ZPE scale factor; aliases: --sclZPE, --scl-zpe\n      --heat-scale <VALUE>    U/H heating scale factor; aliases: --sclheat, --scl-heat\n      --entropy-scale <VALUE> Entropy scale factor; aliases: --sclS, --scl-s\n      --cv-scale <VALUE>      Reserved CV scale factor; aliases: --sclCV, --scl-cv"
    );
}

fn print_inspect_help() {
    println!(
        "USAGE:\n  sayukiclus inspect [PATH] [OPTIONS]\n\nOPTIONS:\n  -w, --workdir <PATH>        Run root or .sayukiclus directory [default: .sayukiclus]\n      --failed                Show only failed frame jobs\n  -h, --help                  Show this help"
    );
}

fn print_doctor_help() {
    println!(
        "USAGE:\n  sayukiclus doctor [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n      --project [PATH]        Check a project index [default: sayuki.project.toml]\n      --crest                 Also check CREST availability\n      --ase                   Also check ASE Python/script/import availability\n      --maple                 Also check MAPLE executable availability\n      --strict                Exit non-zero if any check fails\n      --no-plan               Skip config/input planning checks\n      --source <NAME>         Workflow source used for planning: run, sample, thermo, or isostat\n      --engine <NAME>         Sample engine used with --source sample: crest or ase-md\n      --backend <NAME>        Backend preset used for planning checks\n      --xtb-bin <COMMAND>     xTB executable used by --backend xtb\n      --orca-bin <COMMAND>    ORCA executable used by --backend orca\n      --gaussian-bin <COMMAND> Gaussian executable used by --backend gaussian\n      --mopac-bin <COMMAND>   MOPAC executable used by --backend mopac\n      --ase-python <COMMAND>  Python command used by ASE run/sample checks\n      --ase-script <PATH>     ASE bridge or sample script used by planning checks\n      --maple-bin <COMMAND>   MAPLE executable used by --backend maple\n      --obabel-bin <COMMAND>  Open Babel executable used by --backend openbabel\n      --input <PATH>          Input XYZ used for planning checks\n      --workdir <PATH>        Work root used for planning checks\n      --first <N>             Only plan the first N frames\n      --frames <LIST>         Only plan selected 1-based frames/ranges\n  -h, --help                  Show this help\n\nDoctor also accepts run/backend/sample/workflow options for environment checks."
    );
}

fn print_init_help() {
    println!(
        "USAGE:\n  sayukiclus init [TEMPLATE] [OPTIONS]\n\nOPTIONS:\n      --template <NAME>       Template: xtb, crest, ase [default: xtb]\n  -o, --output <PATH>         Output config path [default: sayuki.toml]\n      --force                 Overwrite an existing output file\n      --print                 Print template to stdout instead of writing a file\n  -h, --help                  Show this help\n\nEXAMPLES:\n  sayukiclus init --template xtb\n  sayukiclus init crest -o crest.toml\n  sayukiclus init ase --print"
    );
}

fn print_project_help() {
    println!(
        "USAGE:\n  sayukiclus project <SUBCOMMAND> [OPTIONS]\n\nSUBCOMMANDS:\n  init [TEMPLATE]          Write a project directory with stage configs and native backend templates\n\nINIT OPTIONS:\n      --template <NAME>    Project template: lab-gaussian-orca, lab-quick [default: lab-gaussian-orca]\n  -o, --output <DIR>       Output project directory [default: template-specific]\n      --force              Overwrite existing generated files\n      --print              Print sayuki.project.toml to stdout instead of writing files\n  -h, --help               Show this help\n\nEXAMPLES:\n  sayukiclus project init lab-gaussian-orca -o dopamine-job\n  sayukiclus project init lab-quick -o quick-job\n  sayukiclus project init --print"
    );
}

fn print_stage_help() {
    println!(
        "USAGE:\n  sayukiclus stage <SUBCOMMAND> [STAGE] [OPTIONS]\n\nSUBCOMMANDS:\n  list                    List stages from sayuki.project.toml\n  plan <STAGE>            Alias for dry-run\n  dry-run <STAGE>         Dry-run the stage using its configured command\n  run <STAGE>             Run the stage\n  submit <STAGE>          Submit a workflow scheduler stage\n  collect <STAGE>         Collect a workflow scheduler stage\n  failed <STAGE>          Show failed frame jobs for a workflow run stage\n  retry <STAGE> --failed  Rerun failed frame jobs with append/resume\n\nBUILT-IN CHAINS:\n  final                   Run gaussian-thermo -> combine-free-energy -> final-isostat\n  standard-free-energy    Alias for final\n\nOPTIONS:\n  -p, --project <PATH>    Project file [default: sayuki.project.toml]\n      --failed            Required by retry; selects failed frames from the stage workdir\n  -h, --help              Show this help\n\nEXAMPLES:\n  sayukiclus stage list\n  sayukiclus stage dry-run crest\n  sayukiclus stage submit gaussian-optfreq\n  sayukiclus stage failed gaussian-optfreq\n  sayukiclus stage retry gaussian-optfreq --failed\n  sayukiclus stage collect gaussian-optfreq\n  sayukiclus stage run final"
    );
}

fn print_recipe_help() {
    println!(
        "USAGE:\n  sayukiclus recipe <SUBCOMMAND> [OPTIONS]\n\nSUBCOMMANDS:\n  list                    List available recipes\n  write <NAME>            Write a recipe task file\n\nWRITE OPTIONS:\n  -o, --output <PATH>     Output config path [default: <recipe>.toml]\n      --force             Overwrite an existing output file\n      --print             Print recipe to stdout instead of writing a file\n  -h, --help              Show this help\n\nEXAMPLES:\n  sayukiclus recipe list\n  sayukiclus recipe write xtb-preopt\n  sayukiclus recipe write crest-sample\n  sayukiclus recipe write orca-opt\n  sayukiclus recipe write orca-sp\n  sayukiclus recipe write orca-freq\n  sayukiclus recipe write gaussian-optfreq\n  sayukiclus recipe write orca-final-sp\n  sayukiclus recipe write final-free-energy\n  sayukiclus recipe write standard-free-energy\n  sayukiclus recipe write xtb-preopt -o xtb.toml\n  sayukiclus recipe write xtb-preopt --print"
    );
}

fn print_script_help() {
    println!(
        "USAGE:\n  sayukiclus script <SUBCOMMAND> [OPTIONS]\n\nSUBCOMMANDS:\n  write                   Write a Linux/POSIX workflow wrapper script\n\nWRITE OPTIONS:\n      --config <PATH>     Task file used by the wrapper [default: sayuki.toml]\n  -o, --output <PATH>     Output script path [default: run-sayuki.sh]\n      --force             Overwrite an existing output file\n      --print             Print script to stdout instead of writing a file\n      --no-doctor         Do not include a strict doctor preflight in the script\n  -h, --help              Show this help\n\nEXAMPLES:\n  sayukiclus script write --config sayuki.toml --output run-sayuki.sh\n  sayukiclus script write --config xtb-preopt.toml -o run-xtb.sh\n  SAYUKICLUS_SKIP_DOCTOR=1 ./run-sayuki.sh --dry-run"
    );
}

fn print_generate_help() {
    println!(
        "USAGE:\n  sayukiclus generate <SUBCOMMAND> [OPTIONS]\n\nSUBCOMMANDS:\n  gentor                  Generate torsion conformers from explicit or auto-detected torsions\n  genmer                  Assemble cluster/multimer seeds from fragment XYZ files\n\nEXAMPLES:\n  sayukiclus generate gentor -i input.xyz -o traj.xyz --torsion 1-2-3-4 --count 24 --seed 1\n  sayukiclus generate gentor -i input.xyz -o traj.xyz --auto-torsions --report gentor.txt\n  sayukiclus generate genmer --fragment water.xyz --copies 6 -o traj.xyz --count 24 --seed 1"
    );
}

fn print_gentor_help() {
    println!(
        "USAGE:\n  sayukiclus generate gentor [OPTIONS]\n\nOPTIONS:\n      --config <PATH>             Load [generate]/[gentor] config before CLI overrides\n  -i, --input <PATH>              Input single-frame XYZ [default: input.xyz]\n  -o, --output <PATH>             Output multi-frame XYZ [default: traj.xyz]\n      --torsion <A-B-C-D>         1-based torsion; repeat or pass comma-separated entries\n      --auto-torsions             Detect simple non-ring rotatable bonds from the input geometry\n      --auto-include-bonds <A-B>  Keep only these 1-based central bonds from auto torsion detection\n      --auto-exclude-bonds <A-B>  Drop these 1-based central bonds from auto torsion detection\n      --auto-include-patterns <E-F> Keep auto torsions matching element patterns such as C-N or C-*\n      --auto-exclude-patterns <E-F> Drop auto torsions matching element patterns such as C-N or C-*\n      --auto-include-atoms <LIST> Keep auto torsions whose central bond touches these atoms\n      --auto-exclude-atoms <LIST> Drop auto torsions whose central bond touches these atoms\n      --rotor-mode <MODE>         Auto torsion mode: simple or chemical [default: simple]\n      --count <N>                 Number of accepted frames to write [default: 24]\n      --seed <N>                  Deterministic random seed [default: 1]\n      --angle-step <DEG>          Torsion grid step; must divide 360 [default: 60]\n      --collision-min-distance <A> Reject nonbonded contacts below this distance [default: 0.75]\n      --dedup-thresh <A>          Reject distance-fingerprint duplicates within this RMS threshold\n      --max-attempts <N>          Maximum random attempts [default: count * 100]\n      --report <PATH>             Write a generator report\n      --dry-run                   Validate and plan without writing output\n  -q, --quiet                     Suppress summary output\n  -h, --help                      Show this help"
    );
}

fn print_genmer_help() {
    println!(
        "{}",
        concat!(
            "USAGE:\n",
            "  sayukiclus generate genmer [OPTIONS]\n\n",
            "OPTIONS:\n",
            "      --config <PATH>             Load [generate]/[genmer] config before CLI overrides\n",
            "      --fragment <PATH>           Fragment single-frame XYZ; repeat for multiple fragment types\n",
            "      --copies <N>                Copies of the most recent --fragment [default: 1]\n",
            "      --fixed-fragment <N>        Keep one 1-based fragment type fixed in its input coordinates\n",
            "      --fixed-fragments <I,J>     Keep multiple 1-based fragment types fixed; each must have one copy\n",
            "      --placement-center <X,Y,Z>  Center random cube/shell placement on explicit coordinates\n",
            "  -o, --output <PATH>             Output multi-frame XYZ [default: traj.xyz]\n",
            "      --count <N>                 Number of accepted assemblies to write [default: 24]\n",
            "      --seed <N>                  Deterministic random seed [default: 1]\n",
            "      --box-size <A>              Random placement cube side length in Angstrom [default: 8.0]\n",
            "      --min-radius <A>            Place fragment centroids at least this far from the placement center\n",
            "      --max-radius <A>            Place fragment centroids at most this far from the placement center\n",
            "      --host-guest-min-distance <A> Require each guest copy to stay at least this far from the fixed host(s)\n",
            "      --host-guest-max-distance <A> Require each guest copy to come within this distance of the fixed host(s)\n",
            "      --host-guest-distance-window <A-B> Allow each guest copy in any repeated host distance window\n",
            "      --host-guest-centroid-min-distance <A> Require each guest centroid to stay at least this far from the fixed host centroid(s)\n",
            "      --host-guest-centroid-max-distance <A> Require each guest centroid to come within this distance of the fixed host centroid(s)\n",
            "      --host-guest-centroid-window <A-B> Allow each guest centroid in any repeated host centroid window\n",
            "      --host-guest-center <X,Y,Z> Add an explicit host/guest centroid region center; repeat for multiple centers\n",
            "      --host-guest-region <X,Y,Z:A-B> Add a center-specific guest centroid distance region\n",
            "      --host-guest-region-label <I:LABEL> Treat same-label explicit regions as equivalent in symmetry dedup\n",
            "      --host-guest-region-requirement <KEY=N> Require at least N selected guests in a region/site key\n",
            "      --host-guest-axis <X,Y,Z> Axis vector for host/guest projection and radial filters\n",
            "      --host-guest-axis-min-projection <A> Minimum signed guest projection along --host-guest-axis\n",
            "      --host-guest-axis-max-projection <A> Maximum signed guest projection along --host-guest-axis\n",
            "      --host-guest-axis-max-radius <A> Maximum guest centroid distance from --host-guest-axis\n",
            "      --host-guest-plane-normal <X,Y,Z> Plane normal for host/guest side filtering\n",
            "      --host-guest-plane-side <SIDE> Keep positive or negative side of --host-guest-plane-normal\n",
            "      --host-guest-hosts <I,J>    Only selected fixed fragment types count as host(s)\n",
            "      --host-guest-guests <I,J>   Only selected non-fixed fragment types are constrained as guests\n",
            "      --pair-min-distance <I-J:A> Require each fragment-type pair instance to stay at least A apart\n",
            "      --pair-max-distance <I-J:A> Require each fragment-type pair instance to come within A\n",
            "      --pair-centroid-min-distance <I-J:A> Require each fragment-type pair centroid to stay at least A apart\n",
            "      --pair-centroid-max-distance <I-J:A> Require each fragment-type pair centroid to come within A\n",
            "      --pair-distance-window <I-J:A-B> Allow each pair instance in any repeated nearest-distance window\n",
            "      --pair-centroid-window <I-J:A-B> Allow each pair centroid in any repeated centroid-distance window\n",
            "      --min-distance <A>          Reject inter-fragment contacts below this distance [default: 1.2]\n",
            "      --dedup-thresh <A>          Reject distance-fingerprint duplicate assemblies within this RMS threshold\n",
            "      --dedup-mode <MODE>         Dedup fingerprint mode: distance, fragment, centroid, or symmetry [default: distance]\n",
            "      --fragment-label <I:LABEL> Treat same-label fragment types as equivalent in fragment/centroid/symmetry dedup\n",
            "      --acceptance-quota <KEY=N> Limit accepted frames for all, fragment:<I|LABEL>, or region:<I|LABEL>\n",
            "      --allow-partial             Write accepted genmer frames when max attempts are exhausted\n",
            "      --max-attempts <N>          Maximum random attempts [default: count * 100]\n",
            "      --report <PATH>             Write an assembly report\n",
            "      --dry-run                   Validate and plan without writing output\n",
            "  -q, --quiet                     Suppress summary output\n",
            "  -h, --help                      Show this help",
        )
    );
}

fn print_run_worker_help() {
    println!(
        "USAGE:\n  sayukiclus run-worker --frame-dir <PATH>\n\nInternal scheduler worker. Generated Slurm/PBS scripts call this command for one prepared frame directory."
    );
}

fn parse_value(args: &[String], index: &mut usize, name: &str) -> Result<String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| SayukiError::new(format!("{} requires a value", name)))
}

fn config_path_arg(args: &[String]) -> Result<Option<PathBuf>> {
    let mut index = 0usize;
    while index < args.len() {
        if args[index] == "--config" {
            index += 1;
            let value = args
                .get(index)
                .cloned()
                .ok_or_else(|| SayukiError::new("--config requires a value"))?;
            return Ok(Some(PathBuf::from(value)));
        }
        index += 1;
    }
    Ok(None)
}

fn load_config_arg(args: &[String]) -> Result<Option<SayukiConfig>> {
    config_path_arg(args)?.map(SayukiConfig::load).transpose()
}

fn parse_f64(raw: &str, name: &str) -> Result<f64> {
    raw.parse::<f64>()
        .map_err(|_| SayukiError::new(format!("{} expects a number, got {}", name, raw)))
}

fn parse_usize(raw: &str, name: &str) -> Result<usize> {
    raw.parse::<usize>()
        .map_err(|_| SayukiError::new(format!("{} expects an integer, got {}", name, raw)))
}

fn parse_u64(raw: &str, name: &str) -> Result<u64> {
    raw.parse::<u64>()
        .map_err(|_| SayukiError::new(format!("{} expects an integer, got {}", name, raw)))
}

fn parse_i32(raw: &str, name: &str) -> Result<i32> {
    raw.parse::<i32>()
        .map_err(|_| SayukiError::new(format!("{} expects an integer, got {}", name, raw)))
}

fn parse_backend(raw: &str) -> Result<RunBackend> {
    RunBackend::parse_name(raw).map_err(|_| {
        SayukiError::new(format!(
            "--backend expects generic, xtb, orca, gaussian, mopac, ase, maple, or openbabel, got {}",
            raw
        ))
    })
}

fn parse_rotor_mode(raw: &str) -> Result<RotorMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "simple" | "legacy" | "loose" => Ok(RotorMode::Simple),
        "chemical" | "chem" | "strict" => Ok(RotorMode::Chemical),
        other => Err(SayukiError::new(format!(
            "--rotor-mode expects simple or chemical, got {}",
            other
        ))),
    }
}

fn parse_energy_unit(raw: &str) -> Result<EnergyUnit> {
    EnergyUnit::parse_label(raw).map_err(|_| {
        SayukiError::new(format!(
            "--energy-unit expects hartree, kcal/mol, kj/mol, or ev, got {}",
            raw
        ))
    })
}

fn parse_topology_mode(raw: &str) -> Result<TopologyMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "false" | "no" => Ok(TopologyMode::Off),
        "filter" | "on" | "true" | "yes" => Ok(TopologyMode::Filter),
        other => Err(SayukiError::new(format!(
            "--topology-check expects off or filter, got {}",
            other
        ))),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WorkflowSource {
    Run,
    Sample,
    Isostat,
    Thermo,
}

impl WorkflowSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Sample => "sample",
            Self::Isostat => "isostat",
            Self::Thermo => "thermo",
        }
    }
}

struct WorkflowArgs {
    source: WorkflowSource,
    run_options: RunOptions,
    sample_options: SampleOptions,
    isostat_input: PathBuf,
    thermo_options: ThermoOptions,
    cluster_output: PathBuf,
    report_output: Option<PathBuf>,
    iso_options: IsostatOptions,
    dry_run: bool,
    quiet: bool,
}

fn parse_workflow_source(raw: &str) -> Result<WorkflowSource> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "run" | "runner" | "frames" | "frame" => Ok(WorkflowSource::Run),
        "sample" | "sampling" | "crest" => Ok(WorkflowSource::Sample),
        "isostat" | "cluster" | "sort" | "postprocess" | "post-process" => {
            Ok(WorkflowSource::Isostat)
        }
        "thermo" | "shermo" | "free-energy" | "freeenergy" => Ok(WorkflowSource::Thermo),
        other => Err(SayukiError::new(format!(
            "--source expects run, sample, isostat, or thermo, got {}",
            other
        ))),
    }
}

fn split_energy_keys(raw: &str) -> Vec<String> {
    raw.replace(',', " ")
        .split_whitespace()
        .map(|item| item.to_string())
        .collect()
}

fn parse_isostat_args(
    args: &[String],
) -> Result<(
    PathBuf,
    PathBuf,
    Option<PathBuf>,
    IsostatOptions,
    bool,
    bool,
)> {
    let mut input = PathBuf::from("isomers.xyz");
    let mut output = PathBuf::from("cluster.xyz");
    let mut report_output = None;
    let mut options = IsostatOptions::default();
    if let Some(config) = load_config_arg(args)? {
        if let Some(value) = config.isostat_input()? {
            input = value;
        }
        if let Some(value) = config.isostat_output()? {
            output = value;
        }
        if let Some(value) = config.isostat_report_output()? {
            report_output = Some(value);
        }
        config.apply_isostat(&mut options)?;
    }
    let mut quiet = false;
    let mut dry_run = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_isostat_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => input = PathBuf::from(parse_value(args, &mut index, "--input")?),
            "-o" | "--output" => output = PathBuf::from(parse_value(args, &mut index, "--output")?),
            "--report" | "--report-output" => {
                report_output = Some(PathBuf::from(parse_value(args, &mut index, "--report")?))
            }
            "--dry-run" => dry_run = true,
            "--mode" => {
                options.mode = parse_isostat_mode(&parse_value(args, &mut index, "--mode")?)?
            }
            "--geom-thresh" => {
                options.geom_threshold = parse_f64(
                    &parse_value(args, &mut index, "--geom-thresh")?,
                    "--geom-thresh",
                )?
            }
            "--energy-thresh" => {
                options.energy_threshold_kcal = parse_f64(
                    &parse_value(args, &mut index, "--energy-thresh")?,
                    "--energy-thresh",
                )?
            }
            "--energy-window" | "--ewin" => {
                options.energy_window_kcal = Some(parse_f64(
                    &parse_value(args, &mut index, "--energy-window")?,
                    "--energy-window",
                )?)
            }
            "--rmsd-thresh" | "--rmsd-threshold" | "--rmsd" => {
                options.rmsd_threshold_angstrom = Some(parse_f64(
                    &parse_value(args, &mut index, "--rmsd-thresh")?,
                    "--rmsd-thresh",
                )?)
            }
            "--subrmsd-atoms" | "--subrmsd" => {
                options.subrmsd_atoms = Some(parse_atom_selection(&parse_value(
                    args,
                    &mut index,
                    "--subrmsd-atoms",
                )?)?)
            }
            "--pca" | "--cluster-analysis" => options.pca = true,
            "--pca-components" | "--pccap" | "--pc-cap" => {
                options.pca_components = parse_usize(
                    &parse_value(args, &mut index, "--pca-components")?,
                    "--pca-components",
                )?
            }
            "--pca-exclude-atoms" | "--pcaex" | "--pca-exclude" => {
                options.pca_exclude_atoms = Some(parse_atom_exclusion(&parse_value(
                    args,
                    &mut index,
                    "--pca-exclude-atoms",
                )?)?)
            }
            "--dihedral-pca" | "--dihedral-pca-dihedrals" | "--dihedrals" => {
                options.dihedral_pca = Some(parse_dihedral_selection(&parse_value(
                    args,
                    &mut index,
                    "--dihedral-pca",
                )?)?)
            }
            "--kmeans" | "--k-means" | "--dihedral-kmeans" | "--dihedral-k-means" => {
                options.dihedral_kmeans = Some(parse_usize(
                    &parse_value(args, &mut index, "--kmeans")?,
                    "--kmeans",
                )?)
            }
            "--rot-thresh" | "--rot-threshold" | "--bthr" => {
                options.rotational_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--rot-thresh")?,
                    "--rot-thresh",
                )?)
            }
            "--boltzmann-thresh" | "--boltzmann-threshold" | "--min-weight" => {
                options.boltzmann_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--boltzmann-thresh")?,
                    "--boltzmann-thresh",
                )?)
            }
            "--topology-check" | "--topology" => {
                options.topology_mode =
                    parse_topology_mode(&parse_value(args, &mut index, "--topology-check")?)?
            }
            "--topology-scale" | "--bond-scale" => {
                options.topology_scale = parse_f64(
                    &parse_value(args, &mut index, "--topology-scale")?,
                    "--topology-scale",
                )?
            }
            "--topology-reference" | "--reference" | "--origin" => {
                options.topology_reference_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--topology-reference",
                )?));
                if options.topology_mode == TopologyMode::Off {
                    options.topology_mode = TopologyMode::Filter;
                }
            }
            "-T" | "--temperature" => {
                options.temperature = parse_f64(&parse_value(args, &mut index, "-T")?, "-T")?
            }
            "--top" => {
                options.top = Some(parse_usize(
                    &parse_value(args, &mut index, "--top")?,
                    "--top",
                )?)
            }
            "--energy-key" => {
                let keys = split_energy_keys(&parse_value(args, &mut index, "--energy-key")?);
                if !keys.is_empty() {
                    options.energy_keys = Some(keys);
                }
            }
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown isostat option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((input, output, report_output, options, quiet, dry_run))
}

fn parse_run_args(args: &[String]) -> Result<(RunOptions, bool)> {
    let mut options = RunOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_run(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_run_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--dry-run" => options.dry_run = true,
            "--command" => options.command_template = parse_value(args, &mut index, "--command")?,
            "--backend" => {
                options.backend = parse_backend(&parse_value(args, &mut index, "--backend")?)?
            }
            "--xtb-bin" => options.xtb_bin = parse_value(args, &mut index, "--xtb-bin")?,
            "--xtb-gfn" => options.xtb_gfn = Some(parse_value(args, &mut index, "--xtb-gfn")?),
            "--xtb-opt-level" | "--xtb-opt" => {
                options.xtb_opt_level = Some(parse_value(args, &mut index, "--xtb-opt-level")?)
            }
            "--xtb-acc" => options.xtb_acc = Some(parse_value(args, &mut index, "--xtb-acc")?),
            "--xtb-etemp" => {
                options.xtb_etemp = Some(parse_value(args, &mut index, "--xtb-etemp")?)
            }
            "--xtb-cycles" => {
                options.xtb_cycles = Some(parse_usize(
                    &parse_value(args, &mut index, "--xtb-cycles")?,
                    "--xtb-cycles",
                )?)
            }
            "--xtb-parallel" => {
                options.xtb_parallel = Some(parse_usize(
                    &parse_value(args, &mut index, "--xtb-parallel")?,
                    "--xtb-parallel",
                )?)
            }
            "--xtb-solvent" => {
                options.xtb_solvent = Some(parse_value(args, &mut index, "--xtb-solvent")?)
            }
            "--xtb-solvent-model" => {
                options.xtb_solvent_model =
                    Some(parse_value(args, &mut index, "--xtb-solvent-model")?)
            }
            "--xtb-solvent-reference" => {
                options.xtb_solvent_reference =
                    Some(parse_value(args, &mut index, "--xtb-solvent-reference")?)
            }
            "--xtb-input" => {
                options.xtb_input =
                    Some(PathBuf::from(parse_value(args, &mut index, "--xtb-input")?))
            }
            "--xtb-namespace" => {
                options.xtb_namespace = Some(parse_value(args, &mut index, "--xtb-namespace")?)
            }
            "--xtb-strict" => options.xtb_strict = true,
            "--xtb-copy-input" => options.xtb_copy_input = true,
            "--xtb-no-restart" => options.xtb_no_restart = true,
            "--xtb-args" => options.xtb_args = parse_value(args, &mut index, "--xtb-args")?,
            "--orca-bin" => options.orca_bin = parse_value(args, &mut index, "--orca-bin")?,
            "--orca-keywords" | "--orca-simple-input" => {
                options.orca_keywords = parse_value(args, &mut index, "--orca-keywords")?
            }
            "--orca-blocks" => {
                options.orca_blocks = parse_value(args, &mut index, "--orca-blocks")?
            }
            "--orca-pal" => {
                options.orca_pal = Some(parse_usize(
                    &parse_value(args, &mut index, "--orca-pal")?,
                    "--orca-pal",
                )?)
            }
            "--orca-input-name" | "--orca-input-file" => {
                options.orca_input = parse_value(args, &mut index, "--orca-input-name")?
            }
            "--gaussian-bin" => {
                options.gaussian_bin = parse_value(args, &mut index, "--gaussian-bin")?
            }
            "--gaussian-route" | "--gaussian-keywords" => {
                options.gaussian_route = parse_value(args, &mut index, "--gaussian-route")?
            }
            "--gaussian-input-name" | "--gaussian-input-file" => {
                options.gaussian_input = parse_value(args, &mut index, "--gaussian-input-name")?
            }
            "--gaussian-title" => {
                options.gaussian_title = parse_value(args, &mut index, "--gaussian-title")?
            }
            "--gaussian-link0" => {
                options.gaussian_link0 = parse_value(args, &mut index, "--gaussian-link0")?
            }
            "--gaussian-extra-section" | "--gaussian-extra-sections" => {
                options.gaussian_extra_sections =
                    parse_value(args, &mut index, "--gaussian-extra-section")?
            }
            "--gaussian-mem" => {
                options.gaussian_mem = Some(parse_value(args, &mut index, "--gaussian-mem")?)
            }
            "--gaussian-nprocshared" | "--gaussian-nproc" | "--gaussian-parallel" => {
                options.gaussian_nprocshared = Some(parse_usize(
                    &parse_value(args, &mut index, "--gaussian-nprocshared")?,
                    "--gaussian-nprocshared",
                )?)
            }
            "--gaussian-chk" => {
                options.gaussian_chk = Some(parse_value(args, &mut index, "--gaussian-chk")?)
            }
            "--gaussian-no-chk" => options.gaussian_chk = None,
            "--mopac-bin" => options.mopac_bin = parse_value(args, &mut index, "--mopac-bin")?,
            "--mopac-keywords" => {
                options.mopac_keywords = parse_value(args, &mut index, "--mopac-keywords")?
            }
            "--mopac-input-name" | "--mopac-input-file" => {
                options.mopac_input = parse_value(args, &mut index, "--mopac-input-name")?
            }
            "--mopac-title" => {
                options.mopac_title = parse_value(args, &mut index, "--mopac-title")?
            }
            "--mopac-extra-lines" | "--mopac-extra-section" => {
                options.mopac_extra_lines = parse_value(args, &mut index, "--mopac-extra-lines")?
            }
            "--ase-python" | "--ase-python-bin" => {
                options.ase_python = parse_value(args, &mut index, "--ase-python")?
            }
            "--ase-script" | "--ase-runner" | "--ase-bridge" => {
                options.ase_script = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--ase-script",
                )?))
            }
            "--ase-result" | "--ase-result-xyz" => {
                options.ase_result = parse_value(args, &mut index, "--ase-result")?
            }
            "--ase-energy-regex" => {
                options.ase_energy_regex =
                    Some(parse_value(args, &mut index, "--ase-energy-regex")?)
            }
            "--ase-energy-unit" => {
                options.ase_energy_unit = Some(parse_energy_unit(&parse_value(
                    args,
                    &mut index,
                    "--ase-energy-unit",
                )?)?);
            }
            "--maple-bin" => options.maple_bin = parse_value(args, &mut index, "--maple-bin")?,
            "--maple-setup" => {
                options.maple_setup = parse_value(args, &mut index, "--maple-setup")?
            }
            "--maple-input-name" | "--maple-input-file" => {
                options.maple_input = parse_value(args, &mut index, "--maple-input-name")?
            }
            "--maple-model" => {
                options.maple_model = parse_value(args, &mut index, "--maple-model")?
            }
            "--maple-task" => options.maple_task = parse_value(args, &mut index, "--maple-task")?,
            "--maple-device" => {
                options.maple_device = Some(parse_value(args, &mut index, "--maple-device")?)
            }
            "--maple-opt-method" | "--maple-method" => {
                options.maple_opt_method =
                    Some(parse_value(args, &mut index, "--maple-opt-method")?)
            }
            "--maple-opt-level" | "--maple-level" => {
                options.maple_opt_level = Some(parse_value(args, &mut index, "--maple-opt-level")?)
            }
            "--maple-opt-max-iter" | "--maple-max-iter" | "--maple-cycles" => {
                options.maple_opt_max_iter = Some(parse_usize(
                    &parse_value(args, &mut index, "--maple-opt-max-iter")?,
                    "--maple-opt-max-iter",
                )?)
            }
            "--maple-args" => options.maple_args = parse_value(args, &mut index, "--maple-args")?,
            "--obabel-bin" | "--openbabel-bin" => {
                options.openbabel_bin = parse_value(args, &mut index, "--obabel-bin")?
            }
            "--obabel-gen3d" | "--openbabel-gen3d" => options.openbabel_gen3d = true,
            "--obabel-add-hydrogens" | "--openbabel-add-hydrogens" => {
                options.openbabel_add_hydrogens = true
            }
            "--obabel-delete-hydrogens" | "--openbabel-delete-hydrogens" => {
                options.openbabel_delete_hydrogens = true
            }
            "--obabel-minimize" | "--openbabel-minimize" => options.openbabel_minimize = true,
            "--obabel-ff" | "--obabel-forcefield" | "--openbabel-ff" => {
                options.openbabel_forcefield = Some(parse_value(args, &mut index, "--obabel-ff")?)
            }
            "--obabel-steps" | "--openbabel-steps" => {
                options.openbabel_steps = Some(parse_usize(
                    &parse_value(args, &mut index, "--obabel-steps")?,
                    "--obabel-steps",
                )?)
            }
            "--obabel-crit" | "--openbabel-crit" => {
                options.openbabel_crit = Some(parse_value(args, &mut index, "--obabel-crit")?)
            }
            "--obabel-sd" | "--openbabel-sd" => options.openbabel_sd = true,
            "--obabel-newton" | "--openbabel-newton" => options.openbabel_newton = true,
            "--obabel-log" | "--openbabel-log" => options.openbabel_log = true,
            "--obabel-args" | "--openbabel-args" => {
                options.openbabel_args = parse_value(args, &mut index, "--obabel-args")?
            }
            "--charge" => {
                options.charge = Some(parse_i32(
                    &parse_value(args, &mut index, "--charge")?,
                    "--charge",
                )?)
            }
            "--multiplicity" | "--mult" => {
                options.multiplicity = Some(parse_i32(
                    &parse_value(args, &mut index, "--multiplicity")?,
                    "--multiplicity",
                )?)
            }
            "--uhf" => {
                options.uhf = Some(parse_i32(
                    &parse_value(args, &mut index, "--uhf")?,
                    "--uhf",
                )?)
            }
            "--result-xyz" => options.result_xyz = parse_value(args, &mut index, "--result-xyz")?,
            "--workdir" => {
                options.work_root = Some(PathBuf::from(parse_value(args, &mut index, "--workdir")?))
            }
            "--first" => {
                options.first = Some(parse_usize(
                    &parse_value(args, &mut index, "--first")?,
                    "--first",
                )?);
                options.frame_indices = None;
            }
            "--frames" => {
                options.frame_indices = Some(parse_frame_list(&parse_value(
                    args, &mut index, "--frames",
                )?)?);
                options.first = None;
            }
            "--append" => options.append = true,
            "--jobs" => {
                options.jobs = parse_usize(&parse_value(args, &mut index, "--jobs")?, "--jobs")?
            }
            "--scheduler" => {
                options.scheduler =
                    parse_run_scheduler(&parse_value(args, &mut index, "--scheduler")?)?
            }
            "--scheduler-submit" => options.scheduler_submit = true,
            "--scheduler-collect" => options.scheduler_collect = true,
            "--scheduler-array-throttle" | "--array-throttle" => {
                options.scheduler_array_throttle = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-array-throttle")?,
                    "--scheduler-array-throttle",
                )?)
            }
            "--scheduler-queue" | "--scheduler-partition" => {
                options.scheduler_queue = Some(parse_value(args, &mut index, "--scheduler-queue")?)
            }
            "--scheduler-account" => {
                options.scheduler_account =
                    Some(parse_value(args, &mut index, "--scheduler-account")?)
            }
            "--scheduler-time" => {
                options.scheduler_time = Some(parse_value(args, &mut index, "--scheduler-time")?)
            }
            "--scheduler-mem" => {
                options.scheduler_mem = Some(parse_value(args, &mut index, "--scheduler-mem")?)
            }
            "--scheduler-cpus-per-task" | "--cpus-per-task" => {
                options.scheduler_cpus_per_task = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-cpus-per-task")?,
                    "--scheduler-cpus-per-task",
                )?)
            }
            "--scheduler-nodes" => {
                options.scheduler_nodes = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-nodes")?,
                    "--scheduler-nodes",
                )?)
            }
            "--scheduler-prelude" => {
                options.scheduler_prelude = parse_value(args, &mut index, "--scheduler-prelude")?
            }
            "--scheduler-job-name" => {
                options.scheduler_job_name =
                    Some(parse_value(args, &mut index, "--scheduler-job-name")?)
            }
            "--scheduler-bin" => {
                options.scheduler_bin = Some(parse_value(args, &mut index, "--scheduler-bin")?)
            }
            "--resume" => options.resume = true,
            "--energy-regex" => {
                options.energy_regex = Some(parse_value(args, &mut index, "--energy-regex")?)
            }
            "--energy-unit" => {
                options.energy_unit =
                    parse_energy_unit(&parse_value(args, &mut index, "--energy-unit")?)?;
                options.energy_unit_explicit = true;
            }
            "-q" | "--quiet" => quiet = true,
            other => return Err(SayukiError::new(format!("unknown run option: {}", other))),
        }
        index += 1;
    }
    Ok((options, quiet))
}

fn parse_sample_args(args: &[String]) -> Result<(SampleOptions, bool)> {
    let mut options = SampleOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_sample(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_sample_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--engine" => {
                options.engine = parse_sample_engine(&parse_value(args, &mut index, "--engine")?)?
            }
            "--crest-bin" => options.crest_bin = parse_value(args, &mut index, "--crest-bin")?,
            "--crest-input" => {
                options.crest_input = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--crest-input",
                )?))
            }
            "--crest-cinp" => {
                options.crest_cinp = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--crest-cinp",
                )?))
            }
            "--crest-fix-atoms" => {
                options.crest_fix_atoms = Some(parse_value(args, &mut index, "--crest-fix-atoms")?)
            }
            "--crest-constrain-atoms" => {
                options.crest_constrain_atoms =
                    Some(parse_value(args, &mut index, "--crest-constrain-atoms")?)
            }
            "--crest-force-constant" | "--crest-constraint-force-constant" => {
                options.crest_constraint_force_constant = Some(parse_f64(
                    &parse_value(args, &mut index, "--crest-force-constant")?,
                    "--crest-force-constant",
                )?)
            }
            "--crest-wall" | "--crest-wall-sphere" => {
                options.crest_wall = Some(parse_value(args, &mut index, "--crest-wall")?)
            }
            "--crest-wall-atoms" => {
                options.crest_wall_atoms =
                    Some(parse_value(args, &mut index, "--crest-wall-atoms")?)
            }
            "--crest-wall-potential" => {
                options.crest_wall_potential =
                    parse_value(args, &mut index, "--crest-wall-potential")?
            }
            "--crest-cma" => options.crest_cma = true,
            "--crest-runtype" => {
                options.crest_runtype = Some(parse_crest_runtype(&parse_value(
                    args,
                    &mut index,
                    "--crest-runtype",
                )?)?)
            }
            "--crest-args" => options.crest_args = parse_value(args, &mut index, "--crest-args")?,
            "--ase-python" | "--ase-python-bin" => {
                options.ase_python = parse_value(args, &mut index, "--ase-python")?
            }
            "--ase-script" | "--ase-runner" | "--ase-bridge" => {
                options.ase_script = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--ase-script",
                )?))
            }
            "--ase-output" | "--ase-sample-output" | "--ase-sampled-output" => {
                options.ase_sample_output = parse_value(args, &mut index, "--ase-output")?
            }
            "--ase-args" => options.ase_args = parse_value(args, &mut index, "--ase-args")?,
            "--ase-temperature" | "--ase-temperature-k" => {
                options.ase_temperature_kelvin = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-temperature")?,
                    "--ase-temperature",
                )?)
            }
            "--ase-timestep" | "--ase-timestep-fs" => {
                options.ase_timestep_fs = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-timestep")?,
                    "--ase-timestep",
                )?)
            }
            "--ase-friction" => {
                options.ase_friction = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-friction")?,
                    "--ase-friction",
                )?)
            }
            "--ase-model" => {
                options.ase_model = Some(parse_value(args, &mut index, "--ase-model")?)
            }
            "--ase-seed" => {
                options.ase_seed = Some(parse_u64(
                    &parse_value(args, &mut index, "--ase-seed")?,
                    "--ase-seed",
                )?)
            }
            "--ase-device" => {
                options.ase_device = Some(parse_value(args, &mut index, "--ase-device")?)
            }
            "--sample-stride" | "--trajectory-stride" | "--stride" => {
                options.sample_stride = parse_usize(
                    &parse_value(args, &mut index, "--sample-stride")?,
                    "--sample-stride",
                )?
            }
            "--threads" | "-T" => {
                options.threads = Some(parse_usize(
                    &parse_value(args, &mut index, "--threads")?,
                    "--threads",
                )?)
            }
            "--charge" => {
                options.charge = Some(parse_i32(
                    &parse_value(args, &mut index, "--charge")?,
                    "--charge",
                )?)
            }
            "--uhf" => {
                options.uhf = Some(parse_i32(
                    &parse_value(args, &mut index, "--uhf")?,
                    "--uhf",
                )?)
            }
            "--collect" => {
                options.collect =
                    parse_sample_collect(&parse_value(args, &mut index, "--collect")?)?
            }
            "--conformers-output" => {
                options.conformers_output_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--conformers-output",
                )?))
            }
            "--rotamers-output" => {
                options.rotamers_output_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--rotamers-output",
                )?))
            }
            "--workdir" => {
                options.work_root = Some(PathBuf::from(parse_value(args, &mut index, "--workdir")?))
            }
            "--dry-run" => options.dry_run = true,
            "--resume" => options.resume = true,
            "--keepdir" => options.keepdir = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown sample option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((options, quiet))
}

fn parse_workflow_args(args: &[String]) -> Result<WorkflowArgs> {
    let mut source = WorkflowSource::Run;
    let mut run_options = RunOptions::default();
    let mut sample_options = SampleOptions::default();
    let mut isostat_input = PathBuf::from("isomers.xyz");
    let mut thermo_options = ThermoOptions::default();
    let mut cluster_output = PathBuf::from("cluster.xyz");
    let mut report_output = None;
    let mut iso_options = IsostatOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_run(&mut run_options)?;
        config.apply_sample(&mut sample_options)?;
        config.apply_isostat(&mut iso_options)?;
        config.apply_thermo(&mut thermo_options)?;
        if let Some(value) = config.workflow_source()? {
            source = parse_workflow_source(&value)?;
        }
        if let Some(value) = config.isostat_input()? {
            isostat_input = value;
        }
        if let Some(value) = config.isostat_output()? {
            cluster_output = value;
        }
        if let Some(value) = config.isostat_report_output()? {
            report_output = Some(value);
        }
        if let Some(value) = config.workflow_output()? {
            cluster_output = value;
        }
        if let Some(value) = config.workflow_report_output()? {
            report_output = Some(value);
        }
        if let Some(value) = config.workflow_isomers_output()? {
            if source == WorkflowSource::Isostat {
                isostat_input = value;
            } else if source == WorkflowSource::Thermo {
                thermo_options.output_path = value;
            } else {
                run_options.output_path = value;
            }
        }
        if let Some(value) = config.workflow_sample_output()? {
            sample_options.output_path = value;
        }
    }
    let mut quiet = false;
    let mut input_override = None;
    let mut workdir_override = None;
    let mut isomers_output_override = None;
    let mut sample_output_override = None;
    let mut dry_run_override = None;
    let mut isostat_dry_run = false;
    let mut resume_override = None;
    let mut charge_override = None;
    let mut uhf_override = None;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_workflow_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "--source" => {
                source = parse_workflow_source(&parse_value(args, &mut index, "--source")?)?
            }
            "-i" | "--input" => {
                input_override = Some(PathBuf::from(parse_value(args, &mut index, "--input")?))
            }
            "-o" | "--output" => {
                cluster_output = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--report" | "--report-output" => {
                report_output = Some(PathBuf::from(parse_value(args, &mut index, "--report")?))
            }
            "--isomers-output" => {
                isomers_output_override = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--isomers-output",
                )?))
            }
            "--sample-output" => {
                sample_output_override = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--sample-output",
                )?))
            }
            "--thermo-engine" | "--thermo-program" => {
                thermo_options.engine =
                    parse_thermo_engine(&parse_value(args, &mut index, "--thermo-engine")?)?
            }
            "--thermo-model" | "--model" | "--low-freq-model" => {
                thermo_options.model =
                    parse_thermo_model(&parse_value(args, &mut index, "--thermo-model")?)?
            }
            "--standard-state" | "--thermo-standard-state" => {
                let (standard_state, concentration) = parse_thermo_standard_state_setting(
                    &parse_value(args, &mut index, "--standard-state")?,
                )?;
                thermo_options.standard_state = standard_state;
                if let Some(concentration) = concentration {
                    thermo_options.concentration_molar = concentration;
                }
            }
            "--concentration" | "--concentration-molar" | "--standard-concentration" => {
                thermo_options.concentration_molar = parse_f64(
                    &parse_value(args, &mut index, "--concentration")?,
                    "--concentration",
                )?;
                thermo_options.standard_state = ThermoStandardState::Molar;
            }
            "--thermo-output" | "--free-energy-output" => {
                thermo_options.output_path =
                    PathBuf::from(parse_value(args, &mut index, "--thermo-output")?)
            }
            "--log-pattern" => {
                thermo_options.log_pattern = Some(parse_value(args, &mut index, "--log-pattern")?)
            }
            "--dry-run" => dry_run_override = Some(true),
            "--command" => {
                run_options.command_template = parse_value(args, &mut index, "--command")?
            }
            "--backend" => {
                run_options.backend = parse_backend(&parse_value(args, &mut index, "--backend")?)?
            }
            "--xtb-bin" => run_options.xtb_bin = parse_value(args, &mut index, "--xtb-bin")?,
            "--xtb-gfn" => run_options.xtb_gfn = Some(parse_value(args, &mut index, "--xtb-gfn")?),
            "--xtb-opt-level" | "--xtb-opt" => {
                run_options.xtb_opt_level = Some(parse_value(args, &mut index, "--xtb-opt-level")?)
            }
            "--xtb-acc" => run_options.xtb_acc = Some(parse_value(args, &mut index, "--xtb-acc")?),
            "--xtb-etemp" => {
                run_options.xtb_etemp = Some(parse_value(args, &mut index, "--xtb-etemp")?)
            }
            "--xtb-cycles" => {
                run_options.xtb_cycles = Some(parse_usize(
                    &parse_value(args, &mut index, "--xtb-cycles")?,
                    "--xtb-cycles",
                )?)
            }
            "--xtb-parallel" => {
                run_options.xtb_parallel = Some(parse_usize(
                    &parse_value(args, &mut index, "--xtb-parallel")?,
                    "--xtb-parallel",
                )?)
            }
            "--xtb-solvent" => {
                run_options.xtb_solvent = Some(parse_value(args, &mut index, "--xtb-solvent")?)
            }
            "--xtb-solvent-model" => {
                run_options.xtb_solvent_model =
                    Some(parse_value(args, &mut index, "--xtb-solvent-model")?)
            }
            "--xtb-solvent-reference" => {
                run_options.xtb_solvent_reference =
                    Some(parse_value(args, &mut index, "--xtb-solvent-reference")?)
            }
            "--xtb-input" => {
                run_options.xtb_input =
                    Some(PathBuf::from(parse_value(args, &mut index, "--xtb-input")?))
            }
            "--xtb-namespace" => {
                run_options.xtb_namespace = Some(parse_value(args, &mut index, "--xtb-namespace")?)
            }
            "--xtb-strict" => run_options.xtb_strict = true,
            "--xtb-copy-input" => run_options.xtb_copy_input = true,
            "--xtb-no-restart" => run_options.xtb_no_restart = true,
            "--xtb-args" => run_options.xtb_args = parse_value(args, &mut index, "--xtb-args")?,
            "--orca-bin" => run_options.orca_bin = parse_value(args, &mut index, "--orca-bin")?,
            "--orca-keywords" | "--orca-simple-input" => {
                run_options.orca_keywords = parse_value(args, &mut index, "--orca-keywords")?
            }
            "--orca-blocks" => {
                run_options.orca_blocks = parse_value(args, &mut index, "--orca-blocks")?
            }
            "--orca-pal" => {
                run_options.orca_pal = Some(parse_usize(
                    &parse_value(args, &mut index, "--orca-pal")?,
                    "--orca-pal",
                )?)
            }
            "--orca-input-name" | "--orca-input-file" => {
                run_options.orca_input = parse_value(args, &mut index, "--orca-input-name")?
            }
            "--gaussian-bin" => {
                run_options.gaussian_bin = parse_value(args, &mut index, "--gaussian-bin")?
            }
            "--gaussian-route" | "--gaussian-keywords" => {
                run_options.gaussian_route = parse_value(args, &mut index, "--gaussian-route")?
            }
            "--gaussian-input-name" | "--gaussian-input-file" => {
                run_options.gaussian_input = parse_value(args, &mut index, "--gaussian-input-name")?
            }
            "--gaussian-title" => {
                run_options.gaussian_title = parse_value(args, &mut index, "--gaussian-title")?
            }
            "--gaussian-link0" => {
                run_options.gaussian_link0 = parse_value(args, &mut index, "--gaussian-link0")?
            }
            "--gaussian-extra-section" | "--gaussian-extra-sections" => {
                run_options.gaussian_extra_sections =
                    parse_value(args, &mut index, "--gaussian-extra-section")?
            }
            "--gaussian-mem" => {
                run_options.gaussian_mem = Some(parse_value(args, &mut index, "--gaussian-mem")?)
            }
            "--gaussian-nprocshared" | "--gaussian-nproc" | "--gaussian-parallel" => {
                run_options.gaussian_nprocshared = Some(parse_usize(
                    &parse_value(args, &mut index, "--gaussian-nprocshared")?,
                    "--gaussian-nprocshared",
                )?)
            }
            "--gaussian-chk" => {
                run_options.gaussian_chk = Some(parse_value(args, &mut index, "--gaussian-chk")?)
            }
            "--gaussian-no-chk" => run_options.gaussian_chk = None,
            "--mopac-bin" => run_options.mopac_bin = parse_value(args, &mut index, "--mopac-bin")?,
            "--mopac-keywords" => {
                run_options.mopac_keywords = parse_value(args, &mut index, "--mopac-keywords")?
            }
            "--mopac-input-name" | "--mopac-input-file" => {
                run_options.mopac_input = parse_value(args, &mut index, "--mopac-input-name")?
            }
            "--mopac-title" => {
                run_options.mopac_title = parse_value(args, &mut index, "--mopac-title")?
            }
            "--mopac-extra-lines" | "--mopac-extra-section" => {
                run_options.mopac_extra_lines =
                    parse_value(args, &mut index, "--mopac-extra-lines")?
            }
            "--ase-python" | "--ase-python-bin" => {
                let value = parse_value(args, &mut index, "--ase-python")?;
                run_options.ase_python = value.clone();
                sample_options.ase_python = value;
            }
            "--ase-script" | "--ase-runner" | "--ase-bridge" => {
                let value = PathBuf::from(parse_value(args, &mut index, "--ase-script")?);
                run_options.ase_script = Some(value.clone());
                sample_options.ase_script = Some(value);
            }
            "--ase-result" | "--ase-result-xyz" => {
                run_options.ase_result = parse_value(args, &mut index, "--ase-result")?
            }
            "--ase-output" | "--ase-sample-output" | "--ase-sampled-output" => {
                sample_options.ase_sample_output = parse_value(args, &mut index, "--ase-output")?
            }
            "--ase-args" => sample_options.ase_args = parse_value(args, &mut index, "--ase-args")?,
            "--ase-temperature" | "--ase-temperature-k" => {
                sample_options.ase_temperature_kelvin = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-temperature")?,
                    "--ase-temperature",
                )?)
            }
            "--ase-timestep" | "--ase-timestep-fs" => {
                sample_options.ase_timestep_fs = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-timestep")?,
                    "--ase-timestep",
                )?)
            }
            "--ase-friction" => {
                sample_options.ase_friction = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-friction")?,
                    "--ase-friction",
                )?)
            }
            "--ase-model" => {
                sample_options.ase_model = Some(parse_value(args, &mut index, "--ase-model")?)
            }
            "--ase-seed" => {
                sample_options.ase_seed = Some(parse_u64(
                    &parse_value(args, &mut index, "--ase-seed")?,
                    "--ase-seed",
                )?)
            }
            "--ase-device" => {
                sample_options.ase_device = Some(parse_value(args, &mut index, "--ase-device")?)
            }
            "--ase-energy-regex" => {
                run_options.ase_energy_regex =
                    Some(parse_value(args, &mut index, "--ase-energy-regex")?)
            }
            "--ase-energy-unit" => {
                run_options.ase_energy_unit = Some(parse_energy_unit(&parse_value(
                    args,
                    &mut index,
                    "--ase-energy-unit",
                )?)?);
            }
            "--maple-bin" => run_options.maple_bin = parse_value(args, &mut index, "--maple-bin")?,
            "--maple-setup" => {
                run_options.maple_setup = parse_value(args, &mut index, "--maple-setup")?
            }
            "--maple-input-name" | "--maple-input-file" => {
                run_options.maple_input = parse_value(args, &mut index, "--maple-input-name")?
            }
            "--maple-model" => {
                run_options.maple_model = parse_value(args, &mut index, "--maple-model")?
            }
            "--maple-task" => {
                run_options.maple_task = parse_value(args, &mut index, "--maple-task")?
            }
            "--maple-device" => {
                run_options.maple_device = Some(parse_value(args, &mut index, "--maple-device")?)
            }
            "--maple-opt-method" | "--maple-method" => {
                run_options.maple_opt_method =
                    Some(parse_value(args, &mut index, "--maple-opt-method")?)
            }
            "--maple-opt-level" | "--maple-level" => {
                run_options.maple_opt_level =
                    Some(parse_value(args, &mut index, "--maple-opt-level")?)
            }
            "--maple-opt-max-iter" | "--maple-max-iter" | "--maple-cycles" => {
                run_options.maple_opt_max_iter = Some(parse_usize(
                    &parse_value(args, &mut index, "--maple-opt-max-iter")?,
                    "--maple-opt-max-iter",
                )?)
            }
            "--maple-args" => {
                run_options.maple_args = parse_value(args, &mut index, "--maple-args")?
            }
            "--obabel-bin" | "--openbabel-bin" => {
                run_options.openbabel_bin = parse_value(args, &mut index, "--obabel-bin")?
            }
            "--obabel-gen3d" | "--openbabel-gen3d" => run_options.openbabel_gen3d = true,
            "--obabel-add-hydrogens" | "--openbabel-add-hydrogens" => {
                run_options.openbabel_add_hydrogens = true
            }
            "--obabel-delete-hydrogens" | "--openbabel-delete-hydrogens" => {
                run_options.openbabel_delete_hydrogens = true
            }
            "--obabel-minimize" | "--openbabel-minimize" => run_options.openbabel_minimize = true,
            "--obabel-ff" | "--obabel-forcefield" | "--openbabel-ff" => {
                run_options.openbabel_forcefield =
                    Some(parse_value(args, &mut index, "--obabel-ff")?)
            }
            "--obabel-steps" | "--openbabel-steps" => {
                run_options.openbabel_steps = Some(parse_usize(
                    &parse_value(args, &mut index, "--obabel-steps")?,
                    "--obabel-steps",
                )?)
            }
            "--obabel-crit" | "--openbabel-crit" => {
                run_options.openbabel_crit = Some(parse_value(args, &mut index, "--obabel-crit")?)
            }
            "--obabel-sd" | "--openbabel-sd" => run_options.openbabel_sd = true,
            "--obabel-newton" | "--openbabel-newton" => run_options.openbabel_newton = true,
            "--obabel-log" | "--openbabel-log" => run_options.openbabel_log = true,
            "--obabel-args" | "--openbabel-args" => {
                run_options.openbabel_args = parse_value(args, &mut index, "--obabel-args")?
            }
            "--charge" => {
                charge_override = Some(parse_i32(
                    &parse_value(args, &mut index, "--charge")?,
                    "--charge",
                )?)
            }
            "--multiplicity" | "--mult" => {
                run_options.multiplicity = Some(parse_i32(
                    &parse_value(args, &mut index, "--multiplicity")?,
                    "--multiplicity",
                )?)
            }
            "--uhf" => {
                uhf_override = Some(parse_i32(
                    &parse_value(args, &mut index, "--uhf")?,
                    "--uhf",
                )?)
            }
            "--result-xyz" => {
                run_options.result_xyz = parse_value(args, &mut index, "--result-xyz")?
            }
            "--workdir" => {
                workdir_override = Some(PathBuf::from(parse_value(args, &mut index, "--workdir")?))
            }
            "--first" => {
                run_options.first = Some(parse_usize(
                    &parse_value(args, &mut index, "--first")?,
                    "--first",
                )?);
                run_options.frame_indices = None;
            }
            "--frames" => {
                run_options.frame_indices = Some(parse_frame_list(&parse_value(
                    args, &mut index, "--frames",
                )?)?);
                run_options.first = None;
            }
            "--append" => run_options.append = true,
            "--jobs" => {
                run_options.jobs = parse_usize(&parse_value(args, &mut index, "--jobs")?, "--jobs")?
            }
            "--scheduler" => {
                run_options.scheduler =
                    parse_run_scheduler(&parse_value(args, &mut index, "--scheduler")?)?
            }
            "--scheduler-submit" => run_options.scheduler_submit = true,
            "--scheduler-collect" => run_options.scheduler_collect = true,
            "--scheduler-array-throttle" | "--array-throttle" => {
                run_options.scheduler_array_throttle = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-array-throttle")?,
                    "--scheduler-array-throttle",
                )?)
            }
            "--scheduler-queue" | "--scheduler-partition" => {
                run_options.scheduler_queue =
                    Some(parse_value(args, &mut index, "--scheduler-queue")?)
            }
            "--scheduler-account" => {
                run_options.scheduler_account =
                    Some(parse_value(args, &mut index, "--scheduler-account")?)
            }
            "--scheduler-time" => {
                run_options.scheduler_time =
                    Some(parse_value(args, &mut index, "--scheduler-time")?)
            }
            "--scheduler-mem" => {
                run_options.scheduler_mem = Some(parse_value(args, &mut index, "--scheduler-mem")?)
            }
            "--scheduler-cpus-per-task" | "--cpus-per-task" => {
                run_options.scheduler_cpus_per_task = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-cpus-per-task")?,
                    "--scheduler-cpus-per-task",
                )?)
            }
            "--scheduler-nodes" => {
                run_options.scheduler_nodes = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-nodes")?,
                    "--scheduler-nodes",
                )?)
            }
            "--scheduler-prelude" => {
                run_options.scheduler_prelude =
                    parse_value(args, &mut index, "--scheduler-prelude")?
            }
            "--scheduler-job-name" => {
                run_options.scheduler_job_name =
                    Some(parse_value(args, &mut index, "--scheduler-job-name")?)
            }
            "--scheduler-bin" => {
                run_options.scheduler_bin = Some(parse_value(args, &mut index, "--scheduler-bin")?)
            }
            "--resume" => resume_override = Some(true),
            "--energy-regex" => {
                run_options.energy_regex = Some(parse_value(args, &mut index, "--energy-regex")?)
            }
            "--energy-unit" => {
                run_options.energy_unit =
                    parse_energy_unit(&parse_value(args, &mut index, "--energy-unit")?)?;
                run_options.energy_unit_explicit = true;
            }
            "--engine" => {
                sample_options.engine =
                    parse_sample_engine(&parse_value(args, &mut index, "--engine")?)?
            }
            "--sample-stride" | "--trajectory-stride" | "--stride" => {
                sample_options.sample_stride = parse_usize(
                    &parse_value(args, &mut index, "--sample-stride")?,
                    "--sample-stride",
                )?
            }
            "--crest-bin" => {
                sample_options.crest_bin = parse_value(args, &mut index, "--crest-bin")?
            }
            "--crest-input" => {
                sample_options.crest_input = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--crest-input",
                )?))
            }
            "--crest-cinp" => {
                sample_options.crest_cinp = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--crest-cinp",
                )?))
            }
            "--crest-fix-atoms" => {
                sample_options.crest_fix_atoms =
                    Some(parse_value(args, &mut index, "--crest-fix-atoms")?)
            }
            "--crest-constrain-atoms" => {
                sample_options.crest_constrain_atoms =
                    Some(parse_value(args, &mut index, "--crest-constrain-atoms")?)
            }
            "--crest-force-constant" | "--crest-constraint-force-constant" => {
                sample_options.crest_constraint_force_constant = Some(parse_f64(
                    &parse_value(args, &mut index, "--crest-force-constant")?,
                    "--crest-force-constant",
                )?)
            }
            "--crest-wall" | "--crest-wall-sphere" => {
                sample_options.crest_wall = Some(parse_value(args, &mut index, "--crest-wall")?)
            }
            "--crest-wall-atoms" => {
                sample_options.crest_wall_atoms =
                    Some(parse_value(args, &mut index, "--crest-wall-atoms")?)
            }
            "--crest-wall-potential" => {
                sample_options.crest_wall_potential =
                    parse_value(args, &mut index, "--crest-wall-potential")?
            }
            "--crest-cma" => sample_options.crest_cma = true,
            "--crest-runtype" => {
                sample_options.crest_runtype = Some(parse_crest_runtype(&parse_value(
                    args,
                    &mut index,
                    "--crest-runtype",
                )?)?)
            }
            "--crest-args" => {
                sample_options.crest_args = parse_value(args, &mut index, "--crest-args")?
            }
            "--threads" => {
                sample_options.threads = Some(parse_usize(
                    &parse_value(args, &mut index, "--threads")?,
                    "--threads",
                )?)
            }
            "--collect" => {
                sample_options.collect =
                    parse_sample_collect(&parse_value(args, &mut index, "--collect")?)?
            }
            "--conformers-output" => {
                sample_options.conformers_output_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--conformers-output",
                )?))
            }
            "--rotamers-output" => {
                sample_options.rotamers_output_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--rotamers-output",
                )?))
            }
            "--keepdir" => sample_options.keepdir = true,
            "--mode" => {
                iso_options.mode = parse_isostat_mode(&parse_value(args, &mut index, "--mode")?)?
            }
            "--geom-thresh" => {
                iso_options.geom_threshold = parse_f64(
                    &parse_value(args, &mut index, "--geom-thresh")?,
                    "--geom-thresh",
                )?
            }
            "--energy-thresh" => {
                iso_options.energy_threshold_kcal = parse_f64(
                    &parse_value(args, &mut index, "--energy-thresh")?,
                    "--energy-thresh",
                )?
            }
            "--energy-window" | "--ewin" => {
                iso_options.energy_window_kcal = Some(parse_f64(
                    &parse_value(args, &mut index, "--energy-window")?,
                    "--energy-window",
                )?)
            }
            "--rmsd-thresh" | "--rmsd-threshold" | "--rmsd" => {
                iso_options.rmsd_threshold_angstrom = Some(parse_f64(
                    &parse_value(args, &mut index, "--rmsd-thresh")?,
                    "--rmsd-thresh",
                )?)
            }
            "--subrmsd-atoms" | "--subrmsd" => {
                iso_options.subrmsd_atoms = Some(parse_atom_selection(&parse_value(
                    args,
                    &mut index,
                    "--subrmsd-atoms",
                )?)?)
            }
            "--pca" | "--cluster-analysis" => iso_options.pca = true,
            "--pca-components" | "--pccap" | "--pc-cap" => {
                iso_options.pca_components = parse_usize(
                    &parse_value(args, &mut index, "--pca-components")?,
                    "--pca-components",
                )?
            }
            "--pca-exclude-atoms" | "--pcaex" | "--pca-exclude" => {
                iso_options.pca_exclude_atoms = Some(parse_atom_exclusion(&parse_value(
                    args,
                    &mut index,
                    "--pca-exclude-atoms",
                )?)?)
            }
            "--dihedral-pca" | "--dihedral-pca-dihedrals" | "--dihedrals" => {
                iso_options.dihedral_pca = Some(parse_dihedral_selection(&parse_value(
                    args,
                    &mut index,
                    "--dihedral-pca",
                )?)?)
            }
            "--kmeans" | "--k-means" | "--dihedral-kmeans" | "--dihedral-k-means" => {
                iso_options.dihedral_kmeans = Some(parse_usize(
                    &parse_value(args, &mut index, "--kmeans")?,
                    "--kmeans",
                )?)
            }
            "--rot-thresh" | "--rot-threshold" | "--bthr" => {
                iso_options.rotational_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--rot-thresh")?,
                    "--rot-thresh",
                )?)
            }
            "--boltzmann-thresh" | "--boltzmann-threshold" | "--min-weight" => {
                iso_options.boltzmann_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--boltzmann-thresh")?,
                    "--boltzmann-thresh",
                )?)
            }
            "--topology-check" | "--topology" => {
                iso_options.topology_mode =
                    parse_topology_mode(&parse_value(args, &mut index, "--topology-check")?)?
            }
            "--topology-scale" | "--bond-scale" => {
                iso_options.topology_scale = parse_f64(
                    &parse_value(args, &mut index, "--topology-scale")?,
                    "--topology-scale",
                )?
            }
            "--topology-reference" | "--reference" | "--origin" => {
                iso_options.topology_reference_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--topology-reference",
                )?));
                if iso_options.topology_mode == TopologyMode::Off {
                    iso_options.topology_mode = TopologyMode::Filter;
                }
            }
            "-T" | "--temperature" => {
                let value = parse_f64(&parse_value(args, &mut index, "-T")?, "-T")?;
                iso_options.temperature = value;
                thermo_options.temperature = value;
            }
            "--pressure" => {
                thermo_options.pressure_atm =
                    parse_f64(&parse_value(args, &mut index, "--pressure")?, "--pressure")?
            }
            "--freq-scale" | "--frequency-scale" => {
                let scale = parse_f64(
                    &parse_value(args, &mut index, "--freq-scale")?,
                    "--freq-scale",
                )?;
                thermo_options.set_frequency_scale(scale);
            }
            "--zpe-scale" | "--sclZPE" | "--scl-zpe" => {
                thermo_options.zpe_scale = parse_f64(
                    &parse_value(args, &mut index, "--zpe-scale")?,
                    "--zpe-scale",
                )?
            }
            "--heat-scale" | "--sclheat" | "--scl-heat" => {
                thermo_options.heat_scale = parse_f64(
                    &parse_value(args, &mut index, "--heat-scale")?,
                    "--heat-scale",
                )?
            }
            "--entropy-scale" | "--sclS" | "--scl-s" => {
                thermo_options.entropy_scale = parse_f64(
                    &parse_value(args, &mut index, "--entropy-scale")?,
                    "--entropy-scale",
                )?
            }
            "--cv-scale" | "--sclCV" | "--scl-cv" => {
                thermo_options.cv_scale =
                    parse_f64(&parse_value(args, &mut index, "--cv-scale")?, "--cv-scale")?
            }
            "--freq-floor" | "--frequency-floor" | "--low-freq" => {
                thermo_options.frequency_floor_cm = parse_f64(
                    &parse_value(args, &mut index, "--freq-floor")?,
                    "--freq-floor",
                )?
            }
            "--qrrho-cutoff" | "--qrrho-threshold" | "--interp-cutoff" => {
                thermo_options.qrrho_cutoff_cm = parse_f64(
                    &parse_value(args, &mut index, "--qrrho-cutoff")?,
                    "--qrrho-cutoff",
                )?
            }
            "--qrrho-alpha" | "--qrrho-exponent" => {
                thermo_options.qrrho_alpha = parse_f64(
                    &parse_value(args, &mut index, "--qrrho-alpha")?,
                    "--qrrho-alpha",
                )?
            }
            "--symmetry" | "--symmetry-number" => {
                thermo_options.symmetry_number =
                    parse_usize(&parse_value(args, &mut index, "--symmetry")?, "--symmetry")?
            }
            "--top" => {
                iso_options.top = Some(parse_usize(
                    &parse_value(args, &mut index, "--top")?,
                    "--top",
                )?)
            }
            "--energy-key" => {
                let keys = split_energy_keys(&parse_value(args, &mut index, "--energy-key")?);
                if !keys.is_empty() {
                    iso_options.energy_keys = Some(keys);
                }
            }
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown workflow option: {}",
                    other
                )))
            }
        }
        index += 1;
    }

    if let Some(path) = isomers_output_override.clone() {
        run_options.output_path = path.clone();
        if source == WorkflowSource::Sample && sample_output_override.is_none() {
            sample_options.output_path = path;
        } else if source == WorkflowSource::Isostat {
            isostat_input = path;
        } else if source == WorkflowSource::Thermo {
            thermo_options.output_path = path;
        }
    }
    if let Some(path) = sample_output_override {
        sample_options.output_path = path;
    }
    if let Some(path) = input_override {
        match source {
            WorkflowSource::Run => run_options.input_path = path,
            WorkflowSource::Sample => sample_options.input_path = path,
            WorkflowSource::Isostat => isostat_input = path,
            WorkflowSource::Thermo => thermo_options.input_path = path,
        }
    }
    if let Some(path) = workdir_override {
        match source {
            WorkflowSource::Run => run_options.work_root = Some(path),
            WorkflowSource::Sample => sample_options.work_root = Some(path),
            WorkflowSource::Isostat => {}
            WorkflowSource::Thermo => thermo_options.work_root = path,
        }
    }
    if let Some(value) = dry_run_override {
        match source {
            WorkflowSource::Run => run_options.dry_run = value,
            WorkflowSource::Sample => sample_options.dry_run = value,
            WorkflowSource::Isostat => isostat_dry_run = value,
            WorkflowSource::Thermo => thermo_options.dry_run = value,
        }
    }
    if let Some(value) = resume_override {
        match source {
            WorkflowSource::Run => run_options.resume = value,
            WorkflowSource::Sample => sample_options.resume = value,
            WorkflowSource::Isostat => {}
            WorkflowSource::Thermo => {}
        }
    }
    if let Some(value) = charge_override {
        match source {
            WorkflowSource::Run => run_options.charge = Some(value),
            WorkflowSource::Sample => sample_options.charge = Some(value),
            WorkflowSource::Isostat => {}
            WorkflowSource::Thermo => {}
        }
    }
    if let Some(value) = uhf_override {
        match source {
            WorkflowSource::Run => run_options.uhf = Some(value),
            WorkflowSource::Sample => sample_options.uhf = Some(value),
            WorkflowSource::Isostat => {}
            WorkflowSource::Thermo => {}
        }
    }
    let dry_run = match source {
        WorkflowSource::Run => run_options.dry_run,
        WorkflowSource::Sample => sample_options.dry_run,
        WorkflowSource::Isostat => isostat_dry_run,
        WorkflowSource::Thermo => thermo_options.dry_run,
    };

    Ok(WorkflowArgs {
        source,
        run_options,
        sample_options,
        isostat_input,
        thermo_options,
        cluster_output,
        report_output,
        iso_options,
        dry_run,
        quiet,
    })
}

fn parse_inspect_args(args: &[String]) -> Result<(PathBuf, bool)> {
    let mut path = PathBuf::from(".sayukiclus");
    let mut path_was_set = false;
    let mut failed_only = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_inspect_help();
                std::process::exit(0);
            }
            "-w" | "--workdir" => {
                path = PathBuf::from(parse_value(args, &mut index, "--workdir")?);
                path_was_set = true;
            }
            "--failed" => failed_only = true,
            other if !other.starts_with('-') && !path_was_set => {
                path = PathBuf::from(other);
                path_was_set = true;
            }
            other => {
                return Err(SayukiError::new(format!(
                    "unknown inspect option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((path, failed_only))
}

fn parse_run_worker_args(args: &[String]) -> Result<PathBuf> {
    let mut frame_dir = None;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_run_worker_help();
                std::process::exit(0);
            }
            "--frame-dir" => {
                frame_dir = Some(PathBuf::from(parse_value(args, &mut index, "--frame-dir")?))
            }
            other => {
                return Err(SayukiError::new(format!(
                    "unknown run-worker option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    frame_dir.ok_or_else(|| SayukiError::new("run-worker requires --frame-dir"))
}

fn parse_init_args(args: &[String]) -> Result<InitOptions> {
    let mut options = InitOptions::default();
    let mut template_was_set = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_init_help();
                std::process::exit(0);
            }
            "--template" => {
                options.template =
                    InitTemplate::parse(&parse_value(args, &mut index, "--template")?)?;
                template_was_set = true;
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--force" => options.force = true,
            "--print" | "--stdout" => options.print_stdout = true,
            other if !other.starts_with('-') && !template_was_set => {
                options.template = InitTemplate::parse(other)?;
                template_was_set = true;
            }
            other => {
                return Err(SayukiError::new(format!("unknown init option: {}", other)));
            }
        }
        index += 1;
    }
    Ok(options)
}

fn parse_project_init_args(args: &[String]) -> Result<ProjectInitOptions> {
    let mut options = ProjectInitOptions::default();
    let mut template_was_set = false;
    let mut output_was_set = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_project_help();
                std::process::exit(0);
            }
            "--template" => {
                options.template =
                    ProjectTemplate::parse(&parse_value(args, &mut index, "--template")?)?;
                if !output_was_set {
                    options.output_dir = PathBuf::from(options.template.default_output_dir());
                }
                template_was_set = true;
            }
            "-o" | "--output" => {
                options.output_dir = PathBuf::from(parse_value(args, &mut index, "--output")?);
                output_was_set = true;
            }
            "--force" => options.force = true,
            "--print" | "--stdout" => options.print_stdout = true,
            other if !other.starts_with('-') && !template_was_set => {
                options.template = ProjectTemplate::parse(other)?;
                if !output_was_set {
                    options.output_dir = PathBuf::from(options.template.default_output_dir());
                }
                template_was_set = true;
            }
            other => {
                return Err(SayukiError::new(format!(
                    "unknown project init option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok(options)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StageAction {
    List,
    DryRun,
    Run,
    Submit,
    Collect,
    Failed,
    Retry,
}

const STANDARD_FINAL_STAGE_CHAIN: &[&str] =
    &["gaussian-thermo", "combine-free-energy", "final-isostat"];

#[derive(Clone, Debug)]
struct StageOptions {
    action: StageAction,
    stage_name: Option<String>,
    project_path: PathBuf,
    retry_failed: bool,
}

fn parse_stage_args(args: &[String]) -> Result<StageOptions> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_stage_help();
        std::process::exit(0);
    }
    let action = match args[0].as_str() {
        "list" | "ls" => StageAction::List,
        "plan" | "dry-run" | "dryrun" => StageAction::DryRun,
        "run" => StageAction::Run,
        "submit" => StageAction::Submit,
        "collect" => StageAction::Collect,
        "failed" | "failures" => StageAction::Failed,
        "retry" | "rerun" => StageAction::Retry,
        other => {
            return Err(SayukiError::new(format!(
                "unknown stage subcommand: {}",
                other
            )))
        }
    };

    let mut project_path = PathBuf::from("sayuki.project.toml");
    let mut stage_name = None;
    let mut retry_failed = false;
    let mut index = 1usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_stage_help();
                std::process::exit(0);
            }
            "-p" | "--project" => {
                project_path = PathBuf::from(parse_value(args, &mut index, "--project")?);
            }
            "--failed" => retry_failed = true,
            other if !other.starts_with('-') && stage_name.is_none() => {
                stage_name = Some(other.to_string());
            }
            other => return Err(SayukiError::new(format!("unknown stage option: {}", other))),
        }
        index += 1;
    }

    if action != StageAction::List && stage_name.is_none() {
        return Err(SayukiError::new(format!(
            "stage {} requires a stage name",
            args[0]
        )));
    }
    if action == StageAction::Retry && !retry_failed {
        return Err(SayukiError::new(
            "stage retry currently requires --failed so the selected frame set is explicit",
        ));
    }

    Ok(StageOptions {
        action,
        stage_name,
        project_path,
        retry_failed,
    })
}

fn parse_recipe_write_args(args: &[String]) -> Result<RecipeWriteOptions> {
    let mut recipe = None;
    let mut output_path = None;
    let mut force = false;
    let mut print_stdout = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_recipe_help();
                std::process::exit(0);
            }
            "--recipe" => {
                recipe = Some(Recipe::parse(&parse_value(args, &mut index, "--recipe")?)?)
            }
            "-o" | "--output" => {
                output_path = Some(PathBuf::from(parse_value(args, &mut index, "--output")?))
            }
            "--force" => force = true,
            "--print" | "--stdout" => print_stdout = true,
            other if !other.starts_with('-') && recipe.is_none() => {
                recipe = Some(Recipe::parse(other)?)
            }
            other => {
                return Err(SayukiError::new(format!(
                    "unknown recipe write option: {}",
                    other
                )));
            }
        }
        index += 1;
    }

    let recipe = recipe.ok_or_else(|| {
        SayukiError::new("recipe write requires a recipe name; run 'sayukiclus recipe list'")
    })?;
    let output_path = output_path.unwrap_or_else(|| PathBuf::from(recipe.default_output()));
    Ok(RecipeWriteOptions {
        recipe,
        output_path,
        force,
        print_stdout,
    })
}

fn parse_script_write_args(args: &[String]) -> Result<ScriptWriteOptions> {
    let mut options = ScriptWriteOptions::default();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_script_help();
                std::process::exit(0);
            }
            "--config" => {
                options.config_path = PathBuf::from(parse_value(args, &mut index, "--config")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--force" => options.force = true,
            "--print" | "--stdout" => options.print_stdout = true,
            "--no-doctor" => options.doctor = false,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown script write option: {}",
                    other
                )));
            }
        }
        index += 1;
    }
    Ok(options)
}

enum GenerateCommand {
    Gentor(Box<GentorOptions>),
    Genmer(Box<GenmerOptions>),
}

fn parse_generate_gentor_args(args: &[String]) -> Result<(GentorOptions, bool)> {
    let mut options = GentorOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_gentor(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_gentor_help();
                std::process::exit(0);
            }
            "--config" => {
                parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--torsion" | "--torsions" => {
                let mut parsed = parse_torsion_spec(&parse_value(args, &mut index, "--torsion")?)?;
                options.torsions.append(&mut parsed);
            }
            "--auto-torsions" | "--auto-torsion" | "--auto" | "--detect-torsions" => {
                options.auto_torsions = true
            }
            "--auto-include-bonds" | "--include-bonds" | "--auto-only-bonds" => {
                let mut bonds =
                    parse_bond_spec(&parse_value(args, &mut index, "--auto-include-bonds")?)?;
                options.auto_include_bonds.append(&mut bonds);
            }
            "--auto-exclude-bonds" | "--exclude-bonds" | "--auto-skip-bonds" => {
                let mut bonds =
                    parse_bond_spec(&parse_value(args, &mut index, "--auto-exclude-bonds")?)?;
                options.auto_exclude_bonds.append(&mut bonds);
            }
            "--auto-include-patterns"
            | "--auto-include-pattern"
            | "--include-patterns"
            | "--include-pattern"
            | "--auto-only-patterns"
            | "--auto-only-pattern" => {
                let mut patterns = parse_gentor_bond_pattern_spec(&parse_value(
                    args,
                    &mut index,
                    "--auto-include-patterns",
                )?)?;
                options.auto_include_patterns.append(&mut patterns);
            }
            "--auto-exclude-patterns"
            | "--auto-exclude-pattern"
            | "--exclude-patterns"
            | "--exclude-pattern"
            | "--auto-skip-patterns"
            | "--auto-skip-pattern" => {
                let mut patterns = parse_gentor_bond_pattern_spec(&parse_value(
                    args,
                    &mut index,
                    "--auto-exclude-patterns",
                )?)?;
                options.auto_exclude_patterns.append(&mut patterns);
            }
            "--auto-include-atoms" | "--include-atoms" | "--auto-only-atoms" => {
                let mut atoms = parse_gentor_atom_spec(&parse_value(
                    args,
                    &mut index,
                    "--auto-include-atoms",
                )?)?;
                options.auto_include_atoms.append(&mut atoms);
            }
            "--auto-exclude-atoms" | "--exclude-atoms" | "--auto-skip-atoms" | "--freeze-atoms" => {
                let mut atoms = parse_gentor_atom_spec(&parse_value(
                    args,
                    &mut index,
                    "--auto-exclude-atoms",
                )?)?;
                options.auto_exclude_atoms.append(&mut atoms);
            }
            "--rotor-mode" | "--auto-torsion-mode" | "--rotor-perception" => {
                options.rotor_mode =
                    parse_rotor_mode(&parse_value(args, &mut index, "--rotor-mode")?)?
            }
            "--chemical-rotors" | "--strict-rotors" => options.rotor_mode = RotorMode::Chemical,
            "--simple-rotors" | "--legacy-rotors" => options.rotor_mode = RotorMode::Simple,
            "--count" | "-n" | "--frames" => {
                options.count = parse_usize(&parse_value(args, &mut index, "--count")?, "--count")?
            }
            "--seed" => {
                options.seed = parse_u64(&parse_value(args, &mut index, "--seed")?, "--seed")?
            }
            "--angle-step" | "--step" | "--grid" => {
                options.angle_step_deg = parse_f64(
                    &parse_value(args, &mut index, "--angle-step")?,
                    "--angle-step",
                )?
            }
            "--collision-min-distance" | "--collision" | "--min-distance" => {
                options.collision_min_distance = parse_f64(
                    &parse_value(args, &mut index, "--collision-min-distance")?,
                    "--collision-min-distance",
                )?
            }
            "--dedup-thresh"
            | "--dedup-threshold"
            | "--fingerprint-thresh"
            | "--fingerprint-threshold" => {
                options.dedup_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--dedup-thresh")?,
                    "--dedup-thresh",
                )?)
            }
            "--max-attempts" | "--attempts" => {
                options.max_attempts = Some(parse_usize(
                    &parse_value(args, &mut index, "--max-attempts")?,
                    "--max-attempts",
                )?)
            }
            "--report" | "--report-output" => {
                options.report_path =
                    Some(PathBuf::from(parse_value(args, &mut index, "--report")?))
            }
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown generate gentor option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((options, quiet))
}

fn parse_generate_genmer_args(args: &[String]) -> Result<(GenmerOptions, bool)> {
    let mut options = GenmerOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_genmer(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_genmer_help();
                std::process::exit(0);
            }
            "--config" => {
                parse_value(args, &mut index, "--config")?;
            }
            "--fragment" | "--frag" => {
                options.fragments.push(GenmerFragment {
                    path: PathBuf::from(parse_value(args, &mut index, "--fragment")?),
                    copies: 1,
                });
            }
            "--copies" | "--copy" | "--fragment-count" | "--fragment-copies" => {
                let copies = parse_usize(&parse_value(args, &mut index, "--copies")?, "--copies")?;
                let fragment = options.fragments.last_mut().ok_or_else(|| {
                    SayukiError::new("--copies must follow a --fragment <PATH> entry")
                })?;
                fragment.copies = copies;
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--count" | "-n" | "--frames" => {
                options.count = parse_usize(&parse_value(args, &mut index, "--count")?, "--count")?
            }
            "--seed" => {
                options.seed = parse_u64(&parse_value(args, &mut index, "--seed")?, "--seed")?
            }
            "--box-size" | "--box" => {
                options.box_size =
                    parse_f64(&parse_value(args, &mut index, "--box-size")?, "--box-size")?
            }
            "--min-distance" | "--min-dist" | "--collision-min-distance" | "--collision" => {
                options.min_distance = parse_f64(
                    &parse_value(args, &mut index, "--min-distance")?,
                    "--min-distance",
                )?
            }
            "--dedup-thresh"
            | "--dedup-threshold"
            | "--duplicate-thresh"
            | "--duplicate-threshold" => {
                options.dedup_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--dedup-thresh")?,
                    "--dedup-thresh",
                )?)
            }
            "--dedup-mode" | "--dedup-perception" => {
                options.dedup_mode =
                    GenmerDedupMode::parse(&parse_value(args, &mut index, "--dedup-mode")?)?
            }
            "--fragment-label"
            | "--fragment-labels"
            | "--fragment-symmetry-label"
            | "--fragment-symmetry-labels"
            | "--symmetry-label"
            | "--symmetry-labels" => {
                options
                    .fragment_labels
                    .extend(parse_genmer_fragment_label_spec(&parse_value(
                        args,
                        &mut index,
                        "--fragment-label",
                    )?)?)
            }
            "--acceptance-quota"
            | "--acceptance-quotas"
            | "--accepted-quota"
            | "--accepted-quotas"
            | "--quota"
            | "--quotas" => options
                .acceptance_quotas
                .extend(parse_genmer_acceptance_quota_spec(&parse_value(
                    args,
                    &mut index,
                    "--acceptance-quota",
                )?)?),
            "--fixed-fragment" | "--host-fragment" | "--fixed-host" => {
                options.fixed_fragment = Some(parse_usize(
                    &parse_value(args, &mut index, "--fixed-fragment")?,
                    "--fixed-fragment",
                )?)
            }
            "--fixed-fragments" | "--host-fragments" | "--fixed-hosts" => options
                .fixed_fragments
                .extend(parse_genmer_fixed_fragment_spec(&parse_value(
                    args,
                    &mut index,
                    "--fixed-fragments",
                )?)?),
            "--placement-center" | "--center" | "--origin" => {
                options.placement_center = Some(parse_genmer_placement_center_spec(&parse_value(
                    args,
                    &mut index,
                    "--placement-center",
                )?)?)
            }
            "--min-radius" | "--placement-min-radius" | "--shell-min-radius" => {
                options.placement_min_radius = Some(parse_f64(
                    &parse_value(args, &mut index, "--min-radius")?,
                    "--min-radius",
                )?)
            }
            "--max-radius" | "--placement-max-radius" | "--shell-max-radius" => {
                options.placement_max_radius = Some(parse_f64(
                    &parse_value(args, &mut index, "--max-radius")?,
                    "--max-radius",
                )?)
            }
            "--host-guest-min-distance"
            | "--host-guest-min-dist"
            | "--host-guest-min"
            | "--host-min-distance"
            | "--guest-min-distance" => {
                options.host_guest_min_distance = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-min-distance")?,
                    "--host-guest-min-distance",
                )?)
            }
            "--host-guest-max-distance"
            | "--host-guest-max-dist"
            | "--host-guest-max"
            | "--host-max-distance"
            | "--guest-max-distance" => {
                options.host_guest_max_distance = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-max-distance")?,
                    "--host-guest-max-distance",
                )?)
            }
            "--host-guest-distance-window"
            | "--host-guest-distance-windows"
            | "--host-guest-window"
            | "--host-guest-windows"
            | "--host-window"
            | "--host-windows"
            | "--guest-window"
            | "--guest-windows" => {
                options
                    .host_guest_distance_windows
                    .extend(parse_genmer_distance_window_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-distance-window",
                    )?)?)
            }
            "--host-guest-centroid-min-distance"
            | "--host-guest-centroid-min-dist"
            | "--host-guest-centroid-min"
            | "--host-centroid-min-distance"
            | "--guest-centroid-min-distance" => {
                options.host_guest_centroid_min_distance = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-centroid-min-distance")?,
                    "--host-guest-centroid-min-distance",
                )?)
            }
            "--host-guest-centroid-max-distance"
            | "--host-guest-centroid-max-dist"
            | "--host-guest-centroid-max"
            | "--host-centroid-max-distance"
            | "--guest-centroid-max-distance" => {
                options.host_guest_centroid_max_distance = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-centroid-max-distance")?,
                    "--host-guest-centroid-max-distance",
                )?)
            }
            "--host-guest-centroid-distance-window"
            | "--host-guest-centroid-distance-windows"
            | "--host-guest-centroid-window"
            | "--host-guest-centroid-windows"
            | "--host-centroid-window"
            | "--host-centroid-windows"
            | "--guest-centroid-window"
            | "--guest-centroid-windows" => options.host_guest_centroid_distance_windows.extend(
                parse_genmer_distance_window_spec(&parse_value(
                    args,
                    &mut index,
                    "--host-guest-centroid-window",
                )?)?,
            ),
            "--host-guest-center"
            | "--host-guest-centers"
            | "--host-guest-region-center"
            | "--host-guest-region-centers"
            | "--guest-center"
            | "--guest-centers"
            | "--region-center"
            | "--region-centers" => {
                options
                    .host_guest_centers
                    .extend(parse_genmer_placement_centers_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-center",
                    )?)?)
            }
            "--host-guest-region"
            | "--host-guest-regions"
            | "--host-guest-centroid-region"
            | "--host-guest-centroid-regions"
            | "--guest-region"
            | "--guest-regions"
            | "--region-window"
            | "--region-windows" => {
                options
                    .host_guest_regions
                    .extend(parse_genmer_centroid_region_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-region",
                    )?)?)
            }
            "--host-guest-region-label"
            | "--host-guest-region-labels"
            | "--binding-site-label"
            | "--binding-site-labels"
            | "--site-label"
            | "--site-labels"
            | "--region-label"
            | "--region-labels" => {
                options
                    .host_guest_region_labels
                    .extend(parse_genmer_region_label_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-region-label",
                    )?)?)
            }
            "--host-guest-region-requirement"
            | "--host-guest-region-requirements"
            | "--host-guest-region-require"
            | "--host-guest-region-requires"
            | "--region-requirement"
            | "--region-requirements"
            | "--site-requirement"
            | "--site-requirements"
            | "--binding-site-requirement"
            | "--binding-site-requirements" => {
                options
                    .host_guest_region_requirements
                    .extend(parse_genmer_region_requirement_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-region-requirement",
                    )?)?)
            }
            "--host-guest-axis" | "--host-guest-region-axis" | "--guest-axis" | "--region-axis" => {
                options.host_guest_axis = Some(parse_genmer_placement_center_spec(&parse_value(
                    args,
                    &mut index,
                    "--host-guest-axis",
                )?)?)
            }
            "--host-guest-axis-min-projection"
            | "--host-guest-axis-projection-min"
            | "--guest-axis-min-projection"
            | "--axis-min-projection" => {
                options.host_guest_axis_min_projection = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-axis-min-projection")?,
                    "--host-guest-axis-min-projection",
                )?)
            }
            "--host-guest-axis-max-projection"
            | "--host-guest-axis-projection-max"
            | "--guest-axis-max-projection"
            | "--axis-max-projection" => {
                options.host_guest_axis_max_projection = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-axis-max-projection")?,
                    "--host-guest-axis-max-projection",
                )?)
            }
            "--host-guest-axis-min-radius"
            | "--host-guest-axis-radius-min"
            | "--guest-axis-min-radius"
            | "--axis-min-radius" => {
                options.host_guest_axis_min_radius = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-axis-min-radius")?,
                    "--host-guest-axis-min-radius",
                )?)
            }
            "--host-guest-axis-max-radius"
            | "--host-guest-axis-radius-max"
            | "--guest-axis-max-radius"
            | "--axis-max-radius" => {
                options.host_guest_axis_max_radius = Some(parse_f64(
                    &parse_value(args, &mut index, "--host-guest-axis-max-radius")?,
                    "--host-guest-axis-max-radius",
                )?)
            }
            "--host-guest-plane-normal"
            | "--host-guest-plane"
            | "--guest-plane-normal"
            | "--region-plane-normal"
            | "--plane-normal" => {
                options.host_guest_plane_normal = Some(parse_genmer_placement_center_spec(
                    &parse_value(args, &mut index, "--host-guest-plane-normal")?,
                )?)
            }
            "--host-guest-plane-side"
            | "--guest-plane-side"
            | "--region-plane-side"
            | "--plane-side" => {
                options.host_guest_plane_side = Some(GenmerPlaneSide::parse(&parse_value(
                    args,
                    &mut index,
                    "--host-guest-plane-side",
                )?)?)
            }
            "--host-guest-hosts"
            | "--host-guest-host"
            | "--host-guest-host-fragments"
            | "--host-guest-host-fragment" => {
                options
                    .host_guest_host_fragments
                    .extend(parse_genmer_fixed_fragment_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-hosts",
                    )?)?)
            }
            "--host-guest-guests"
            | "--host-guest-guest"
            | "--host-guest-guest-fragments"
            | "--host-guest-guest-fragment" => {
                options
                    .host_guest_guest_fragments
                    .extend(parse_genmer_fixed_fragment_spec(&parse_value(
                        args,
                        &mut index,
                        "--host-guest-guests",
                    )?)?)
            }
            "--pair-min-distance"
            | "--pair-min-dist"
            | "--fragment-pair-min-distance"
            | "--fragment-pair-min-dist" => {
                options
                    .pair_min_distances
                    .extend(parse_genmer_pair_distance_spec(&parse_value(
                        args,
                        &mut index,
                        "--pair-min-distance",
                    )?)?)
            }
            "--pair-max-distance"
            | "--pair-max-dist"
            | "--fragment-pair-max-distance"
            | "--fragment-pair-max-dist" => {
                options
                    .pair_max_distances
                    .extend(parse_genmer_pair_distance_spec(&parse_value(
                        args,
                        &mut index,
                        "--pair-max-distance",
                    )?)?)
            }
            "--pair-centroid-min-distance"
            | "--pair-centroid-min-dist"
            | "--pair-center-min-distance"
            | "--pair-center-min-dist"
            | "--fragment-pair-centroid-min-distance"
            | "--fragment-pair-centroid-min-dist" => {
                options
                    .pair_centroid_min_distances
                    .extend(parse_genmer_pair_distance_spec(&parse_value(
                        args,
                        &mut index,
                        "--pair-centroid-min-distance",
                    )?)?)
            }
            "--pair-centroid-max-distance"
            | "--pair-centroid-max-dist"
            | "--pair-center-max-distance"
            | "--pair-center-max-dist"
            | "--fragment-pair-centroid-max-distance"
            | "--fragment-pair-centroid-max-dist" => {
                options
                    .pair_centroid_max_distances
                    .extend(parse_genmer_pair_distance_spec(&parse_value(
                        args,
                        &mut index,
                        "--pair-centroid-max-distance",
                    )?)?)
            }
            "--pair-distance-window"
            | "--pair-distance-windows"
            | "--pair-window"
            | "--pair-windows"
            | "--fragment-pair-distance-window"
            | "--fragment-pair-distance-windows" => {
                options
                    .pair_distance_windows
                    .extend(parse_genmer_pair_distance_window_spec(&parse_value(
                        args,
                        &mut index,
                        "--pair-distance-window",
                    )?)?)
            }
            "--pair-centroid-window"
            | "--pair-centroid-windows"
            | "--pair-centroid-distance-window"
            | "--pair-centroid-distance-windows"
            | "--pair-center-window"
            | "--pair-center-windows"
            | "--pair-center-distance-window"
            | "--pair-center-distance-windows"
            | "--fragment-pair-centroid-window"
            | "--fragment-pair-centroid-windows"
            | "--fragment-pair-centroid-distance-window"
            | "--fragment-pair-centroid-distance-windows" => options
                .pair_centroid_distance_windows
                .extend(parse_genmer_pair_distance_window_spec(&parse_value(
                    args,
                    &mut index,
                    "--pair-centroid-window",
                )?)?),
            "--max-attempts" | "--attempts" => {
                options.max_attempts = Some(parse_usize(
                    &parse_value(args, &mut index, "--max-attempts")?,
                    "--max-attempts",
                )?)
            }
            "--allow-partial" | "--partial" | "--allow-partial-output" => {
                options.allow_partial = true
            }
            "--report" | "--report-output" => {
                options.report_path =
                    Some(PathBuf::from(parse_value(args, &mut index, "--report")?))
            }
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown generate genmer option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((options, quiet))
}

fn parse_generate_args(args: &[String]) -> Result<(GenerateCommand, bool)> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_generate_help();
        std::process::exit(0);
    }
    match args[0].as_str() {
        "gentor" | "torsion" | "torsions" => {
            let (options, quiet) = parse_generate_gentor_args(&args[1..])?;
            Ok((GenerateCommand::Gentor(Box::new(options)), quiet))
        }
        "genmer" | "cluster" | "assemble" => {
            let (options, quiet) = parse_generate_genmer_args(&args[1..])?;
            Ok((GenerateCommand::Genmer(Box::new(options)), quiet))
        }
        other => Err(SayukiError::new(format!(
            "unknown generate subcommand: {}",
            other
        ))),
    }
}

enum ThermoCommand {
    Compute(ThermoOptions),
    Import(ThermoImportOptions),
    Combine(ThermoCombineOptions),
    Ensemble(ThermoEnsembleOptions),
}

fn parse_thermo_import_args(args: &[String]) -> Result<(ThermoImportOptions, bool)> {
    let mut options = ThermoImportOptions::default();
    let mut quiet = false;
    let mut saw_table = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_import_help();
                std::process::exit(0);
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--table" | "--csv" | "--tsv" => {
                options.table_path = PathBuf::from(parse_value(args, &mut index, "--table")?);
                saw_table = true;
            }
            "--energy-key" | "--key" => {
                options.energy_key = parse_value(args, &mut index, "--energy-key")?
            }
            "--align-by" | "--align-key" | "--match-key" => {
                options.align_by = Some(parse_value(args, &mut index, "--align-by")?)
            }
            "--source-frame" => options.align_by = Some("source_frame".to_string()),
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo import option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    if !saw_table {
        return Err(SayukiError::new(
            "thermo import requires --table <CSV-or-TSV>",
        ));
    }
    Ok((options, quiet))
}

fn parse_thermo_combine_args(args: &[String]) -> Result<(ThermoCombineOptions, bool)> {
    let mut options = ThermoCombineOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_thermo_combine(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_combine_help();
                std::process::exit(0);
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "--corrections" | "--thermo" | "--correction-file" => {
                options.correction_path =
                    PathBuf::from(parse_value(args, &mut index, "--corrections")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--sp-energy-key" | "--energy-key" => {
                options.sp_energy_key = parse_value(args, &mut index, "--sp-energy-key")?
            }
            "--correction-key" | "--thermal-key" => {
                options.correction_key = parse_value(args, &mut index, "--correction-key")?
            }
            "--output-key" | "--free-energy-key" => {
                options.output_key = parse_value(args, &mut index, "--output-key")?
            }
            "--sp-method-label" | "--sp-label" | "--sp-method" => {
                options.sp_method_label = Some(parse_value(args, &mut index, "--sp-method-label")?)
            }
            "--correction-method-label" | "--correction-label" | "--freq-method-label" => {
                options.correction_method_label =
                    Some(parse_value(args, &mut index, "--correction-method-label")?)
            }
            "--align-by" | "--align-key" | "--match-key" => {
                options.align_by = Some(parse_value(args, &mut index, "--align-by")?)
            }
            "--source-frame" => options.align_by = Some("source_frame".to_string()),
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo combine option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((options, quiet))
}

fn parse_thermo_ensemble_args(args: &[String]) -> Result<(ThermoEnsembleOptions, bool)> {
    let mut options = ThermoEnsembleOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_thermo_ensemble(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_ensemble_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "--energy-key" | "--key" => {
                options.energy_key = parse_value(args, &mut index, "--energy-key")?
            }
            "-T" | "--temperature" => {
                options.temperature =
                    parse_f64(&parse_value(args, &mut index, "-T")?, "--temperature")?
            }
            "--report" | "--report-output" => {
                options.report_path =
                    Some(PathBuf::from(parse_value(args, &mut index, "--report")?))
            }
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo ensemble option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((options, quiet))
}

fn parse_thermo_args(args: &[String]) -> Result<(ThermoCommand, bool)> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_thermo_help();
        std::process::exit(0);
    }
    if args[0].eq_ignore_ascii_case("import") {
        let (options, quiet) = parse_thermo_import_args(&args[1..])?;
        return Ok((ThermoCommand::Import(options), quiet));
    }
    if args[0].eq_ignore_ascii_case("combine") {
        let (options, quiet) = parse_thermo_combine_args(&args[1..])?;
        return Ok((ThermoCommand::Combine(options), quiet));
    }
    if args[0].eq_ignore_ascii_case("ensemble") || args[0].eq_ignore_ascii_case("boltzmann") {
        let (options, quiet) = parse_thermo_ensemble_args(&args[1..])?;
        return Ok((ThermoCommand::Ensemble(options), quiet));
    }
    let positional_engine = parse_thermo_engine(&args[0])?;
    let mut options = ThermoOptions {
        engine: positional_engine,
        ..ThermoOptions::default()
    };
    if let Some(config) = load_config_arg(&args[1..])? {
        config.apply_thermo(&mut options)?;
        options.engine = positional_engine;
    }
    let mut quiet = false;
    let mut index = 1usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--workdir" => {
                options.work_root = PathBuf::from(parse_value(args, &mut index, "--workdir")?)
            }
            "--log-pattern" => {
                options.log_pattern = Some(parse_value(args, &mut index, "--log-pattern")?)
            }
            "--thermo-engine" | "--thermo-program" => {
                options.engine =
                    parse_thermo_engine(&parse_value(args, &mut index, "--thermo-engine")?)?
            }
            "--thermo-model" | "--model" | "--low-freq-model" => {
                options.model =
                    parse_thermo_model(&parse_value(args, &mut index, "--thermo-model")?)?
            }
            "--standard-state" | "--thermo-standard-state" => {
                let (standard_state, concentration) = parse_thermo_standard_state_setting(
                    &parse_value(args, &mut index, "--standard-state")?,
                )?;
                options.standard_state = standard_state;
                if let Some(concentration) = concentration {
                    options.concentration_molar = concentration;
                }
            }
            "--concentration" | "--concentration-molar" | "--standard-concentration" => {
                options.concentration_molar = parse_f64(
                    &parse_value(args, &mut index, "--concentration")?,
                    "--concentration",
                )?;
                options.standard_state = ThermoStandardState::Molar;
            }
            "-T" | "--temperature" => {
                options.temperature =
                    parse_f64(&parse_value(args, &mut index, "-T")?, "--temperature")?
            }
            "--pressure" => {
                options.pressure_atm =
                    parse_f64(&parse_value(args, &mut index, "--pressure")?, "--pressure")?
            }
            "--freq-scale" | "--frequency-scale" => {
                let scale = parse_f64(
                    &parse_value(args, &mut index, "--freq-scale")?,
                    "--freq-scale",
                )?;
                options.set_frequency_scale(scale);
            }
            "--zpe-scale" | "--sclZPE" | "--scl-zpe" => {
                options.zpe_scale = parse_f64(
                    &parse_value(args, &mut index, "--zpe-scale")?,
                    "--zpe-scale",
                )?
            }
            "--heat-scale" | "--sclheat" | "--scl-heat" => {
                options.heat_scale = parse_f64(
                    &parse_value(args, &mut index, "--heat-scale")?,
                    "--heat-scale",
                )?
            }
            "--entropy-scale" | "--sclS" | "--scl-s" => {
                options.entropy_scale = parse_f64(
                    &parse_value(args, &mut index, "--entropy-scale")?,
                    "--entropy-scale",
                )?
            }
            "--cv-scale" | "--sclCV" | "--scl-cv" => {
                options.cv_scale =
                    parse_f64(&parse_value(args, &mut index, "--cv-scale")?, "--cv-scale")?
            }
            "--freq-floor" | "--frequency-floor" | "--low-freq" => {
                options.frequency_floor_cm = parse_f64(
                    &parse_value(args, &mut index, "--freq-floor")?,
                    "--freq-floor",
                )?
            }
            "--qrrho-cutoff" | "--qrrho-threshold" | "--interp-cutoff" => {
                options.qrrho_cutoff_cm = parse_f64(
                    &parse_value(args, &mut index, "--qrrho-cutoff")?,
                    "--qrrho-cutoff",
                )?
            }
            "--qrrho-alpha" | "--qrrho-exponent" => {
                options.qrrho_alpha = parse_f64(
                    &parse_value(args, &mut index, "--qrrho-alpha")?,
                    "--qrrho-alpha",
                )?
            }
            "--symmetry" | "--symmetry-number" => {
                options.symmetry_number =
                    parse_usize(&parse_value(args, &mut index, "--symmetry")?, "--symmetry")?
            }
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((ThermoCommand::Compute(options), quiet))
}

fn parse_doctor_args(args: &[String]) -> Result<DoctorOptions> {
    let mut options = DoctorOptions {
        config_path: config_path_arg(args)?,
        ..DoctorOptions::default()
    };
    let mut no_plan = false;
    let mut passthrough = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_doctor_help();
                std::process::exit(0);
            }
            "--crest" => options.check_crest = true,
            "--ase" => options.check_ase = true,
            "--maple" => options.check_maple = true,
            "--strict" => options.strict = true,
            "--no-plan" => no_plan = true,
            "--project" => {
                let next_is_value = args
                    .get(index + 1)
                    .map(|value| !value.starts_with('-'))
                    .unwrap_or(false);
                if next_is_value {
                    index += 1;
                    options.project_path = Some(PathBuf::from(args[index].clone()));
                } else {
                    options.project_path = Some(PathBuf::from("sayuki.project.toml"));
                }
            }
            "--config" => {
                passthrough.push(args[index].clone());
                passthrough.push(parse_value(args, &mut index, "--config")?);
            }
            _ => passthrough.push(args[index].clone()),
        }
        index += 1;
    }
    let project_only = options.project_path.is_some() && options.config_path.is_none();
    if !(no_plan || project_only)
        && options
            .config_path
            .as_ref()
            .map(|path| path.exists())
            .unwrap_or(true)
    {
        let workflow = parse_workflow_args(&passthrough)?;
        match workflow.source {
            WorkflowSource::Run => {
                let mut run_options = workflow.run_options;
                run_options.dry_run = true;
                options.run_options = Some(run_options);
            }
            WorkflowSource::Sample => {
                let mut sample_options = workflow.sample_options;
                sample_options.dry_run = true;
                options.sample_options = Some(sample_options);
            }
            WorkflowSource::Isostat => {}
            WorkflowSource::Thermo => {}
        }
    }
    Ok(options)
}

fn cmd_init(args: &[String]) -> Result<()> {
    let options = parse_init_args(args)?;
    if options.print_stdout {
        print!("{}", template_text(options.template));
        return Ok(());
    }
    let result = init_project(&options)?;
    if result.written {
        println!(
            "Wrote {} template to {}",
            result.template.as_str(),
            result.output_path.display()
        );
        println!(
            "Review with: sayukiclus workflow --config {} --dry-run",
            result.output_path.display()
        );
    }
    Ok(())
}

fn cmd_project(args: &[String]) -> Result<()> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_project_help();
        return Ok(());
    }

    match args[0].as_str() {
        "init" | "new" => {
            let options = parse_project_init_args(&args[1..])?;
            if options.print_stdout {
                print!("{}", project_template_text(options.template));
                return Ok(());
            }
            let result = init_project_directory(&options)?;
            if result.written {
                println!(
                    "Wrote {} project to {}",
                    result.template.name(),
                    result.output_dir.display()
                );
                println!("Wrote {} file(s)", result.files.len());
                let first_config = match result.template {
                    ProjectTemplate::LabGaussianOrca => "00-crest-100c.toml",
                    ProjectTemplate::LabQuick => "00-crest-xtb.toml",
                };
                println!(
                    "Next: cd {} && sayukiclus workflow --config {} --dry-run",
                    result.output_dir.display(),
                    first_config
                );
            }
            Ok(())
        }
        other => Err(SayukiError::new(format!(
            "unknown project subcommand: {}",
            other
        ))),
    }
}

fn cmd_stage(args: &[String]) -> Result<()> {
    let options = parse_stage_args(args)?;
    let project = load_project(&options.project_path)?;
    if options.action == StageAction::List {
        print_stage_list(&project.stages);
        return Ok(());
    }

    let stage_name = options
        .stage_name
        .as_deref()
        .expect("stage name is required for non-list actions");
    let stage = project.stage(stage_name).cloned();
    let previous_dir = env::current_dir()?;
    env::set_current_dir(&project.root_dir)?;
    let result = match stage {
        Ok(stage) => run_project_stage(&stage, options.action, options.retry_failed),
        Err(err) => {
            if let Some(chain) = project_stage_chain(stage_name) {
                run_project_stage_chain(
                    &project,
                    stage_name,
                    chain,
                    options.action,
                    options.retry_failed,
                )
            } else {
                Err(err)
            }
        }
    };
    let restore = env::set_current_dir(previous_dir);
    match (result, restore) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(err), _) => Err(err),
        (Ok(()), Err(err)) => Err(err.into()),
    }
}

fn project_stage_chain(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "final" | "standard-free-energy" | "free-energy" => Some(STANDARD_FINAL_STAGE_CHAIN),
        _ => None,
    }
}

fn run_project_stage_chain(
    project: &ProjectDefinition,
    chain_name: &str,
    stage_names: &[&str],
    action: StageAction,
    retry_failed: bool,
) -> Result<()> {
    if !matches!(action, StageAction::DryRun | StageAction::Run) {
        return Err(SayukiError::new(format!(
            "stage {} is a local chain; use stage dry-run {} or stage run {}",
            chain_name, chain_name, chain_name
        )));
    }
    if retry_failed {
        return Err(SayukiError::new(format!(
            "stage {} does not support --failed; retry failed frames on the scheduler stage first",
            chain_name
        )));
    }
    println!("Stage chain {}: {}", chain_name, stage_names.join(" -> "));
    for stage_name in stage_names {
        let stage = project.stage(stage_name)?;
        run_project_stage(stage, action, false)?;
    }
    Ok(())
}

fn print_stage_list(stages: &[ProjectStage]) {
    println!("NAME CONFIG COMMAND SCHEDULER SUMMARY");
    for stage in stages {
        println!(
            "{} {} {} {} {}",
            stage.name,
            stage.config_path.display(),
            stage.command,
            stage.scheduler.as_deref().unwrap_or("-"),
            stage.summary
        );
    }
}

fn run_project_stage(stage: &ProjectStage, action: StageAction, retry_failed: bool) -> Result<()> {
    println!(
        "Stage {}: {} --config {}",
        stage.name,
        stage.command,
        stage.config_path.display()
    );
    let config = stage.config_path.to_string_lossy().to_string();
    let command = stage.command.split_whitespace().collect::<Vec<_>>();
    match command.as_slice() {
        ["workflow"] => {
            let mut args = vec!["--config".to_string(), config.clone()];
            match action {
                StageAction::List => unreachable!("list handled before dispatch"),
                StageAction::DryRun => args.push("--dry-run".to_string()),
                StageAction::Run => {}
                StageAction::Submit => args.push("--scheduler-submit".to_string()),
                StageAction::Collect => args.push("--scheduler-collect".to_string()),
                StageAction::Failed => return stage_failed(stage, &config),
                StageAction::Retry => return stage_retry(stage, &config, retry_failed),
            }
            cmd_workflow(&args)
        }
        ["thermo", engine] | ["shermo", engine] => {
            if matches!(
                action,
                StageAction::Submit
                    | StageAction::Collect
                    | StageAction::Failed
                    | StageAction::Retry
            ) {
                return Err(SayukiError::new(format!(
                    "stage {} uses {}; this action only applies to workflow run stages",
                    stage.name, stage.command
                )));
            }
            let mut args = vec![(*engine).to_string(), "--config".to_string(), config];
            if action == StageAction::DryRun {
                args.push("--dry-run".to_string());
            }
            cmd_thermo(&args)
        }
        ["isostat"] => {
            if matches!(
                action,
                StageAction::Submit
                    | StageAction::Collect
                    | StageAction::Failed
                    | StageAction::Retry
            ) {
                return Err(SayukiError::new(format!(
                    "stage {} uses isostat; this action only applies to workflow run stages",
                    stage.name
                )));
            }
            let mut args = vec!["--config".to_string(), config];
            if action == StageAction::DryRun {
                args.push("--dry-run".to_string());
            }
            cmd_isostat(&args)
        }
        ["generate", subcommand] => {
            if matches!(
                action,
                StageAction::Submit
                    | StageAction::Collect
                    | StageAction::Failed
                    | StageAction::Retry
            ) {
                return Err(SayukiError::new(format!(
                    "stage {} uses {}; this action only applies to workflow run stages",
                    stage.name, stage.command
                )));
            }
            let mut args = vec![(*subcommand).to_string(), "--config".to_string(), config];
            if action == StageAction::DryRun {
                args.push("--dry-run".to_string());
            }
            cmd_generate(&args)
        }
        _ => Err(SayukiError::new(format!(
            "stage {} has unsupported command '{}'",
            stage.name, stage.command
        ))),
    }
}

fn workflow_run_args_for_stage(stage: &ProjectStage, config: &str) -> Result<WorkflowArgs> {
    let args = vec!["--config".to_string(), config.to_string()];
    let workflow = parse_workflow_args(&args)?;
    if workflow.source != WorkflowSource::Run {
        return Err(SayukiError::new(format!(
            "stage {} uses workflow source {}; failed/retry only apply to source = \"run\"",
            stage.name,
            workflow.source.as_str()
        )));
    }
    if workflow.run_options.work_root.is_none() {
        return Err(SayukiError::new(format!(
            "stage {} needs [run].workdir for failed/retry recovery",
            stage.name
        )));
    }
    Ok(workflow)
}

fn failed_frame_indices(summary: &sayuki_clus::run::RunInspectSummary) -> Vec<usize> {
    summary
        .runs
        .iter()
        .filter(|run| run.status != 0)
        .map(|run| run.index)
        .collect()
}

fn format_frame_indices(indices: &[usize]) -> String {
    indices
        .iter()
        .map(|index| index.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn stage_failed(stage: &ProjectStage, config: &str) -> Result<()> {
    let workflow = workflow_run_args_for_stage(stage, config)?;
    let work_root = workflow
        .run_options
        .work_root
        .as_ref()
        .expect("work root checked above");
    let summary = inspect_run(work_root)?;
    let failed = failed_frame_indices(&summary);
    print!("{}", inspect_table(&summary, true));
    if failed.is_empty() {
        println!("No failed frame jobs.");
    } else {
        println!("Retry with: sayukiclus stage retry {} --failed", stage.name);
    }
    Ok(())
}

fn stage_retry(stage: &ProjectStage, config: &str, retry_failed: bool) -> Result<()> {
    if !retry_failed {
        return Err(SayukiError::new(
            "stage retry currently requires --failed so the selected frame set is explicit",
        ));
    }
    let workflow = workflow_run_args_for_stage(stage, config)?;
    if workflow.run_options.scheduler_collect {
        return Err(SayukiError::new(
            "stage retry --failed cannot use a config with scheduler collect=true; collect after the retry jobs finish",
        ));
    }
    let work_root = workflow
        .run_options
        .work_root
        .as_ref()
        .expect("work root checked above");
    let summary = inspect_run(work_root)?;
    let failed = failed_frame_indices(&summary);
    if failed.is_empty() {
        println!("No failed frame jobs to retry.");
        return Ok(());
    }

    let frame_list = format_frame_indices(&failed);
    println!("Retrying failed frame(s): {}", frame_list);
    let mut args = vec![
        "--config".to_string(),
        config.to_string(),
        "--frames".to_string(),
        frame_list,
        "--append".to_string(),
        "--resume".to_string(),
    ];
    if workflow.run_options.scheduler != RunScheduler::Local {
        args.push("--scheduler-submit".to_string());
    }
    cmd_workflow(&args)
}

fn cmd_recipe(args: &[String]) -> Result<()> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_recipe_help();
        return Ok(());
    }

    match args[0].as_str() {
        "list" => {
            if args.len() > 1 {
                return Err(SayukiError::new(format!(
                    "unknown recipe list option: {}",
                    args[1]
                )));
            }
            print!("{}", recipe_list_table());
            Ok(())
        }
        "write" => {
            let options = parse_recipe_write_args(&args[1..])?;
            if options.print_stdout {
                print!("{}", recipe_text(options.recipe));
                return Ok(());
            }
            let result = write_recipe(&options)?;
            if result.written {
                println!(
                    "Wrote {} recipe to {}",
                    result.recipe.name(),
                    result.output_path.display()
                );
                println!(
                    "Review with: sayukiclus workflow --config {} --dry-run",
                    result.output_path.display()
                );
            }
            Ok(())
        }
        other => Err(SayukiError::new(format!(
            "unknown recipe subcommand: {}",
            other
        ))),
    }
}

fn cmd_script(args: &[String]) -> Result<()> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_script_help();
        return Ok(());
    }

    match args[0].as_str() {
        "write" => {
            let options = parse_script_write_args(&args[1..])?;
            if options.print_stdout {
                print!("{}", script_text(&options));
                return Ok(());
            }
            let result = write_script(&options)?;
            if result.written {
                println!("Wrote script {}", result.output_path.display());
                println!("Run with: {} --dry-run", result.output_path.display());
            }
            Ok(())
        }
        other => Err(SayukiError::new(format!(
            "unknown script subcommand: {}",
            other
        ))),
    }
}

fn format_one_based_atoms(atoms: &[usize]) -> String {
    atoms
        .iter()
        .map(|atom| (atom + 1).to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn cmd_generate(args: &[String]) -> Result<()> {
    let (command, quiet) = parse_generate_args(args)?;
    match command {
        GenerateCommand::Gentor(options) => {
            let result = run_gentor(&options)?;
            if !quiet {
                let torsions = result
                    .torsions
                    .iter()
                    .map(|torsion| torsion.one_based_label())
                    .collect::<Vec<_>>()
                    .join(", ");
                println!(
                    "Gentor generated {} frame(s) from {}",
                    result.frame_count,
                    result.input_path.display()
                );
                println!("Torsions: {}", torsions);
                if result.auto_torsions {
                    println!("Auto torsions: enabled");
                }
                if !result.auto_include_bonds.is_empty() {
                    println!(
                        "Auto include bonds: {}",
                        result
                            .auto_include_bonds
                            .iter()
                            .map(|bond| bond.one_based_label())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                if !result.auto_exclude_bonds.is_empty() {
                    println!(
                        "Auto exclude bonds: {}",
                        result
                            .auto_exclude_bonds
                            .iter()
                            .map(|bond| bond.one_based_label())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                if !result.auto_include_patterns.is_empty() {
                    println!(
                        "Auto include patterns: {}",
                        result
                            .auto_include_patterns
                            .iter()
                            .map(|pattern| pattern.label())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                if !result.auto_exclude_patterns.is_empty() {
                    println!(
                        "Auto exclude patterns: {}",
                        result
                            .auto_exclude_patterns
                            .iter()
                            .map(|pattern| pattern.label())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                if !result.auto_include_atoms.is_empty() {
                    println!(
                        "Auto include atoms: {}",
                        format_one_based_atoms(&result.auto_include_atoms)
                    );
                }
                if !result.auto_exclude_atoms.is_empty() {
                    println!(
                        "Auto exclude atoms: {}",
                        format_one_based_atoms(&result.auto_exclude_atoms)
                    );
                }
                println!("Rotor mode: {}", result.rotor_mode.as_str());
                println!(
                    "Seed: {}, angle_step={} deg, collision_min_distance={} Angstrom",
                    result.seed, result.angle_step_deg, result.collision_min_distance
                );
                if let Some(threshold) = result.dedup_threshold {
                    println!("Dedup threshold: {} Angstrom", threshold);
                }
                println!(
                    "Attempts: {}, rejected_collision={}, rejected_duplicate={}, rejected_geometry_duplicate={}",
                    result.attempts,
                    result.rejected_collisions,
                    result.rejected_duplicates,
                    result.rejected_geometry_duplicates
                );
                if result.dry_run {
                    println!(
                        "Dry run only; gentor output would write {}",
                        result.output_path.display()
                    );
                    if result.report_path.is_some() {
                        print!("{}", gentor_report_text(&result));
                    }
                } else {
                    println!("Wrote {}", result.output_path.display());
                    if let Some(path) = result.report_path {
                        println!("Wrote report {}", path.display());
                    }
                }
            }
        }
        GenerateCommand::Genmer(options) => {
            let result = run_genmer(&options)?;
            if !quiet {
                println!("Genmer generated {} assembly frame(s)", result.frame_count);
                println!(
                    "Fragments: {} type(s), {} total copies",
                    result.fragments.len(),
                    result
                        .fragments
                        .iter()
                        .map(|fragment| fragment.copies)
                        .sum::<usize>()
                );
                println!(
                    "Seed: {}, box_size={} Angstrom, min_distance={} Angstrom",
                    result.seed, result.box_size, result.min_distance
                );
                if result.fixed_fragments.len() > 1 {
                    println!(
                        "Fixed fragments: {}",
                        result
                            .fixed_fragments
                            .iter()
                            .map(usize::to_string)
                            .collect::<Vec<_>>()
                            .join(",")
                    );
                } else if let Some(fixed_fragment) = result.fixed_fragment {
                    println!("Fixed fragment: {}", fixed_fragment);
                }
                if let Some(center) = result.placement_center {
                    println!(
                        "Placement center: {:.6},{:.6},{:.6}",
                        center[0], center[1], center[2]
                    );
                }
                if result.dedup_threshold.is_some()
                    || result.dedup_mode != GenmerDedupMode::Distance
                {
                    println!("Dedup mode: {}", result.dedup_mode.as_str());
                }
                if !result.fragment_labels.is_empty() {
                    println!("Fragment labels: {}", result.fragment_labels.len());
                }
                if !result.host_guest_region_labels.is_empty() {
                    println!(
                        "Host-guest region labels: {}",
                        result.host_guest_region_labels.len()
                    );
                }
                if !result.host_guest_region_requirements.is_empty() {
                    println!(
                        "Host-guest region requirements: {}",
                        result.host_guest_region_requirements.len()
                    );
                }
                if !result.acceptance_quotas.is_empty() {
                    println!("Acceptance quotas: {}", result.acceptance_quotas.len());
                }
                if result.placement_min_radius.is_some() || result.placement_max_radius.is_some() {
                    println!(
                        "Placement radius: min={}, max={}",
                        result
                            .placement_min_radius
                            .map(|radius| radius.to_string())
                            .unwrap_or_else(|| "0".to_string()),
                        result
                            .placement_max_radius
                            .map(|radius| radius.to_string())
                            .unwrap_or_else(|| (result.box_size / 2.0).to_string())
                    );
                }
                if result.host_guest_min_distance.is_some()
                    || result.host_guest_max_distance.is_some()
                    || !result.host_guest_distance_windows.is_empty()
                {
                    println!(
                        "Host-guest distance: min={}, max={}, windows={}",
                        result
                            .host_guest_min_distance
                            .map(|distance| distance.to_string())
                            .unwrap_or_else(|| "off".to_string()),
                        result
                            .host_guest_max_distance
                            .map(|distance| distance.to_string())
                            .unwrap_or_else(|| "off".to_string()),
                        result.host_guest_distance_windows.len()
                    );
                }
                if result.host_guest_centroid_min_distance.is_some()
                    || result.host_guest_centroid_max_distance.is_some()
                    || !result.host_guest_centroid_distance_windows.is_empty()
                    || !result.host_guest_centers.is_empty()
                    || !result.host_guest_regions.is_empty()
                {
                    println!(
                        "Host-guest centroid distance: min={}, max={}, windows={}, centers={}, regions={}",
                        result
                            .host_guest_centroid_min_distance
                            .map(|distance| distance.to_string())
                            .unwrap_or_else(|| "off".to_string()),
                        result
                            .host_guest_centroid_max_distance
                            .map(|distance| distance.to_string())
                            .unwrap_or_else(|| "off".to_string()),
                        result.host_guest_centroid_distance_windows.len(),
                        result.host_guest_centers.len(),
                        result.host_guest_regions.len()
                    );
                }
                if result.host_guest_axis.is_some() || result.host_guest_plane_normal.is_some() {
                    println!(
                        "Host-guest region: centers={}, regions={}, axis={}, plane={}",
                        result.host_guest_centers.len(),
                        result.host_guest_regions.len(),
                        if result.host_guest_axis.is_some() {
                            "on"
                        } else {
                            "off"
                        },
                        result
                            .host_guest_plane_side
                            .map(|side| side.as_str().to_string())
                            .unwrap_or_else(|| {
                                if result.host_guest_plane_normal.is_some() {
                                    "positive".to_string()
                                } else {
                                    "off".to_string()
                                }
                            })
                    );
                }
                if !result.host_guest_host_fragments.is_empty()
                    || !result.host_guest_guest_fragments.is_empty()
                {
                    let hosts = if result.host_guest_host_fragments.is_empty() {
                        "all".to_string()
                    } else {
                        result
                            .host_guest_host_fragments
                            .iter()
                            .map(usize::to_string)
                            .collect::<Vec<_>>()
                            .join(",")
                    };
                    let guests = if result.host_guest_guest_fragments.is_empty() {
                        "all".to_string()
                    } else {
                        result
                            .host_guest_guest_fragments
                            .iter()
                            .map(usize::to_string)
                            .collect::<Vec<_>>()
                            .join(",")
                    };
                    println!("Host-guest selector: hosts={}, guests={}", hosts, guests);
                }
                if !result.pair_min_distances.is_empty() || !result.pair_max_distances.is_empty() {
                    println!(
                        "Pair distance rules: min={}, max={}",
                        result.pair_min_distances.len(),
                        result.pair_max_distances.len()
                    );
                }
                if !result.pair_centroid_min_distances.is_empty()
                    || !result.pair_centroid_max_distances.is_empty()
                {
                    println!(
                        "Pair centroid distance rules: min={}, max={}",
                        result.pair_centroid_min_distances.len(),
                        result.pair_centroid_max_distances.len()
                    );
                }
                if !result.pair_distance_windows.is_empty() {
                    println!(
                        "Pair distance windows: {}",
                        result.pair_distance_windows.len()
                    );
                }
                if !result.pair_centroid_distance_windows.is_empty() {
                    println!(
                        "Pair centroid distance windows: {}",
                        result.pair_centroid_distance_windows.len()
                    );
                }
                println!(
                    "Attempts: {}, rejected_collision={}, rejected_distance_constraint={}, rejected_pair_distance_constraint={}, rejected_pair_centroid_distance_constraint={}, rejected_geometry_duplicate={}",
                    result.attempts,
                    result.rejected_collisions,
                    result.rejected_distance_constraints,
                    result.rejected_pair_distance_constraints,
                    result.rejected_pair_centroid_distance_constraints,
                    result.rejected_geometry_duplicates
                );
                if result.partial {
                    println!(
                        "Partial output: accepted {} of {} requested frame(s)",
                        result.frame_count, result.requested_count
                    );
                }
                if result.dry_run {
                    println!(
                        "Dry run only; genmer output would write {}",
                        result.output_path.display()
                    );
                    if result.report_path.is_some() {
                        print!("{}", genmer_report_text(&result));
                    }
                } else {
                    println!("Wrote {}", result.output_path.display());
                    if let Some(path) = result.report_path {
                        println!("Wrote report {}", path.display());
                    }
                }
            }
        }
    }
    Ok(())
}

fn cmd_thermo(args: &[String]) -> Result<()> {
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

fn cmd_isostat(args: &[String]) -> Result<()> {
    let (input, output, report_output, options, quiet, dry_run) = parse_isostat_args(args)?;
    if dry_run {
        if !quiet {
            print_isostat_plan(&input, &output, report_output.as_deref(), &options);
            println!("Dry run only; no isostat output was written.");
        }
        return Ok(());
    }
    let result = run_isostat(&input, &output, &options)?;
    write_optional_report(&report_output, &result, &input, &output, quiet)?;
    if !quiet {
        print!("{}", summary_table(&result));
        println!("\nWrote {}", output.display());
    }
    Ok(())
}

fn write_optional_report(
    report_output: &Option<PathBuf>,
    result: &sayuki_clus::isostat::IsostatResult,
    input: &std::path::Path,
    output: &std::path::Path,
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

fn cmd_run(args: &[String]) -> Result<()> {
    let (options, quiet) = parse_run_args(args)?;
    if options.dry_run {
        let plans = plan_batch(&options)?;
        print!("{}", plan_table(&plans));
        print!("{}", scheduler_plan_table(&options, &plans)?);
        println!("Dry run only; no frame directories were created and no commands were executed.");
        return Ok(());
    }
    let result = run_batch_detailed(&options)?;
    if !quiet {
        print_run_batch_result(&result, &options);
    }
    Ok(())
}

fn print_run_batch_result(result: &sayuki_clus::run::RunBatchResult, options: &RunOptions) {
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
            println!(
                "After the array finishes, collect with: sayukiclus run --scheduler {} --scheduler-collect --workdir {} -i {} -o {}",
                options.scheduler.as_str(),
                result.work_root.display(),
                options.input_path.display(),
                options.output_path.display()
            );
        }
    }
}

fn cmd_sample(args: &[String]) -> Result<()> {
    let (options, quiet) = parse_sample_args(args)?;
    if options.dry_run {
        let plan = plan_sample(&options)?;
        print!("{}", sample_plan_table(&plan));
        println!("Dry run only; no sample directory was created and no command was executed.");
        return Ok(());
    }
    let result = run_sample(&options)?;
    if !quiet {
        println!("Sampled {} frame(s)", result.frame_count);
        if result.reused {
            println!(
                "Reused existing CREST output in {}",
                result.workdir.display()
            );
        }
        println!("Workdir {}", result.workdir.display());
        println!("Wrote {}", result.output_path.display());
        print_sample_split_outputs(&result.split_outputs);
    }
    Ok(())
}

fn print_sample_split_outputs(outputs: &[sayuki_clus::sample::SampleSplitOutput]) {
    for output in outputs {
        println!("Wrote {} {}", output.kind.as_str(), output.path.display());
    }
}

fn print_isostat_plan(
    input: &std::path::Path,
    output: &std::path::Path,
    report_output: Option<&std::path::Path>,
    options: &IsostatOptions,
) {
    println!(
        "Dry run: isostat would read {} and write {}",
        input.display(),
        output.display()
    );
    println!(
        "Isostat thresholds: geometry={} Angstrom, energy={} kcal/mol, T={} K",
        options.geom_threshold, options.energy_threshold_kcal, options.temperature
    );
    println!("Isostat mode: {}", options.mode.as_str());
    if let Some(window) = options.energy_window_kcal {
        println!("Isostat energy window: {} kcal/mol", window);
    }
    if let Some(threshold) = options.rmsd_threshold_angstrom {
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
    if let Some(threshold) = options.rotational_threshold {
        println!("Isostat rotational threshold: {}", threshold);
    }
    if let Some(threshold) = options.boltzmann_threshold {
        println!("Isostat Boltzmann threshold: {}", threshold);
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
}

fn cmd_workflow(args: &[String]) -> Result<()> {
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
            if workflow.run_options.scheduler != sayuki_clus::run::RunScheduler::Local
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

fn cmd_inspect(args: &[String]) -> Result<()> {
    let (path, failed_only) = parse_inspect_args(args)?;
    let summary = inspect_run(path)?;
    print!("{}", inspect_table(&summary, failed_only));
    Ok(())
}

fn doctor_check(
    status: CheckStatus,
    name: impl Into<String>,
    detail: impl Into<String>,
) -> DoctorCheck {
    DoctorCheck {
        status,
        name: name.into(),
        detail: detail.into(),
    }
}

fn normalize_project_path(path: PathBuf) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => normalized.push(".."),
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn project_resolve_path(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        normalize_project_path(path.to_path_buf())
    } else {
        normalize_project_path(root.join(path))
    }
}

fn stage_check_name(stage: &ProjectStage) -> String {
    format!("stage:{}", stage.name)
}

#[derive(Clone, Debug)]
struct ProjectSpinSnapshot {
    stage: String,
    source: String,
    charge: Option<i32>,
    multiplicity: Option<i32>,
    uhf: Option<i32>,
}

impl ProjectSpinSnapshot {
    fn label(&self) -> String {
        format!("{} {}", self.stage, self.source)
    }

    fn effective_multiplicity(&self) -> Option<i32> {
        self.multiplicity.or_else(|| self.uhf.map(|uhf| uhf + 1))
    }

    fn effective_uhf(&self) -> Option<i32> {
        self.uhf.or_else(|| {
            self.multiplicity
                .map(|multiplicity| (multiplicity - 1).max(0))
        })
    }
}

#[derive(Clone, Debug)]
struct ProjectProducedInfo {
    path: PathBuf,
    stage: String,
    source: String,
    optfreq_backend: Option<String>,
}

#[derive(Clone, Debug)]
struct ProjectOutputContext {
    source: String,
    optfreq_backend: Option<String>,
}

fn project_doctor_checks(project_path: &Path) -> Vec<DoctorCheck> {
    let mut checks = Vec::new();
    let project = match load_project(project_path) {
        Ok(project) => {
            checks.push(doctor_check(
                CheckStatus::Ok,
                "project",
                format!(
                    "loaded {} with {} stage(s)",
                    project.path.display(),
                    project.stages.len()
                ),
            ));
            project
        }
        Err(err) => {
            checks.push(doctor_check(
                CheckStatus::Fail,
                "project",
                format!("could not load {}: {}", project_path.display(), err),
            ));
            return checks;
        }
    };

    let mut produced = BTreeSet::new();
    let mut produced_infos = Vec::new();
    let mut spin_snapshots = Vec::new();
    for stage in &project.stages {
        let config_path = project_resolve_path(&project.root_dir, &stage.config_path);
        if !config_path.is_file() {
            checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!("config not found: {}", config_path.display()),
            ));
            continue;
        }
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("config {}", config_path.display()),
        ));
        let config = match SayukiConfig::load(&config_path) {
            Ok(config) => config,
            Err(err) => {
                checks.push(doctor_check(
                    CheckStatus::Fail,
                    stage_check_name(stage),
                    format!("config parse failed: {}", err),
                ));
                continue;
            }
        };
        let mut stage_outputs = Vec::new();
        if let Err(err) = project_stage_doctor_checks(
            &project.root_dir,
            stage,
            &config,
            &produced,
            &produced_infos,
            &mut stage_outputs,
            &mut checks,
        ) {
            checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                err.to_string(),
            ));
        }
        match project_stage_spin_snapshot(&project.root_dir, stage, &config) {
            Ok(Some(snapshot)) => spin_snapshots.push(snapshot),
            Ok(None) => {}
            Err(err) => checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                err.to_string(),
            )),
        }
        let output_context = match project_stage_output_context(&project.root_dir, stage, &config) {
            Ok(context) => context,
            Err(err) => {
                checks.push(doctor_check(
                    CheckStatus::Fail,
                    stage_check_name(stage),
                    err.to_string(),
                ));
                ProjectOutputContext {
                    source: stage.command.clone(),
                    optfreq_backend: None,
                }
            }
        };
        for output in stage_outputs {
            produced.insert(output.clone());
            produced_infos.push(ProjectProducedInfo {
                path: output,
                stage: stage.name.clone(),
                source: output_context.source.clone(),
                optfreq_backend: output_context.optfreq_backend.clone(),
            });
        }
    }
    check_project_spin_consistency(&spin_snapshots, &mut checks);
    checks
}

fn project_stage_output_context(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
) -> Result<ProjectOutputContext> {
    let command = stage.command.split_whitespace().collect::<Vec<_>>();
    if command.as_slice() != ["workflow"] {
        return Ok(ProjectOutputContext {
            source: stage.command.clone(),
            optfreq_backend: None,
        });
    }
    let source = config
        .workflow_source()?
        .as_deref()
        .map(parse_workflow_source)
        .transpose()?
        .unwrap_or(WorkflowSource::Run);
    match source {
        WorkflowSource::Run => {
            let mut options = RunOptions::default();
            config.apply_run(&mut options)?;
            let optfreq_backend = run_optfreq_backend(root, stage, &options);
            Ok(ProjectOutputContext {
                source: format!("workflow run.{}", options.backend.as_str()),
                optfreq_backend,
            })
        }
        WorkflowSource::Sample => Ok(ProjectOutputContext {
            source: "workflow sample".to_string(),
            optfreq_backend: None,
        }),
        WorkflowSource::Thermo => Ok(ProjectOutputContext {
            source: "workflow thermo".to_string(),
            optfreq_backend: None,
        }),
        WorkflowSource::Isostat => Ok(ProjectOutputContext {
            source: "workflow isostat".to_string(),
            optfreq_backend: None,
        }),
    }
}

fn project_stage_spin_snapshot(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
) -> Result<Option<ProjectSpinSnapshot>> {
    if stage
        .command
        .split_whitespace()
        .collect::<Vec<_>>()
        .as_slice()
        != ["workflow"]
    {
        return Ok(None);
    }
    let source = config
        .workflow_source()?
        .as_deref()
        .map(parse_workflow_source)
        .transpose()?
        .unwrap_or(WorkflowSource::Run);
    match source {
        WorkflowSource::Run => {
            let mut options = RunOptions::default();
            config.apply_run(&mut options)?;
            if options.charge.is_none() && options.multiplicity.is_none() && options.uhf.is_none() {
                return Ok(None);
            }
            Ok(Some(ProjectSpinSnapshot {
                stage: stage.name.clone(),
                source: format!("run.{}", options.backend.as_str()),
                charge: options.charge,
                multiplicity: options.multiplicity,
                uhf: options.uhf,
            }))
        }
        WorkflowSource::Sample => {
            let mut options = SampleOptions::default();
            config.apply_sample(&mut options)?;
            let mut charge = options.charge;
            let mut uhf = options.uhf;
            let mut source = format!("sample.{}", options.engine.as_str());
            if options.engine == SampleEngine::Crest {
                if let Some(path) = options.crest_input.as_deref() {
                    let resolved = project_resolve_path(root, path);
                    if let Ok(text) = fs::read_to_string(&resolved) {
                        if charge.is_none() {
                            charge = crest_toml_i32_value(&text, &["chrg", "charge"]);
                        }
                        if uhf.is_none() {
                            uhf = crest_toml_i32_value(&text, &["uhf"]);
                        }
                        if charge.is_some() || uhf.is_some() {
                            source = "sample.crest TOML".to_string();
                        }
                    }
                }
            }
            if charge.is_none() && uhf.is_none() {
                return Ok(None);
            }
            Ok(Some(ProjectSpinSnapshot {
                stage: stage.name.clone(),
                source,
                charge,
                multiplicity: None,
                uhf,
            }))
        }
        WorkflowSource::Thermo | WorkflowSource::Isostat => Ok(None),
    }
}

fn check_project_spin_consistency(
    snapshots: &[ProjectSpinSnapshot],
    checks: &mut Vec<DoctorCheck>,
) {
    check_project_spin_key(
        "charge",
        snapshots
            .iter()
            .filter_map(|snapshot| snapshot.charge.map(|value| (snapshot.label(), value)))
            .collect(),
        checks,
    );
    check_project_spin_key(
        "multiplicity",
        snapshots
            .iter()
            .filter_map(|snapshot| {
                snapshot
                    .effective_multiplicity()
                    .map(|value| (snapshot.label(), value))
            })
            .collect(),
        checks,
    );
    check_project_spin_key(
        "uhf",
        snapshots
            .iter()
            .filter_map(|snapshot| {
                snapshot
                    .effective_uhf()
                    .map(|value| (snapshot.label(), value))
            })
            .collect(),
        checks,
    );
}

fn check_project_spin_key(key: &str, values: Vec<(String, i32)>, checks: &mut Vec<DoctorCheck>) {
    if values.len() < 2 {
        return;
    }
    let first = values[0].1;
    let detail = values
        .iter()
        .map(|(label, value)| format!("{}={}", label, value))
        .collect::<Vec<_>>()
        .join(", ");
    if values.iter().all(|(_, value)| *value == first) {
        checks.push(doctor_check(
            CheckStatus::Ok,
            "project-spin",
            format!("{} consistent: {}", key, detail),
        ));
    } else {
        checks.push(doctor_check(
            CheckStatus::Fail,
            "project-spin",
            format!("{} mismatch across stages: {}", key, detail),
        ));
    }
}

fn project_stage_doctor_checks(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
    produced: &BTreeSet<PathBuf>,
    produced_infos: &[ProjectProducedInfo],
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let command = stage.command.split_whitespace().collect::<Vec<_>>();
    match command.as_slice() {
        ["workflow"] => check_project_workflow_stage(
            root,
            stage,
            config,
            produced,
            produced_infos,
            outputs,
            checks,
        ),
        ["thermo", "combine"] | ["shermo", "combine"] => {
            check_project_thermo_combine_stage(root, stage, config, produced, outputs, checks)
        }
        ["thermo", engine] | ["shermo", engine] => {
            parse_thermo_engine(engine)?;
            check_project_thermo_stage(root, stage, config, produced, outputs, checks)
        }
        ["isostat"] => check_project_isostat_stage(root, stage, config, produced, outputs, checks),
        ["generate", subcommand] => {
            check_project_generate_stage(root, stage, subcommand, config, produced, outputs, checks)
        }
        _ => {
            checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!("unsupported stage command '{}'", stage.command),
            ));
            Ok(())
        }
    }
}

fn check_project_generate_stage(
    root: &Path,
    stage: &ProjectStage,
    subcommand: &str,
    config: &SayukiConfig,
    produced: &BTreeSet<PathBuf>,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    match subcommand {
        "gentor" | "torsion" | "torsions" => {
            let mut options = GentorOptions::default();
            config.apply_gentor(&mut options)?;
            check_project_input(
                root,
                stage,
                "gentor input",
                &options.input_path,
                produced,
                checks,
            );
            if options.torsions.is_empty() && !options.auto_torsions {
                checks.push(doctor_check(
                    CheckStatus::Fail,
                    stage_check_name(stage),
                    "gentor needs [gentor].torsions or auto_torsions = true",
                ));
            } else {
                checks.push(doctor_check(
                    CheckStatus::Ok,
                    stage_check_name(stage),
                    "gentor torsion source is configured",
                ));
            }
            add_project_output(
                root,
                stage,
                "generator_output",
                options.output_path,
                outputs,
                checks,
            );
            if let Some(path) = options.report_path {
                add_project_output(root, stage, "generator_report", path, outputs, checks);
            }
        }
        "genmer" | "cluster" | "assemble" => {
            let mut options = GenmerOptions::default();
            config.apply_genmer(&mut options)?;
            if options.fragments.is_empty() {
                checks.push(doctor_check(
                    CheckStatus::Fail,
                    stage_check_name(stage),
                    "genmer needs at least one [genmer].fragments entry",
                ));
            }
            for (idx, fragment) in options.fragments.iter().enumerate() {
                check_project_input(
                    root,
                    stage,
                    &format!("genmer fragment {}", idx + 1),
                    &fragment.path,
                    produced,
                    checks,
                );
            }
            add_project_output(
                root,
                stage,
                "generator_output",
                options.output_path,
                outputs,
                checks,
            );
            if let Some(path) = options.report_path {
                add_project_output(root, stage, "generator_report", path, outputs, checks);
            }
        }
        other => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!("unsupported generate subcommand '{}'", other),
        )),
    }
    Ok(())
}

fn check_project_workflow_stage(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
    produced: &BTreeSet<PathBuf>,
    produced_infos: &[ProjectProducedInfo],
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let source = config
        .workflow_source()?
        .as_deref()
        .map(parse_workflow_source)
        .transpose()?
        .unwrap_or(WorkflowSource::Run);
    let mut iso_options = IsostatOptions::default();
    config.apply_isostat(&mut iso_options)?;
    if let Some(path) = iso_options.topology_reference_path.as_deref() {
        check_project_existing_file(root, stage, "topology_reference", path, checks);
    }
    match source {
        WorkflowSource::Run => {
            let mut run_options = RunOptions::default();
            config.apply_run(&mut run_options)?;
            check_project_input(
                root,
                stage,
                "input",
                &run_options.input_path,
                produced,
                checks,
            );
            check_run_auxiliary_files(root, stage, &run_options, checks);
            check_orca_single_point_input(root, stage, &run_options, produced_infos, checks);
            add_project_output(
                root,
                stage,
                "isomers_output",
                workflow_isomers_output(config, run_options.output_path)?,
                outputs,
                checks,
            );
            add_project_output(
                root,
                stage,
                "cluster_output",
                workflow_cluster_output(config)?,
                outputs,
                checks,
            );
            if let Some(work_root) = run_options.work_root {
                add_project_output(root, stage, "workdir", work_root, outputs, checks);
            }
        }
        WorkflowSource::Sample => {
            let mut sample_options = SampleOptions::default();
            config.apply_sample(&mut sample_options)?;
            check_project_input(
                root,
                stage,
                "sample input",
                &sample_options.input_path,
                produced,
                checks,
            );
            check_sample_auxiliary_files(root, stage, &sample_options, checks);
            add_project_output(
                root,
                stage,
                "sample_output",
                workflow_sample_output(config, sample_options.output_path)?,
                outputs,
                checks,
            );
            add_project_output(
                root,
                stage,
                "cluster_output",
                workflow_cluster_output(config)?,
                outputs,
                checks,
            );
            if let Some(path) = sample_options.conformers_output_path {
                add_project_output(root, stage, "conformers_output", path, outputs, checks);
            }
            if let Some(path) = sample_options.rotamers_output_path {
                add_project_output(root, stage, "rotamers_output", path, outputs, checks);
            }
            if let Some(work_root) = sample_options.work_root {
                add_project_output(root, stage, "workdir", work_root, outputs, checks);
            }
        }
        WorkflowSource::Thermo => {
            let mut thermo_options = ThermoOptions::default();
            config.apply_thermo(&mut thermo_options)?;
            check_project_input(
                root,
                stage,
                "thermo input",
                &thermo_options.input_path,
                produced,
                checks,
            );
            check_project_input(
                root,
                stage,
                "thermo workdir",
                &thermo_options.work_root,
                produced,
                checks,
            );
            add_project_output(
                root,
                stage,
                "thermo_output",
                workflow_isomers_output(config, thermo_options.output_path)?,
                outputs,
                checks,
            );
            add_project_output(
                root,
                stage,
                "cluster_output",
                workflow_cluster_output(config)?,
                outputs,
                checks,
            );
        }
        WorkflowSource::Isostat => {
            let input = config
                .workflow_isomers_output()?
                .or(config.isostat_input()?)
                .unwrap_or_else(|| PathBuf::from("isomers.xyz"));
            check_project_input(root, stage, "isostat input", &input, produced, checks);
            add_project_output(
                root,
                stage,
                "cluster_output",
                workflow_cluster_output(config)?,
                outputs,
                checks,
            );
        }
    }
    Ok(())
}

fn check_project_thermo_stage(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
    produced: &BTreeSet<PathBuf>,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let mut thermo_options = ThermoOptions::default();
    config.apply_thermo(&mut thermo_options)?;
    check_project_input(
        root,
        stage,
        "thermo input",
        &thermo_options.input_path,
        produced,
        checks,
    );
    check_project_input(
        root,
        stage,
        "thermo workdir",
        &thermo_options.work_root,
        produced,
        checks,
    );
    add_project_output(
        root,
        stage,
        "thermo_output",
        thermo_options.output_path,
        outputs,
        checks,
    );
    Ok(())
}

fn check_project_thermo_combine_stage(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
    produced: &BTreeSet<PathBuf>,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let mut options = ThermoCombineOptions::default();
    config.apply_thermo_combine(&mut options)?;
    check_project_input(
        root,
        stage,
        "sp input",
        &options.input_path,
        produced,
        checks,
    );
    check_project_input(
        root,
        stage,
        "corrections",
        &options.correction_path,
        produced,
        checks,
    );
    add_project_output(
        root,
        stage,
        "combine_output",
        options.output_path,
        outputs,
        checks,
    );
    Ok(())
}

fn check_project_isostat_stage(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
    produced: &BTreeSet<PathBuf>,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let mut options = IsostatOptions::default();
    config.apply_isostat(&mut options)?;
    let input = config
        .isostat_input()?
        .unwrap_or_else(|| PathBuf::from("isomers.xyz"));
    check_project_input(root, stage, "isostat input", &input, produced, checks);
    if let Some(path) = options.topology_reference_path.as_deref() {
        check_project_existing_file(root, stage, "topology_reference", path, checks);
    }
    add_project_output(
        root,
        stage,
        "isostat output",
        config
            .isostat_output()?
            .unwrap_or_else(|| PathBuf::from("cluster.xyz")),
        outputs,
        checks,
    );
    Ok(())
}

fn workflow_cluster_output(config: &SayukiConfig) -> Result<PathBuf> {
    Ok(config
        .workflow_output()?
        .or(config.isostat_output()?)
        .unwrap_or_else(|| PathBuf::from("cluster.xyz")))
}

fn workflow_isomers_output(config: &SayukiConfig, default: PathBuf) -> Result<PathBuf> {
    Ok(config.workflow_isomers_output()?.unwrap_or(default))
}

fn workflow_sample_output(config: &SayukiConfig, default: PathBuf) -> Result<PathBuf> {
    Ok(config.workflow_sample_output()?.unwrap_or(default))
}

fn check_project_input(
    root: &Path,
    stage: &ProjectStage,
    label: &str,
    path: &Path,
    produced: &BTreeSet<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) {
    let resolved = project_resolve_path(root, path);
    if resolved.exists() {
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("{} exists: {}", label, resolved.display()),
        ));
    } else if produced.contains(&resolved) {
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "{} linked from earlier stage: {}",
                label,
                resolved.display()
            ),
        ));
    } else {
        checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "{} not found and no earlier stage produces it: {}",
                label,
                resolved.display()
            ),
        ));
    }
}

fn check_project_existing_file(
    root: &Path,
    stage: &ProjectStage,
    label: &str,
    path: &Path,
    checks: &mut Vec<DoctorCheck>,
) {
    let resolved = project_resolve_path(root, path);
    if resolved.is_file() {
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("{} file: {}", label, resolved.display()),
        ));
    } else {
        checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!("{} file not found: {}", label, resolved.display()),
        ));
    }
}

fn add_project_output(
    root: &Path,
    stage: &ProjectStage,
    label: &str,
    path: PathBuf,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) {
    let resolved = project_resolve_path(root, &path);
    checks.push(doctor_check(
        CheckStatus::Ok,
        stage_check_name(stage),
        format!("{} will write: {}", label, resolved.display()),
    ));
    outputs.push(resolved);
}

fn check_run_auxiliary_files(
    root: &Path,
    stage: &ProjectStage,
    options: &RunOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    if let Some(path) = options.xtb_input.as_deref() {
        check_project_existing_file(root, stage, "xtb input", path, checks);
    }
    if let Some(path) = options.orca_template.as_deref() {
        check_project_existing_file(root, stage, "orca template", path, checks);
    }
    if let Some(path) = options.gaussian_template.as_deref() {
        check_project_existing_file(root, stage, "gaussian template", path, checks);
    }
    if let Some(path) = options.ase_script.as_deref() {
        check_project_existing_file(root, stage, "ase script", path, checks);
    }
    check_run_resource_settings(root, stage, options, checks);
}

fn check_sample_auxiliary_files(
    root: &Path,
    stage: &ProjectStage,
    options: &SampleOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    if let Some(path) = options.crest_input.as_deref() {
        check_project_existing_file(root, stage, "crest input", path, checks);
    }
    if let Some(path) = options.crest_cinp.as_deref() {
        check_project_existing_file(root, stage, "crest constraint", path, checks);
    }
    if let Some(path) = options.ase_script.as_deref() {
        check_project_existing_file(root, stage, "ase sample script", path, checks);
    }
    check_sample_crest_overrides(root, stage, options, checks);
}

fn check_sample_crest_overrides(
    root: &Path,
    stage: &ProjectStage,
    options: &SampleOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    if options.engine != SampleEngine::Crest {
        return;
    }
    let Some(path) = options.crest_input.as_deref() else {
        if options.charge.is_some() || options.uhf.is_some() {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                "CREST charge/uhf are supplied by [sample] command-line options",
            ));
        }
        return;
    };
    let resolved = project_resolve_path(root, path);
    let Ok(text) = fs::read_to_string(&resolved) else {
        return;
    };
    let crest_chrg = crest_toml_i32_value(&text, &["chrg", "charge"]);
    let crest_uhf = crest_toml_i32_value(&text, &["uhf"]);
    check_crest_override_value(stage, "chrg", options.charge, crest_chrg, checks);
    check_crest_override_value(stage, "uhf", options.uhf, crest_uhf, checks);
}

fn check_crest_override_value(
    stage: &ProjectStage,
    key: &str,
    sample_value: Option<i32>,
    crest_value: Option<i32>,
    checks: &mut Vec<DoctorCheck>,
) {
    match (sample_value, crest_value) {
        (Some(sample), Some(crest)) if sample == crest => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("CREST TOML {}={} matches [sample] override", key, crest),
        )),
        (Some(sample), Some(crest)) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "[sample].{}={} overrides CREST TOML {}={}",
                if key == "chrg" { "charge" } else { key },
                sample,
                key,
                crest
            ),
        )),
        (Some(sample), None) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "CREST {}={} is supplied by [sample]",
                if key == "chrg" { "charge" } else { key },
                sample
            ),
        )),
        (None, Some(crest)) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("CREST TOML {}={} is used", key, crest),
        )),
        (None, None) => {}
    }
}

fn crest_toml_i32_value(text: &str, keys: &[&str]) -> Option<i32> {
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if !keys
            .iter()
            .any(|candidate| key.eq_ignore_ascii_case(candidate))
        {
            continue;
        }
        let value = value.trim().trim_matches('"').trim_matches('\'');
        if let Ok(parsed) = value.parse::<i32>() {
            return Some(parsed);
        }
    }
    None
}

fn check_run_resource_settings(
    root: &Path,
    stage: &ProjectStage,
    options: &RunOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    match options.backend {
        RunBackend::Gaussian => check_gaussian_resource_settings(root, stage, options, checks),
        RunBackend::Orca => check_orca_resource_settings(root, stage, options, checks),
        _ => {}
    }
}

fn check_orca_single_point_input(
    root: &Path,
    stage: &ProjectStage,
    options: &RunOptions,
    produced_infos: &[ProjectProducedInfo],
    checks: &mut Vec<DoctorCheck>,
) {
    if options.backend != RunBackend::Orca || !orca_stage_looks_like_single_point(root, options) {
        return;
    }
    let input = project_resolve_path(root, &options.input_path);
    let Some(producer) = produced_infos.iter().find(|info| info.path == input) else {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "ORCA single-point input is not produced by an earlier optfreq stage: {}",
                input.display()
            ),
        ));
        return;
    };
    if let Some(backend) = producer.optfreq_backend.as_deref() {
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "ORCA single-point input comes from {} optfreq stage {}: {}",
                backend,
                producer.stage,
                input.display()
            ),
        ));
    } else {
        checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "ORCA single-point input comes from {} ({}) instead of optfreq geometry: {}",
                producer.stage,
                producer.source,
                input.display()
            ),
        ));
    }
}

fn run_optfreq_backend(root: &Path, stage: &ProjectStage, options: &RunOptions) -> Option<String> {
    let text = match options.backend {
        RunBackend::Gaussian => gaussian_stage_text(root, stage, options),
        RunBackend::Orca => orca_stage_text(root, options),
        _ => return None,
    };
    if stage_text_looks_like_optfreq(&text) {
        Some(options.backend.as_str().to_string())
    } else {
        None
    }
}

fn gaussian_stage_text(root: &Path, stage: &ProjectStage, options: &RunOptions) -> String {
    let mut text = format!(
        "{} {} {}",
        stage.name,
        stage.config_path.display(),
        options.gaussian_route
    );
    if let Some(template_path) = options.gaussian_template.as_deref() {
        let resolved = project_resolve_path(root, template_path);
        if let Ok(template) = fs::read_to_string(resolved) {
            text.push('\n');
            text.push_str(&template);
        }
    }
    text
}

fn orca_stage_text(root: &Path, options: &RunOptions) -> String {
    if let Some(template_path) = options.orca_template.as_deref() {
        let resolved = project_resolve_path(root, template_path);
        if let Ok(template) = fs::read_to_string(resolved) {
            return template;
        }
    }
    format!("{}\n{}", options.orca_keywords, options.orca_blocks)
}

fn stage_text_looks_like_optfreq(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("optfreq") || (stage_text_has_opt(&lower) && stage_text_has_freq(&lower))
}

fn orca_stage_looks_like_single_point(root: &Path, options: &RunOptions) -> bool {
    let text = orca_stage_text(root, options).to_ascii_lowercase();
    !stage_text_has_opt(&text) && !stage_text_has_freq(&text)
}

fn stage_text_has_opt(lower_text: &str) -> bool {
    lower_text.contains("opt")
}

fn stage_text_has_freq(lower_text: &str) -> bool {
    lower_text.contains("freq")
}

fn check_gaussian_resource_settings(
    root: &Path,
    stage: &ProjectStage,
    options: &RunOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    let template = options
        .gaussian_template
        .as_deref()
        .and_then(|path| read_project_template(root, path, stage, "gaussian template", checks));
    if let Some(template) = template.as_deref() {
        check_gaussian_nproc_template(stage, options, template, checks);
        check_gaussian_mem_template(stage, options, template, checks);
        check_gaussian_scheduler_memory(
            stage,
            options,
            gaussian_link0_value(template, &["mem"]).as_deref(),
            checks,
        );
    } else {
        if let Some(nproc) = options.gaussian_nprocshared {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("generated Gaussian input writes %NProcShared={}", nproc),
            ));
        }
        if let Some(mem) = options.gaussian_mem.as_deref() {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("generated Gaussian input writes %Mem={}", mem),
            ));
        }
        check_gaussian_scheduler_memory(stage, options, None, checks);
    }
    check_gaussian_genecp_template(stage, options, template.as_deref(), checks);
}

fn check_gaussian_nproc_template(
    stage: &ProjectStage,
    options: &RunOptions,
    template: &str,
    checks: &mut Vec<DoctorCheck>,
) {
    let marker = template_contains_marker(template, "nprocshared")
        || template_contains_marker(template, "nproc");
    let literal = gaussian_link0_value(template, &["nprocshared", "nproc"]);
    match (options.gaussian_nprocshared, marker, literal.as_deref()) {
        (Some(nproc), true, _) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("Gaussian %NProc uses template core placeholder = {}", nproc),
        )),
        (Some(nproc), false, Some(raw)) => match raw.trim().parse::<usize>() {
            Ok(literal) if literal == nproc => checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("Gaussian template literal %NProc={} matches config", literal),
            )),
            Ok(_) => checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!(
                    "Gaussian template literal %NProc={} differs from configured {}; use {{nproc}}/{{nprocshared}} or make them equal",
                    raw.trim(),
                    nproc
                ),
            )),
            Err(_) => checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!(
                    "Gaussian template literal %NProc={} is not a valid core count",
                    raw.trim()
                ),
            )),
        },
        (Some(nproc), false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "Gaussian nprocshared={} is configured, but template has no {{nproc}}/{{nprocshared}} or %NProc/%NProcShared",
                nproc
            ),
        )),
        (None, true, _) => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            "Gaussian template uses {nproc}/{nprocshared}, but no cores_per_job or gaussian.nprocshared is configured",
        )),
        (None, false, Some(raw)) => match raw.trim().parse::<usize>() {
            Ok(_) => checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("Gaussian template uses literal %NProc={}", raw.trim()),
            )),
            Err(_) => checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!(
                    "Gaussian template literal %NProc={} is not a valid core count",
                    raw.trim()
                ),
            )),
        },
        (None, false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            "Gaussian input has no %NProc/%NProcShared; it will use Gaussian defaults",
        )),
    }
}

fn check_gaussian_mem_template(
    stage: &ProjectStage,
    options: &RunOptions,
    template: &str,
    checks: &mut Vec<DoctorCheck>,
) {
    let marker = template_contains_marker(template, "mem");
    let literal = gaussian_link0_value(template, &["mem"]);
    match (options.gaussian_mem.as_deref(), marker, literal) {
        (Some(mem), true, _) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("Gaussian %Mem uses {{mem}} = {}", mem),
        )),
        (Some(mem), false, Some(literal)) if memory_values_match(mem, &literal) => {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("Gaussian template literal %Mem={} matches config", literal.trim()),
            ))
        }
        (Some(mem), false, Some(literal)) => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "Gaussian template literal %Mem={} differs from gaussian.mem={}; use {{mem}} or make them equal",
                literal.trim(),
                mem
            ),
        )),
        (Some(mem), false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "gaussian.mem={} is configured, but template has no {{mem}} or %Mem",
                mem
            ),
        )),
        (None, true, _) => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            "Gaussian template uses {mem}, but gaussian.mem is not configured",
        )),
        (None, false, Some(literal)) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("Gaussian template uses literal %Mem={}", literal.trim()),
        )),
        (None, false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            "Gaussian input has no %Mem; it will use Gaussian defaults",
        )),
    }
}

fn check_gaussian_scheduler_memory(
    stage: &ProjectStage,
    options: &RunOptions,
    template_mem: Option<&str>,
    checks: &mut Vec<DoctorCheck>,
) {
    let Some(scheduler_mem) = options.scheduler_mem.as_deref() else {
        return;
    };
    let Some(gaussian_mem) = options.gaussian_mem.as_deref().or(template_mem) else {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "scheduler memory is {}, but Gaussian %Mem is not configured",
                scheduler_mem
            ),
        ));
        return;
    };
    match (
        parse_memory_mb(gaussian_mem),
        parse_memory_mb(scheduler_mem),
    ) {
        (Some(gmem), Some(smem)) if gmem > smem => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "Gaussian %Mem={} exceeds scheduler memory {}",
                gaussian_mem, scheduler_mem
            ),
        )),
        (Some(_), Some(_)) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "Gaussian %Mem={} is within scheduler memory {}",
                gaussian_mem, scheduler_mem
            ),
        )),
        _ => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "Gaussian memory configured as %Mem={} with scheduler memory {}",
                gaussian_mem, scheduler_mem
            ),
        )),
    }
}

fn check_gaussian_genecp_template(
    stage: &ProjectStage,
    options: &RunOptions,
    template: Option<&str>,
    checks: &mut Vec<DoctorCheck>,
) {
    if !gaussian_uses_genecp(options, template) {
        return;
    }
    let section_text = gaussian_genecp_section_text(options, template);
    if section_text.trim().is_empty() {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            "Gaussian GenECP route detected, but no extra_sections or static basis/ECP section was found",
        ));
        return;
    }
    let groups = gaussian_sdd_or_ecp_groups(&section_text);
    if groups.is_empty() {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            "Gaussian GenECP route detected, but no SDD/ECP element group was recognized",
        ));
        return;
    }
    let mut light = BTreeSet::new();
    for group in groups {
        for symbol in group {
            if is_period_1_to_3(&symbol) {
                light.insert(symbol);
            }
        }
    }
    if light.is_empty() {
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            "Gaussian GenECP SDD/ECP groups contain only period >= 4 elements",
        ));
    } else {
        checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "Gaussian GenECP SDD/ECP group includes 1-3 period element(s): {}",
                light.into_iter().collect::<Vec<_>>().join(", ")
            ),
        ));
    }
}

fn gaussian_uses_genecp(options: &RunOptions, template: Option<&str>) -> bool {
    options
        .gaussian_route
        .to_ascii_lowercase()
        .contains("genecp")
        || template
            .map(|text| text.to_ascii_lowercase().contains("genecp"))
            .unwrap_or(false)
}

fn gaussian_genecp_section_text(options: &RunOptions, template: Option<&str>) -> String {
    let mut text = String::new();
    let extra_sections = options.gaussian_extra_sections.trim();
    if !extra_sections.is_empty() {
        text.push_str(extra_sections);
        text.push('\n');
    }
    if let Some(template) = template {
        if let Some((_, after_coordinates)) = template.split_once("{coordinates}") {
            let static_sections = after_coordinates.replace("{extra_sections}", "");
            let static_sections = static_sections.trim();
            if !static_sections.is_empty() {
                text.push_str(static_sections);
                text.push('\n');
            }
        }
    }
    text
}

fn gaussian_sdd_or_ecp_groups(text: &str) -> Vec<Vec<String>> {
    let mut groups = Vec::new();
    let mut current_symbols: Option<Vec<String>> = None;
    let mut current_block = Vec::new();
    for line in text.lines() {
        if let Some(symbols) = gaussian_element_group_header(line) {
            flush_gaussian_genecp_group(&mut groups, &mut current_symbols, &mut current_block);
            current_symbols = Some(symbols);
        } else if current_symbols.is_some() {
            current_block.push(line.to_string());
        }
    }
    flush_gaussian_genecp_group(&mut groups, &mut current_symbols, &mut current_block);
    groups
}

fn flush_gaussian_genecp_group(
    groups: &mut Vec<Vec<String>>,
    current_symbols: &mut Option<Vec<String>>,
    current_block: &mut Vec<String>,
) {
    let Some(symbols) = current_symbols.take() else {
        return;
    };
    if gaussian_block_uses_sdd_or_ecp(current_block) {
        groups.push(symbols);
    }
    current_block.clear();
}

fn gaussian_block_uses_sdd_or_ecp(lines: &[String]) -> bool {
    let joined = lines.join(" ");
    joined
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .any(|token| token.eq_ignore_ascii_case("sdd") || token.eq_ignore_ascii_case("ecp"))
}

fn gaussian_element_group_header(line: &str) -> Option<Vec<String>> {
    let tokens = line.split_whitespace().collect::<Vec<_>>();
    if tokens.len() < 2 || tokens.last().copied() != Some("0") {
        return None;
    }
    let mut symbols = Vec::new();
    for token in &tokens[..tokens.len() - 1] {
        let symbol = normalize_known_element_symbol(token)?;
        symbols.push(symbol);
    }
    Some(symbols)
}

fn normalize_known_element_symbol(raw: &str) -> Option<String> {
    let cleaned = raw.trim_matches(|ch: char| ch == ',' || ch == ';');
    if cleaned.is_empty() || !cleaned.chars().all(|ch| ch.is_ascii_alphabetic()) {
        return None;
    }
    let mut chars = cleaned.chars();
    let first = chars.next()?.to_ascii_uppercase();
    let rest = chars.as_str().to_ascii_lowercase();
    let symbol = format!("{}{}", first, rest);
    if is_known_element(&symbol) {
        Some(symbol)
    } else {
        None
    }
}

fn is_period_1_to_3(symbol: &str) -> bool {
    const PERIOD_1_TO_3: &str = "H He Li Be B C N O F Ne Na Mg Al Si P S Cl Ar";
    PERIOD_1_TO_3
        .split_whitespace()
        .any(|known| known == symbol)
}

fn is_known_element(symbol: &str) -> bool {
    const ELEMENTS: &str = "H He Li Be B C N O F Ne Na Mg Al Si P S Cl Ar K Ca Sc Ti V Cr Mn Fe Co Ni Cu Zn Ga Ge As Se Br Kr Rb Sr Y Zr Nb Mo Tc Ru Rh Pd Ag Cd In Sn Sb Te I Xe Cs Ba La Ce Pr Nd Pm Sm Eu Gd Tb Dy Ho Er Tm Yb Lu Hf Ta W Re Os Ir Pt Au Hg Tl Pb Bi Po At Rn Fr Ra Ac Th Pa U Np Pu Am Cm Bk Cf Es Fm Md No Lr Rf Db Sg Bh Hs Mt Ds Rg Cn Nh Fl Mc Lv Ts Og";
    ELEMENTS.split_whitespace().any(|known| known == symbol)
}

fn check_orca_resource_settings(
    root: &Path,
    stage: &ProjectStage,
    options: &RunOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    let template = options
        .orca_template
        .as_deref()
        .and_then(|path| read_project_template(root, path, stage, "orca template", checks));
    if let Some(template) = template.as_deref() {
        check_orca_pal_template(stage, options, template, checks);
        check_orca_maxcore(stage, options, template, checks);
    } else {
        if let Some(pal) = options.orca_pal {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("generated ORCA input writes %pal nprocs {}", pal),
            ));
        }
        check_orca_maxcore(stage, options, &options.orca_blocks, checks);
    }
}

fn check_orca_pal_template(
    stage: &ProjectStage,
    options: &RunOptions,
    template: &str,
    checks: &mut Vec<DoctorCheck>,
) {
    let marker = template_contains_marker(template, "pal");
    let literal = orca_pal_nprocs(template);
    match (options.orca_pal, marker, literal) {
        (Some(pal), true, _) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("ORCA %pal uses {{pal}} = {}", pal),
        )),
        (Some(pal), false, Some(literal)) if literal == pal => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("ORCA template literal %pal nprocs {} matches config", literal),
        )),
        (Some(pal), false, Some(literal)) => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "ORCA template literal %pal nprocs {} differs from configured {}; use {{pal}} or make them equal",
                literal,
                pal
            ),
        )),
        (Some(pal), false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "ORCA pal={} is configured, but template has no {{pal}} or %pal nprocs",
                pal
            ),
        )),
        (None, true, _) => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            "ORCA template uses {pal}, but no cores_per_job or orca.pal is configured",
        )),
        (None, false, Some(literal)) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("ORCA template uses literal %pal nprocs {}", literal),
        )),
        (None, false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            "ORCA input has no %pal nprocs; it will use ORCA defaults",
        )),
    }
}

fn check_orca_maxcore(
    stage: &ProjectStage,
    options: &RunOptions,
    text: &str,
    checks: &mut Vec<DoctorCheck>,
) {
    let maxcore = orca_maxcore_mb(text).or_else(|| orca_maxcore_mb(&options.orca_blocks));
    let Some(scheduler_mem) = options.scheduler_mem.as_deref() else {
        if let Some(maxcore) = maxcore {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("ORCA %maxcore {} MB is set", maxcore),
            ));
        }
        return;
    };
    let Some(maxcore) = maxcore else {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "scheduler memory is {}, but ORCA input has no %maxcore",
                scheduler_mem
            ),
        ));
        return;
    };
    let Some(pal) = options.orca_pal else {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "ORCA %maxcore {} MB is set, but pal/nprocs is unknown for scheduler memory comparison",
                maxcore
            ),
        ));
        return;
    };
    match parse_memory_mb(scheduler_mem) {
        Some(scheduler_mb) if (maxcore as f64) * (pal as f64) > scheduler_mb => {
            checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!(
                    "ORCA %maxcore {} MB * pal {} exceeds scheduler memory {}",
                    maxcore, pal, scheduler_mem
                ),
            ))
        }
        Some(_) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "ORCA %maxcore {} MB * pal {} fits scheduler memory {}",
                maxcore, pal, scheduler_mem
            ),
        )),
        None => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "ORCA %maxcore {} MB with pal {} and scheduler memory {}",
                maxcore, pal, scheduler_mem
            ),
        )),
    }
}

fn read_project_template(
    root: &Path,
    path: &Path,
    stage: &ProjectStage,
    label: &str,
    checks: &mut Vec<DoctorCheck>,
) -> Option<String> {
    let resolved = project_resolve_path(root, path);
    match fs::read_to_string(&resolved) {
        Ok(text) => Some(text),
        Err(err) => {
            checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!("failed to read {} {}: {}", label, resolved.display(), err),
            ));
            None
        }
    }
}

fn template_contains_marker(template: &str, marker: &str) -> bool {
    template.contains(&format!("{{{}}}", marker))
}

fn gaussian_link0_value(template: &str, keys: &[&str]) -> Option<String> {
    for line in template.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix('%') else {
            continue;
        };
        let rest = rest.trim_start();
        let (seen_key, value) = match rest.split_once('=') {
            Some((seen_key, value)) => (seen_key.trim(), value.trim()),
            None => {
                let mut parts = rest.splitn(2, char::is_whitespace);
                let seen_key = parts.next().unwrap_or("").trim();
                let value = parts.next().unwrap_or("").trim();
                (seen_key, value)
            }
        };
        if keys.iter().any(|key| seen_key.eq_ignore_ascii_case(key)) {
            return Some(value.to_string());
        }
    }
    None
}

fn orca_pal_nprocs(template: &str) -> Option<usize> {
    for line in template.lines() {
        let tokens = line.split_whitespace().collect::<Vec<_>>();
        if tokens
            .first()
            .map(|token| token.eq_ignore_ascii_case("%pal"))
            .unwrap_or(false)
        {
            for pair in tokens.windows(2) {
                if pair[0].eq_ignore_ascii_case("nprocs") {
                    if let Ok(value) = pair[1].parse::<usize>() {
                        return Some(value);
                    }
                }
            }
        }
    }
    None
}

fn orca_maxcore_mb(template: &str) -> Option<usize> {
    for line in template.lines() {
        let tokens = line.split_whitespace().collect::<Vec<_>>();
        if tokens
            .first()
            .map(|token| token.eq_ignore_ascii_case("%maxcore"))
            .unwrap_or(false)
            && tokens.len() >= 2
        {
            if let Ok(value) = tokens[1].parse::<usize>() {
                return Some(value);
            }
        }
    }
    None
}

fn memory_values_match(left: &str, right: &str) -> bool {
    match (parse_memory_mb(left), parse_memory_mb(right)) {
        (Some(lhs), Some(rhs)) => (lhs - rhs).abs() < 1e-6,
        _ => left.trim().eq_ignore_ascii_case(right.trim()),
    }
}

fn parse_memory_mb(raw: &str) -> Option<f64> {
    let compact = raw
        .trim()
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>();
    if compact.is_empty() {
        return None;
    }
    let split_at = compact
        .find(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
        .unwrap_or(compact.len());
    let value = compact[..split_at].parse::<f64>().ok()?;
    let unit = compact[split_at..].trim().to_ascii_uppercase();
    let factor = match unit.as_str() {
        "" | "M" | "MB" => 1.0,
        "G" | "GB" => 1024.0,
        "K" | "KB" => 1.0 / 1024.0,
        "T" | "TB" => 1024.0 * 1024.0,
        _ => return None,
    };
    Some(value * factor)
}

fn cmd_doctor(args: &[String]) -> Result<()> {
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

fn cmd_run_worker(args: &[String]) -> Result<()> {
    let frame_dir = parse_run_worker_args(args)?;
    run_worker(frame_dir)?;
    Ok(())
}

fn run() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_help();
        return Ok(());
    }
    if matches!(args[0].as_str(), "-V" | "--version" | "version") {
        print_version();
        return Ok(());
    }
    match args[0].as_str() {
        "project" => cmd_project(&args[1..]),
        "stage" => cmd_stage(&args[1..]),
        "init" => cmd_init(&args[1..]),
        "recipe" => cmd_recipe(&args[1..]),
        "script" => cmd_script(&args[1..]),
        "generate" | "gen" => cmd_generate(&args[1..]),
        "isostat" => cmd_isostat(&args[1..]),
        "thermo" | "shermo" => cmd_thermo(&args[1..]),
        "run" => cmd_run(&args[1..]),
        "sample" => cmd_sample(&args[1..]),
        "workflow" => cmd_workflow(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "doctor" => cmd_doctor(&args[1..]),
        "run-worker" => cmd_run_worker(&args[1..]),
        other => Err(SayukiError::new(format!("unknown command: {}", other))),
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("sayukiclus: {}", err);
        std::process::exit(1);
    }
}
