// Keep long help text away from parser and command-execution refactors.
pub(crate) fn print_help() {
    println!(
        "sayukiclus\n\nUSAGE:\n  sayukiclus <COMMAND> [OPTIONS]\n\nPRODUCTION QUICK START:\n  sayukiclus new dopamine-job\n  cd dopamine-job\n  sayukiclus check\n  sayukiclus plan crest\n  sayukiclus go crest\n\nPRODUCTION COMMANDS:\n  new       Create a production project directory\n  check     Run strict preflight checks for a project or task file\n  plan      Preview a project stage or task file without running it\n  go        Run a project stage or task file\n  seed      Generate initial traj.xyz structures from torsions or fragments\n  submit    Submit a scheduler-backed project stage\n  collect   Collect a finished scheduler-backed project stage\n  status    List project stages or show frame job status\n  failed    Show failed/cancelled/lost frames for a project stage\n  log       Show the path and tail of a frame run.log\n  stop      Request cancellation of selected running/pending frame jobs\n  retry     Retry failed frame jobs for a project stage\n  clean     Remove failed/cancelled/lost frame work directories\n  archive   Move failed/cancelled/lost frame work directories aside\n  final     Run or preview the standard final free-energy cleanup chain\n  isostat   Deduplicate, sort, and filter a multi-frame XYZ ensemble\n\nDEVELOPMENT AND TEST COMMANDS:\n  init      Write a single sayuki.toml task file\n  project   Create and inspect project-level templates\n  stage     Run low-level project stage actions\n  recipe    List and write named workflow recipes\n  script    Write Linux/POSIX workflow wrapper scripts\n  doctor    Check server environment and planned backend commands\n  inspect   Inspect a .sayukiclus run directory\n\nBUILDING BLOCKS:\n  workflow  Run a config-first source pipeline and then isostat\n  generate  Generate initial traj.xyz structures; alias: seed, gen\n  run       Split traj.xyz, run an external command per frame, collect isomers.xyz\n  sample    Run a conformer sampling engine and collect sampled.xyz\n  thermo    Compute Shermo-like thermochemistry and write XYZ labels\n\nRun 'sayukiclus <COMMAND> --help' for command options."
    );
}

pub(crate) fn print_version() {
    println!("sayukiclus {}", env!("CARGO_PKG_VERSION"));
}

pub(crate) fn print_isostat_help() {
    println!(
        "USAGE:\n  sayukiclus isostat [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n  -i, --input <PATH>          Input multi-frame XYZ [default: isomers.xyz]\n  -o, --output <PATH>         Output clustered XYZ [default: cluster.xyz]\n      --report <PATH>         Write a CREGEN-like text report\n      --dry-run               Print planned isostat input/output without reading or writing XYZ\n      --mode <MODE>           Duplicate rules: fast (fingerprint gate), cregen (RMSD/rotational rules as in CREST) [default: fast]\n      --geom-thresh <VALUE>   Fingerprint threshold in Angstrom, fast mode only [default: 0.1]\n      --energy-thresh <VALUE> Energy threshold in kcal/mol [default: 0.25; 0.05 for cregen on electronic energies]\n      --energy-window <VALUE> Keep frames within kcal/mol from the minimum energy\n      --rmsd-thresh <VALUE>   Permutation-invariant RMSD threshold in Angstrom [cregen default: 0.125]\n      --subrmsd-atoms <LIST>  Use 1-based atoms/ranges for geometry and RMSD comparison\n      --pca                   Add PCA coordinates to summary/report\n      --pca-components <N>    Number of PCA components to report [default: 2]\n      --pca-exclude-atoms <LIST>  Exclude 1-based atoms/ranges from PCA setup\n      --dihedral-pca <LIST>   Add explicit 1-based dihedral sin/cos PCA to report\n      --kmeans <N>            Group dihedral PCA coordinates into N report groups\n      --rot-thresh <VALUE>    Relative rotational-constant threshold [cregen default: 0.01]\n      --boltzmann-thresh <F>  Minimum Boltzmann weight of one conformer to keep\n      --cumulative-population <F>  Keep lowest clusters until they cover this population share\n      --mirror-degeneracy <on|off> Count unseen mirror-image conformers in weights [default: on]\n      --topology-check <MODE> Topology mode: off, filter [default: off]\n      --topology-scale <VALUE> Bond cutoff scale for topology checks [default: 1.25]\n      --topology-reference <PATH> Reference .xyz, .gjf, or .inp for topology filtering [default: most common bond graph]\n  -T <VALUE>                  Boltzmann temperature in K [default: T of free energies, else 298.15]\n      --top <N>               Keep only first N clusters after energy sorting\n      --energy-key <KEYS>     Comma/space separated comment keys used as energy labels; G never falls back to E\n      --energy-unit <UNIT>    Unit of energies whose comment states none: hartree, kcal/mol, kj/mol, ev [default: hartree; extended XYZ must set it]\n  -q, --quiet                 Suppress table output"
    );
}

pub(crate) fn print_thermo_help() {
    println!(
        "USAGE:\n  sayukiclus thermo <orca|gaussian> [OPTIONS]\n  sayukiclus thermo import [OPTIONS]\n  sayukiclus thermo combine [OPTIONS]\n  sayukiclus thermo ensemble [OPTIONS]\n  sayukiclus shermo <orca|gaussian|import|combine|ensemble> [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load [thermo] config before CLI overrides\n  -i, --input <PATH>          XYZ from frequency jobs [default: outputs/isomers.orca-freq.xyz]\n  -o, --output <PATH>         XYZ with thermochemistry labels [default: outputs/isomers.free-energy.xyz]\n      --workdir <PATH>        Run work root containing frame_000001/run.log [default: .sayukiclus/orca-freq]\n      --log-pattern <TEXT>    Log path pattern with {{index}} or {{index:06}}\n  -T, --temperature <K>       Thermochemistry temperature [default: 298.15]\n      --pressure <ATM>        Ideal-gas pressure in atm [default: 1.0]\n      --standard-state <NAME> Standard state: gas, molar [default: gas]\n      --concentration <M>     Molar standard concentration for --standard-state molar [default: 1.0]\n      --thermo-model <NAME>   Thermochemistry model: rrho, qrrho [default: rrho]\n      --freq-floor <CM-1>     Raise positive frequencies below this value [default: 0]\n      --qrrho-cutoff <CM-1>   qRRHO interpolation cutoff [default: 100]\n      --qrrho-alpha <VALUE>   qRRHO damping exponent [default: 4]\n      --symmetry <N>          Rotational symmetry number [default: 1]\n      --dry-run               Print planned thermo write without reading inputs/logs or creating output\n  -q, --quiet                 Suppress per-frame output\n\nIMPORT OPTIONS:\n      --table <PATH>          CSV/TSV table with a thermochemistry column\n      --energy-key <KEY>      Table column and XYZ comment key to import [default: G]\n      --align-by <KEY>        Match table rows by comment metadata key instead of order\n      --source-frame          Shortcut for --align-by source_frame\n  -i, --input <PATH>          Input multi-frame XYZ [default: isomers.xyz]\n  -o, --output <PATH>         Output XYZ with imported labels [default: isomers.gibbs.xyz]\n\nCOMBINE OPTIONS:\n  -i, --input <PATH>          High-level single-point XYZ with E labels [default: outputs/isomers.orca-sp.xyz]\n      --corrections <PATH>    Low-level frequency thermo XYZ with Gcorr labels [default: outputs/isomers.gaussian-thermo.xyz]\n  -o, --output <PATH>         Output XYZ with combined G labels [default: outputs/isomers.final-free-energy.xyz]\n      --sp-energy-key <KEY>   High-level energy key [default: E]\n      --correction-key <KEY>  Thermochemistry correction key [default: Gcorr]\n      --output-key <KEY>      Combined free-energy key [default: G]\n      --sp-method-label <TEXT> Method label for high-level SP provenance\n      --correction-method-label <TEXT> Method label for frequency-correction provenance\n      --align-by <KEY>        Match correction frames by comment metadata key instead of order\n      --source-frame          Shortcut for --align-by source_frame\n\nENSEMBLE OPTIONS:\n  -i, --input <PATH>          Input multi-frame XYZ with energy labels [default: isomers.xyz]\n      --energy-key <KEY>      Comment key used for Boltzmann weights [default: G]\n      --report <PATH>         Write ensemble report instead of printing it\n  -T, --temperature <K>       Boltzmann temperature [default: 298.15]"
    );
    println!(
        "\nSCALE OPTIONS:\n      --freq-scale <VALUE>    Set ZPE, heat, entropy, and CV scales together\n      --zpe-scale <VALUE>     ZPE scale factor; aliases: --sclZPE, --scl-zpe\n      --heat-scale <VALUE>    U/H heating scale factor; aliases: --sclheat, --scl-heat\n      --entropy-scale <VALUE> Entropy scale factor; aliases: --sclS, --scl-s\n      --cv-scale <VALUE>      Reserved CV scale factor; aliases: --sclCV, --scl-cv"
    );
}

pub(crate) fn print_thermo_import_help() {
    println!(
        "USAGE:\n  sayukiclus thermo import [OPTIONS]\n  sayukiclus shermo import [OPTIONS]\n\nOPTIONS:\n  -i, --input <PATH>          Input multi-frame XYZ [default: isomers.xyz]\n  -o, --output <PATH>         Output XYZ with imported labels [default: isomers.gibbs.xyz]\n      --table <PATH>          CSV/TSV table with a thermochemistry column\n      --energy-key <KEY>      Table column and XYZ comment key to import [default: G]\n      --align-by <KEY>        Match table rows by comment metadata key instead of order\n      --source-frame          Shortcut for --align-by source_frame\n      --dry-run               Parse inputs and print planned write without creating output\n  -q, --quiet                 Suppress per-frame output"
    );
}

pub(crate) fn print_thermo_combine_help() {
    println!(
        "USAGE:\n  sayukiclus thermo combine [OPTIONS]\n  sayukiclus shermo combine [OPTIONS]\n\nOPTIONS:\n  -i, --input <PATH>          High-level single-point XYZ with E labels [default: outputs/isomers.orca-sp.xyz]\n      --corrections <PATH>    Low-level frequency thermo XYZ with Gcorr labels [default: outputs/isomers.gaussian-thermo.xyz]\n  -o, --output <PATH>         Output XYZ with combined free-energy labels [default: outputs/isomers.final-free-energy.xyz]\n      --sp-energy-key <KEY>   High-level energy key [default: E]\n      --correction-key <KEY>  Thermochemistry correction key [default: Gcorr]\n      --output-key <KEY>      Combined free-energy key [default: G]\n      --sp-method-label <TEXT> Method label for the high-level SP term in provenance\n      --correction-method-label <TEXT> Method label for the frequency correction term in provenance\n      --align-by <KEY>        Match correction frames by comment metadata key instead of order\n      --source-frame          Shortcut for --align-by source_frame\n      --dry-run               Print planned combine write without reading inputs or creating output\n  -q, --quiet                 Suppress per-frame output"
    );
}

pub(crate) fn print_thermo_ensemble_help() {
    println!(
        "USAGE:\n  sayukiclus thermo ensemble [OPTIONS]\n  sayukiclus shermo ensemble [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load [thermo] config before CLI overrides\n  -i, --input <PATH>          Input multi-frame XYZ with energy labels [default: isomers.xyz]\n      --energy-key <KEY>      Comment key used for Boltzmann weights [default: G]\n  -T, --temperature <K>       Boltzmann temperature in K [default: 298.15]\n      --report <PATH>         Write ensemble report to a file instead of stdout\n      --dry-run               Print planned ensemble analysis without reading input or writing report\n  -q, --quiet                 Suppress stdout; useful with --report"
    );
}

// The default help should read like a route through the product, not a raw dump
// of every backend switch. Keep expert matrices behind `--help-all` so first
// runs stay approachable while scripted users can still discover every flag.
pub(crate) fn print_run_help() {
    println!(
        "USAGE:\n  sayukiclus run [OPTIONS]\n\nRun is the per-frame execution building block. For normal config-first tasks,\nstart with 'sayukiclus init' and review with 'sayukiclus workflow --config sayuki.toml --dry-run'.\nUse run directly when you need to debug or override the frame-level backend step.\n\nCOMMON OPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n  -i, --input <PATH>          Input multi-frame XYZ [default: traj.xyz]\n  -o, --output <PATH>         Output multi-frame XYZ [default: isomers.xyz]\n      --dry-run               Print planned frame commands without running them\n      --backend <NAME>        Backend preset: generic, xtb, orca, gaussian, mopac, ase, maple, openbabel [default: generic]\n      --command <COMMAND>     Shell command run in each frame directory for generic backend\n      --workdir <PATH>        Work root [default: .sayukiclus/run-<timestamp>]\n      --jobs <N>              Number of local frame jobs to run concurrently [default: 1]\n      --resume                Reuse successful frame directories in --workdir\n      --first <N>             Only process the first N frames\n      --frames <LIST>         Only process 1-based frames/ranges, e.g. 1,5,9-12\n      --charge <N>            Override per-frame charge\n      --multiplicity <N>      Override per-frame multiplicity\n      --uhf <N>               Override unpaired electron count\n      --energy-regex <REGEX>  Regex with capture group extracting energy from run.log\n      --energy-unit <UNIT>    Captured energy unit: hartree, kcal/mol, kj/mol, ev [default: hartree]\n  -q, --quiet                 Suppress status output\n  -h, --help                  Show this compact help\n      --help-all              Show all backend and scheduler options\n\nEXAMPLES:\n  sayukiclus run --config sayuki.toml --dry-run\n  sayukiclus run -i traj.xyz --backend xtb --xtb-gfn 2 --dry-run\n  sayukiclus run -i traj.xyz --command 'cp input.xyz result.xyz && echo E=-1.0' --result-xyz result.xyz --energy-regex 'E=([-+0-9.]+)'"
    );
}

pub(crate) fn print_run_help_all() {
    println!(
        "USAGE:\n  sayukiclus run [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n  -i, --input <PATH>          Input multi-frame XYZ [default: traj.xyz]\n  -o, --output <PATH>         Output multi-frame XYZ [default: isomers.xyz]\n      --dry-run               Print planned frame commands without running them\n      --command <COMMAND>     Shell command run in each frame directory\n      --backend <NAME>        Backend preset: generic, xtb, orca, gaussian, mopac, ase, maple, openbabel [default: generic]\n      --xtb-bin <COMMAND>     xTB executable used by --backend xtb [default: xtb]\n      --xtb-gfn <N>           xTB GFN parametrization, e.g. 1 or 2\n      --xtb-opt-level <LEVEL> xTB optimization level, e.g. loose/tight/vtight\n      --xtb-acc <REAL>        xTB SCC accuracy, lower is tighter\n      --xtb-etemp <REAL>      xTB electronic temperature in K\n      --xtb-cycles <N>        Max xTB optimization cycles\n      --xtb-parallel <N>      Processes passed to xTB -P/--parallel\n      --xtb-solvent <NAME>    xTB implicit solvent\n      --xtb-solvent-model <M> xTB solvent model: alpb or gbsa [default: alpb]\n      --xtb-solvent-reference <REF>  xTB solvation reference, e.g. reference/bar1M\n      --xtb-input <PATH>      xTB detailed input/xcontrol file\n      --xtb-namespace <NAME>  xTB namespace for generated files\n      --xtb-strict           Turn xTB warnings into errors\n      --xtb-copy-input       Copy xcontrol input into each xTB run\n      --xtb-no-restart       Disable xTB restart file reuse\n      --xtb-args <ARGS>       Extra raw xTB arguments appended last\n      --orca-bin <COMMAND>    ORCA executable used by --backend orca [default: orca]\n      --orca-keywords <TEXT>  ORCA simple input keywords [default: B97-3c Opt XYZFILE]\n      --orca-blocks <TEXT>    Extra ORCA input blocks inserted before coordinates\n      --orca-pal <N>          Write %pal nprocs N end in generated ORCA input\n      --orca-input-name <PATH> Generated ORCA input filename [default: orca.inp]\n      --gaussian-bin <COMMAND> Gaussian executable used by --backend gaussian [default: g16]\n      --gaussian-route <TEXT> Gaussian route section; leading # is optional\n      --gaussian-input-name <PATH> Generated Gaussian input filename [default: gaussian.gjf]\n      --gaussian-title <TEXT> Gaussian title section\n      --gaussian-link0 <TEXT> Extra raw Gaussian Link 0 lines\n      --gaussian-extra-section <TEXT> Extra Gaussian sections after coordinates\n      --gaussian-mem <SIZE>   Write %Mem=SIZE\n      --gaussian-nprocshared <N> Write %NProcShared=N\n      --gaussian-chk <PATH>   Write %Chk=PATH [default: gaussian.chk]\n      --gaussian-no-chk       Do not write a %Chk line\n      --mopac-bin <COMMAND>   MOPAC executable used by --backend mopac [default: mopac]\n      --mopac-keywords <TEXT> MOPAC keyword line [default: PM7]\n      --mopac-input-name <PATH> Generated MOPAC input filename [default: mopac.mop]\n      --mopac-title <TEXT>    MOPAC first comment line\n      --mopac-extra-lines <TEXT> Extra MOPAC lines appended after coordinates\n      --charge <N>            Override per-frame charge\n      --multiplicity <N>      Override per-frame multiplicity\n      --uhf <N>               Override unpaired electron count\n      --result-xyz <PATH>     XYZ file produced by each frame command [default: input.xyz]\n      --workdir <PATH>        Work root [default: .sayukiclus/run-<timestamp>]\n      --first <N>             Only process the first N frames\n      --frames <LIST>         Only process 1-based frames/ranges, e.g. 1,5,9-12\n      --append                Append successful results to existing output XYZ\n      --jobs <N>              Number of local frame jobs to run concurrently [default: 1]\n      --scheduler <NAME>      Frame executor: local, slurm, pbs [default: local]\n      --scheduler-submit      Submit generated Slurm/PBS script with sbatch/qsub\n      --scheduler-collect     Collect finished Slurm/PBS frame directories into output XYZ\n      --scheduler-array-throttle <N>  Max running Slurm/PBS array tasks\n      --scheduler-queue <NAME> Scheduler partition/queue\n      --scheduler-account <NAME> Scheduler account/project\n      --scheduler-time <TIME> Scheduler walltime, e.g. 02:00:00\n      --scheduler-mem <SIZE>  Memory per task, e.g. 8G\n      --scheduler-cpus-per-task <N> CPUs per array task; defaults from backend parallelism\n      --scheduler-nodes <N>   Nodes requested per task\n      --scheduler-prelude <TEXT> Shell prelude inserted before worker execution\n      --scheduler-job-name <NAME> Scheduler job name\n      --scheduler-bin <COMMAND> sayukiclus binary used inside array tasks\n      --resume                Reuse successful frame directories in --workdir\n      --energy-regex <REGEX>  Regex with capture group extracting energy from run.log\n      --energy-unit <UNIT>    Captured energy unit: hartree, kcal/mol, kj/mol, ev [default: hartree]\n  -q, --quiet                 Suppress status output\n\nCOMMAND PLACEHOLDERS:\n  {{input}} {{output}} {{index}} {{frame}} {{workdir}} {{charge}} {{multiplicity}} {{mult}} {{uhf}}"
    );
    println!(
        "\nG-XTB METHOD OPTIONS:\n      --xtb-method gxtb    Use the preliminary g-xTB method through a g-xTB-enabled xTB binary\n                           Gas phase only with structured options; conflicts with --xtb-gfn\n                           Closed shells omit --uhf unless --uhf 0 is explicitly requested"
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

pub(crate) fn print_sample_help() {
    println!(
        "USAGE:\n  sayukiclus sample [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n  -i, --input <PATH>          Input XYZ [default: input.xyz]\n  -o, --output <PATH>         Output sampled XYZ [default: sampled.xyz]\n      --engine <NAME>         Sampling engine: crest, ase-md [default: crest]\n      --sample-stride <N>     Keep every Nth collected sample frame [default: 1]\n      --crest-bin <COMMAND>   CREST executable or shell command prefix [default: crest]\n      --crest-input <PATH>    CREST 3 TOML input copied into the sample workdir\n      --crest-cinp <PATH>     CREST xTB constraint input copied into the sample workdir\n      --crest-fix-atoms <LIST>       Generate $fix atoms block in CREST --cinp\n      --crest-constrain-atoms <LIST> Generate $constrain atoms block in CREST --cinp\n      --crest-force-constant <F>     Force constant for generated $constrain block\n      --crest-wall <auto|BOHR>       Generate spherical $wall potential in CREST --cinp\n      --crest-wall-atoms <LIST|all>  Atom selection for generated $wall [default: all]\n      --crest-wall-potential <NAME>  Wall potential [default: logfermi]\n      --crest-cma             Add $cma block for origin-centered wall setup\n      --crest-runtype <TYPE>  CREST runtype: v3, v4, nci, entropy, screen, mdopt\n      --crest-mtd-routes <N>  CREST MTD route count passed as -nmtd\n      --crest-threads-per-route <N> Intended threads per route for deriving total -T\n      --crest-args <ARGS>     Extra raw CREST arguments appended last\n      --ase-python <COMMAND>  Python/shell command used by --engine ase-md [default: python3]\n      --ase-script <PATH>     User ASE sampling script copied into the sample workdir\n      --ase-output <PATH>     ASE script output inside workdir [default: ase_sampled.xyz]\n      --ase-args <ARGS>       Extra raw arguments appended after the ASE sample script\n      --ase-temperature <K>   ASE-MD sampling temperature metadata/env\n      --ase-timestep <FS>     ASE-MD timestep metadata/env\n      --ase-friction <VALUE>  ASE-MD friction metadata/env\n      --ase-model <TEXT>      ASE-MD model label metadata/env\n      --ase-seed <N>          ASE-MD random seed metadata/env\n      --ase-device <TEXT>     ASE-MD device label metadata/env\n      --threads <N>           Threads passed to the sampling engine\n      --charge <N>            Molecular charge passed to the sampling engine\n      --uhf <N>               Unpaired electron count passed to the sampling engine\n      --collect <MODE>        Collect: conformers, rotamers, both [default: conformers]\n      --conformers-output <PATH>  Write collected conformers separately\n      --rotamers-output <PATH>    Write collected rotamers separately\n      --workdir <PATH>        Work root [default: .sayukiclus/sample-<timestamp>]\n      --dry-run               Print the planned sampling command without running it\n      --resume                Reuse existing collected sample output in --workdir\n      --keepdir               Pass --keepdir to CREST\n  -q, --quiet                 Suppress status output"
    );
}

pub(crate) fn print_workflow_help() {
    println!(
        "USAGE:\n  sayukiclus workflow [OPTIONS]\n\nWorkflow is the main config-first command. It runs one source stage\n(run, sample, thermo, or pure isostat) and then applies isostat cleanup.\n\nRECOMMENDED FLOW:\n  sayukiclus init --template xtb\n  sayukiclus workflow --config sayuki.toml --dry-run\n  sayukiclus workflow --config sayuki.toml\n\nCOMMON OPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n      --source <NAME>         Source stage: run, sample, thermo, isostat [default: run]\n  -i, --input <PATH>          Override source input XYZ\n  -o, --output <PATH>         Output clustered XYZ [default: cluster.xyz]\n      --report <PATH>         Write a CREGEN-like isostat text report\n      --dry-run               Print planned source/isostat commands without running them\n      --workdir <PATH>        Source work root [default: .sayukiclus/run-*, sample-*, or orca-freq]\n      --resume                Reuse completed source work where supported\n      --backend <NAME>        Run backend: generic, xtb, orca, gaussian, mopac, ase, maple, openbabel\n      --engine <NAME>         Sample engine: crest, ase-md\n      --mode <MODE>           Isostat mode: fast, cregen [default: fast]\n      --energy-key <KEYS>     Comment keys used as energy labels for isostat\n  -q, --quiet                 Suppress status output\n  -h, --help                  Show this compact help\n      --help-all              Show all source, backend, scheduler, thermo, and isostat options\n\nEXAMPLES:\n  sayukiclus workflow --config sayuki.toml --dry-run\n  sayukiclus workflow --config sayuki.toml\n  sayukiclus workflow --source sample --config crest.toml --dry-run"
    );
}

pub(crate) fn print_workflow_help_all() {
    println!(
        "USAGE:\n  sayukiclus workflow [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n      --source <NAME>         Workflow source: run, sample, thermo, isostat [default: run]\n  -i, --input <PATH>          Source input XYZ [default: traj.xyz for run, input.xyz for sample, outputs/isomers.orca-freq.xyz for thermo, isomers.xyz for isostat]\n  -o, --output <PATH>         Output clustered XYZ [default: cluster.xyz]\n      --report <PATH>         Write a CREGEN-like isostat text report\n      --isomers-output <PATH> Intermediate run or thermo XYZ [default: isomers.xyz or outputs/isomers.free-energy.xyz]\n      --sample-output <PATH>  Intermediate sampled XYZ [default: sampled.xyz]\n      --dry-run               Print planned source/isostat command without running it\n      --workdir <PATH>        Source work root [default: .sayukiclus/run-*, sample-*, or orca-freq]\n      --resume                Reuse completed source work where supported\n      --charge <N>            Override source charge\n      --uhf <N>               Override source unpaired electron count\n\nRUN SOURCE OPTIONS:\n      --command <COMMAND>     Shell command run in each frame directory\n      --backend <NAME>        Backend preset: generic, xtb, orca, gaussian, mopac, ase, maple, openbabel [default: generic]\n      --xtb-*                 xTB preset options accepted by run\n      --orca-*                ORCA preset options accepted by run\n      --gaussian-*            Gaussian preset options accepted by run\n      --mopac-*               MOPAC preset options accepted by run\n      --ase-*                 ASE bridge options accepted by run\n      --maple-*               MAPLE preset options accepted by run\n      --multiplicity <N>      Override per-frame multiplicity\n      --result-xyz <PATH>     XYZ file produced by each frame command [default: input.xyz]\n      --first <N>             Only process the first N frames\n      --frames <LIST>         Only process 1-based frames/ranges, e.g. 1,5,9-12\n      --append                Append successful run results to existing isomers output\n      --jobs <N>              Number of frame jobs to run concurrently [default: 1]\n      --energy-regex <REGEX>  Regex with capture group extracting energy from run.log\n      --energy-unit <UNIT>    Captured energy unit: hartree, kcal/mol, kj/mol, ev\n\nSAMPLE SOURCE OPTIONS:\n      --engine <NAME>         Sampling engine: crest, ase-md [default: crest]\n      --sample-stride <N>     Keep every Nth collected sample frame [default: 1]\n      --crest-bin <COMMAND>   CREST executable or shell command prefix [default: crest]\n      --crest-input <PATH>    CREST 3 TOML input copied into the sample workdir\n      --crest-cinp <PATH>     CREST xTB constraint input copied into the sample workdir\n      --crest-fix-atoms <LIST>       Generate $fix atoms block in CREST --cinp\n      --crest-constrain-atoms <LIST> Generate $constrain atoms block in CREST --cinp\n      --crest-force-constant <F>     Force constant for generated $constrain block\n      --crest-wall <auto|BOHR>       Generate spherical $wall potential in CREST --cinp\n      --crest-wall-atoms <LIST|all>  Atom selection for generated $wall [default: all]\n      --crest-wall-potential <NAME>  Wall potential [default: logfermi]\n      --crest-cma             Add $cma block for origin-centered wall setup\n      --crest-runtype <TYPE>  CREST runtype: v3, v4, nci, entropy, screen, mdopt\n      --crest-mtd-routes <N>  CREST MTD route count passed as -nmtd\n      --crest-threads-per-route <N> Intended threads per route for deriving total -T\n      --crest-args <ARGS>     Extra raw arguments appended last\n      --ase-python <COMMAND>  Python/shell command used by --engine ase-md [default: python3]\n      --ase-script <PATH>     User ASE sampling script copied into the sample workdir\n      --ase-output <PATH>     ASE script output inside workdir [default: ase_sampled.xyz]\n      --ase-args <ARGS>       Extra raw arguments appended after the ASE sample script\n      --ase-temperature <K>   ASE-MD sampling temperature metadata/env\n      --ase-timestep <FS>     ASE-MD timestep metadata/env\n      --ase-friction <VALUE>  ASE-MD friction metadata/env\n      --ase-model <TEXT>      ASE-MD model label metadata/env\n      --ase-seed <N>          ASE-MD random seed metadata/env\n      --ase-device <TEXT>     ASE-MD device label metadata/env\n      --threads <N>           Threads passed to the sampling engine\n      --collect <MODE>        Collect: conformers, rotamers, both [default: conformers]\n      --conformers-output <PATH>  Write collected conformers separately\n      --rotamers-output <PATH>    Write collected rotamers separately\n      --keepdir               Pass --keepdir to CREST\n\nTHERMO SOURCE OPTIONS:\n      --thermo-engine <NAME>  Thermo parser: orca, gaussian [default: orca]\n      --thermo-model <NAME>   Thermochemistry model: rrho, qrrho [default: rrho]\n      --standard-state <NAME> Standard state: gas, molar [default: gas]\n      --concentration <M>     Molar standard concentration for molar state [default: 1.0]\n      --thermo-output <PATH>  XYZ with thermochemistry labels [default: outputs/isomers.free-energy.xyz]\n      --log-pattern <TEXT>    Frequency log path pattern with {{index}} or {{index:06}}\n      --pressure <ATM>        Ideal-gas pressure in atm [default: 1.0]\n      --freq-floor <CM-1>     Raise positive frequencies below this value [default: 0]\n      --qrrho-cutoff <CM-1>   qRRHO interpolation cutoff [default: 100]\n      --qrrho-alpha <VALUE>   qRRHO damping exponent [default: 4]\n      --symmetry <N>          Rotational symmetry number [default: 1]\n\nISOSTAT OPTIONS:\n      --mode <MODE>           Isostat mode: fast, cregen [default: fast]\n      --geom-thresh <VALUE>   Fingerprint threshold in Angstrom, fast mode only [default: 0.1]\n      --energy-thresh <VALUE> Energy threshold in kcal/mol [default: 0.25; 0.05 for cregen on electronic energies]\n      --energy-window <VALUE> Keep frames within kcal/mol from the minimum energy\n      --rmsd-thresh <VALUE>   Permutation-invariant RMSD threshold in Angstrom [cregen default: 0.125]\n      --subrmsd-atoms <LIST>  Use 1-based atoms/ranges for geometry and RMSD comparison\n      --pca                   Add PCA coordinates to summary/report\n      --pca-components <N>    Number of PCA components to report [default: 2]\n      --pca-exclude-atoms <LIST>  Exclude 1-based atoms/ranges from PCA setup\n      --dihedral-pca <LIST>   Add explicit 1-based dihedral sin/cos PCA to report\n      --kmeans <N>            Group dihedral PCA coordinates into N report groups\n      --rot-thresh <VALUE>    Relative rotational-constant threshold [cregen default: 0.01]\n      --boltzmann-thresh <F>  Minimum Boltzmann weight of one conformer to keep\n      --cumulative-population <F>  Keep lowest clusters until they cover this population share\n      --mirror-degeneracy <on|off> Count unseen mirror-image conformers in weights [default: on]\n      --topology-check <MODE> Topology mode: off, filter [default: off]\n      --topology-scale <VALUE> Bond cutoff scale for topology checks [default: 1.25]\n      --topology-reference <PATH> Reference .xyz, .gjf, or .inp for topology filtering [default: most common bond graph]\n  -T <VALUE>                  Boltzmann/isostat temperature in K [default: T of free energies, else 298.15]\n  -q, --quiet                 Suppress status output\n\nRUN COMMAND PLACEHOLDERS:\n  {{input}} {{output}} {{index}} {{frame}} {{workdir}} {{charge}} {{multiplicity}} {{mult}} {{uhf}}"
    );
    println!(
        "\nRUN SCHEDULER OPTIONS:\n      --scheduler <NAME>      Run source executor: local, slurm, pbs [default: local]\n      --scheduler-submit      Submit generated Slurm/PBS script with sbatch/qsub\n      --scheduler-collect     Collect finished Slurm/PBS frame directories before isostat\n      --scheduler-array-throttle <N>  Max running Slurm/PBS array tasks\n      --scheduler-queue <NAME> Scheduler partition/queue\n      --scheduler-account <NAME> Scheduler account/project\n      --scheduler-time <TIME> Scheduler walltime\n      --scheduler-mem <SIZE>  Memory per task\n      --scheduler-cpus-per-task <N> CPUs per array task; defaults from backend parallelism\n      --scheduler-prelude <TEXT> Shell prelude inserted before worker execution\n      --scheduler-bin <COMMAND> sayukiclus binary used inside array tasks"
    );
    println!(
        "\nTHERMO SCALE OPTIONS:\n      --freq-scale <VALUE>    Set ZPE, heat, entropy, and CV scales together\n      --zpe-scale <VALUE>     ZPE scale factor; aliases: --sclZPE, --scl-zpe\n      --heat-scale <VALUE>    U/H heating scale factor; aliases: --sclheat, --scl-heat\n      --entropy-scale <VALUE> Entropy scale factor; aliases: --sclS, --scl-s\n      --cv-scale <VALUE>      Reserved CV scale factor; aliases: --sclCV, --scl-cv"
    );
}

pub(crate) fn print_inspect_help() {
    println!(
        "USAGE:\n  sayukiclus inspect [PATH] [OPTIONS]\n\nOPTIONS:\n  -w, --workdir <PATH>        Run root or .sayukiclus directory [default: .sayukiclus]\n      --failed                Show only failed frame jobs\n  -h, --help                  Show this help"
    );
}

pub(crate) fn print_doctor_help() {
    println!(
        "USAGE:\n  sayukiclus doctor [OPTIONS]\n\nOPTIONS:\n      --config <PATH>         Load sayuki.toml before applying CLI options\n      --project [PATH]        Check a project index [default: sayuki.project.toml]\n      --crest                 Also check CREST availability\n      --ase                   Also check ASE Python/script availability\n      --maple                 Also check MAPLE executable availability\n      --rdkit                 Also check RDKit Python availability for torsion-file helpers\n      --rdkit-python <COMMAND> Python executable used by --rdkit [default: python3]\n      --probe-executables     Explicitly run resolved version/capability/import probes\n      --strict                Exit non-zero if any check fails\n      --no-plan               Skip config/input planning checks\n      --source <NAME>         Workflow source used for planning: run, sample, thermo, or isostat\n      --engine <NAME>         Sample engine used with --source sample: crest or ase-md\n      --backend <NAME>        Backend preset used for planning checks\n      --xtb-bin <COMMAND>     xTB executable used by --backend xtb\n      --orca-bin <COMMAND>    ORCA executable used by --backend orca\n      --gaussian-bin <COMMAND> Gaussian executable used by --backend gaussian\n      --mopac-bin <COMMAND>   MOPAC executable used by --backend mopac\n      --ase-python <COMMAND>  Python command used by ASE run/sample checks\n      --ase-script <PATH>     ASE bridge or sample script used by planning checks\n      --maple-bin <COMMAND>   MAPLE executable used by --backend maple\n      --obabel-bin <COMMAND>  Open Babel executable used by --backend openbabel\n      --input <PATH>          Input XYZ used for planning checks\n      --workdir <PATH>        Work root used for planning checks\n      --first <N>             Only plan the first N frames\n      --frames <LIST>         Only plan selected 1-based frames/ranges\n  -h, --help                  Show this help\n\nDoctor performs only static checks by default. --probe-executables executes resolved\nprograms from the selected task and runs Python imports in isolated mode."
    );
}

pub(crate) fn print_init_help() {
    println!(
        "USAGE:\n  sayukiclus init [TEMPLATE] [OPTIONS]\n\nOPTIONS:\n      --template <NAME>       Template: xtb, crest, ase [default: xtb]\n  -o, --output <PATH>         Output config path [default: sayuki.toml]\n      --force                 Overwrite an existing output file\n      --print                 Print template to stdout instead of writing a file\n  -h, --help                  Show this help\n\nEXAMPLES:\n  sayukiclus init --template xtb\n  sayukiclus init crest -o crest.toml\n  sayukiclus init ase --print"
    );
}

pub(crate) fn print_new_help() {
    println!(
        "USAGE:\n  sayukiclus new [DIR] [OPTIONS]\n\nCreate a production project. This is the short user-facing entry point for\n'sayukiclus project init lab-gaussian-orca -o DIR'.\n\nOPTIONS:\n      --quick                 Use the quick CREST/xTB project template\n      --standard, --full      Use the full Gaussian/ORCA production template [default]\n      --template <NAME>       Project template: lab-gaussian-orca, lab-quick\n  -o, --output <DIR>          Output project directory\n      --force                 Overwrite existing generated files\n      --print                 Print sayuki.project.toml to stdout instead of writing files\n  -h, --help                  Show this help\n\nEXAMPLES:\n  sayukiclus new dopamine-job\n  sayukiclus new --quick quick-job\n  sayukiclus new quick -o quick-job"
    );
}

pub(crate) fn print_check_help() {
    println!(
        "USAGE:\n  sayukiclus check [OPTIONS]\n\nRun strict preflight checks before spending server time. The default path is\nside-effect-free. In a project directory, this checks sayuki.project.toml; in a\nsingle-task directory, it checks sayuki.toml.\n\nOPTIONS:\n      --warn-only             Do not force strict exit behavior\n      --project [PATH]        Check a project index [default: sayuki.project.toml]\n      --config <PATH>         Check a task file\n      --probe-executables     Explicitly execute resolved version/import probes\n  -h, --help                  Show this help\n\nEXAMPLES:\n  sayukiclus check\n  sayukiclus check --project other.project.toml\n  sayukiclus check --config sayuki.toml\n  sayukiclus check --config sayuki.toml --probe-executables"
    );
}

pub(crate) fn print_plan_help() {
    println!(
        "USAGE:\n  sayukiclus plan [STAGE|TASK.toml] [OPTIONS]\n\nPreview what SayukiClus would run. With a project stage, this is a short alias\nfor 'stage dry-run'. With a task file, this is a short alias for\n'workflow --config TASK.toml --dry-run'.\n\nEXAMPLES:\n  sayukiclus plan crest\n  sayukiclus plan gaussian-optfreq\n  sayukiclus plan sayuki.toml"
    );
}

pub(crate) fn print_go_help() {
    println!(
        "USAGE:\n  sayukiclus go [STAGE|TASK.toml] [OPTIONS]\n\nRun a production stage or single task after 'sayukiclus plan' looks correct.\nThis is a short alias for 'stage run STAGE' or 'workflow --config TASK.toml'.\n\nEXAMPLES:\n  sayukiclus go crest\n  sayukiclus go final-isostat\n  sayukiclus go sayuki.toml"
    );
}

pub(crate) fn print_submit_help() {
    println!(
        "USAGE:\n  sayukiclus submit <STAGE> [OPTIONS]\n\nSubmit a scheduler-backed project stage. This is a short production alias for\n'stage submit STAGE'.\n\nEXAMPLES:\n  sayukiclus submit gaussian-optfreq\n  sayukiclus submit orca-sp"
    );
}

pub(crate) fn print_collect_help() {
    println!(
        "USAGE:\n  sayukiclus collect <STAGE> [OPTIONS]\n\nCollect a finished scheduler-backed project stage. This is a short production\nalias for 'stage collect STAGE'.\n\nEXAMPLES:\n  sayukiclus collect gaussian-optfreq\n  sayukiclus collect orca-sp"
    );
}

pub(crate) fn print_status_help() {
    println!(
        "USAGE:\n  sayukiclus status [STAGE] [OPTIONS]\n\nWithout a stage, show a project status overview or inspect .sayukiclus outside\na project. With a stage, show scheduler/job information and frame status for\nthat stage.\n\nOPTIONS:\n      --no-query          Do not call squeue/qstat; read local status files only\n  -h, --help             Show this help\n\nEXAMPLES:\n  sayukiclus status\n  sayukiclus status --no-query\n  sayukiclus status gaussian-optfreq"
    );
}

pub(crate) fn print_failed_help() {
    println!(
        "USAGE:\n  sayukiclus failed <STAGE> [OPTIONS]\n\nShow failed, cancelled, and lost frame jobs for a project stage. This is a short\nproduction alias for 'stage failed STAGE'.\n\nOPTIONS:\n      --no-query          Do not call squeue/qstat; read local status files only\n  -h, --help             Show this help\n\nEXAMPLES:\n  sayukiclus failed gaussian-optfreq\n  sayukiclus failed gaussian-optfreq --no-query"
    );
}

pub(crate) fn print_log_help() {
    println!(
        "USAGE:\n  sayukiclus log <STAGE> <FRAME> [OPTIONS]\n\nPrint the selected frame's run.log path and a bounded tail of the log. This is\noffline and reads local project files only; it does not query Slurm/PBS.\n\nOPTIONS:\n      --lines <N>         Number of log lines to print [default: 80]\n      --path-only         Print only the resolved run.log path\n  -h, --help             Show this help\n\nEXAMPLES:\n  sayukiclus log gaussian-optfreq 37\n  sayukiclus log gaussian-optfreq 37 --lines 200\n  sayukiclus log gaussian-optfreq 37 --path-only"
    );
}

pub(crate) fn print_stop_help() {
    println!(
        "USAGE:\n  sayukiclus stop <STAGE> --frame <N>\n  sayukiclus stop <STAGE> --frames <LIST>\n\nRequest cancellation for selected frame jobs in a scheduler-backed run stage.\nPool workers notice the request inside the stage allocation; array workers also\nrecord the request when they next check the frame directory.\n\nEXAMPLES:\n  sayukiclus stop gaussian-optfreq --frame 37\n  sayukiclus stop orca-final-sp --frames 3,7,10-12"
    );
}

pub(crate) fn print_retry_help() {
    println!(
        "USAGE:\n  sayukiclus retry <STAGE> [OPTIONS]\n\nRetry failed frame jobs for a project stage. This is a short production alias for\n'stage retry STAGE --failed'.\n\nEXAMPLES:\n  sayukiclus retry gaussian-optfreq"
    );
}

pub(crate) fn print_clean_help() {
    println!(
        "USAGE:\n  sayukiclus clean <STAGE> [OPTIONS]\n\nPreview or remove selected frame work directories from a workflow run stage.\nBy default this selects only failed, cancelled, and lost frame directories.\nNothing is deleted unless --force is passed.\n\nOPTIONS:\n      --force             Apply the deletion; without it this is a dry-run\n      --status <LIST>     Statuses to clean: failed,cancelled,lost,missing-result,ok,bad,all\n      --failed            Select failed frames only\n      --cancelled         Select cancelled frames\n      --lost              Select lost/stale frames\n      --missing-result    Select successful frames whose result file is missing\n      --ok                Select successful frames; combine with --older-than for disk cleanup\n      --older-than <DAYS> Only select frame dirs last modified at least DAYS ago\n      --include-active    Allow pending/running frames when explicitly selected\n  -h, --help              Show this help\n\nEXAMPLES:\n  sayukiclus clean gaussian-optfreq\n  sayukiclus clean gaussian-optfreq --force\n  sayukiclus clean gaussian-optfreq --ok --older-than 14 --force"
    );
}

pub(crate) fn print_archive_help() {
    println!(
        "USAGE:\n  sayukiclus archive <STAGE> [OPTIONS]\n\nPreview or move selected frame work directories from a workflow run stage into\nan archive directory. By default this selects only failed, cancelled, and lost\nframe directories. Nothing is moved unless --force is passed.\n\nOPTIONS:\n      --force             Apply the move; without it this is a dry-run\n      --archive-dir <DIR> Archive root [default: .sayukiclus/archive/<stage>-<timestamp>]\n      --status <LIST>     Statuses to archive: failed,cancelled,lost,missing-result,ok,bad,all\n      --failed            Select failed frames only\n      --cancelled         Select cancelled frames\n      --lost              Select lost/stale frames\n      --missing-result    Select successful frames whose result file is missing\n      --ok                Select successful frames; combine with --older-than for disk cleanup\n      --older-than <DAYS> Only select frame dirs last modified at least DAYS ago\n      --include-active    Allow pending/running frames when explicitly selected\n  -h, --help              Show this help\n\nEXAMPLES:\n  sayukiclus archive gaussian-optfreq\n  sayukiclus archive gaussian-optfreq --force\n  sayukiclus archive gaussian-optfreq --archive-dir archived-failures --force"
    );
}

pub(crate) fn print_final_help() {
    println!(
        "USAGE:\n  sayukiclus final [OPTIONS]\n\nRun the standard final free-energy cleanup chain:\ngaussian-thermo -> combine-free-energy -> final-isostat.\n\nOPTIONS:\n      --dry-run, --plan       Preview the final chain without writing outputs\n  -p, --project <PATH>        Project file [default: sayuki.project.toml]\n  -h, --help                  Show this help\n\nEXAMPLES:\n  sayukiclus final --dry-run\n  sayukiclus final"
    );
}

pub(crate) fn print_project_help() {
    println!(
        "USAGE:\n  sayukiclus project <SUBCOMMAND> [OPTIONS]\n\nSUBCOMMANDS:\n  init [TEMPLATE]          Write a project directory with stage configs and native backend templates\n\nINIT OPTIONS:\n      --template <NAME>    Project template: lab-gaussian-orca, lab-quick [default: lab-gaussian-orca]\n  -o, --output <DIR>       Output project directory [default: template-specific]\n      --force              Overwrite existing generated files\n      --print              Print sayuki.project.toml to stdout instead of writing files\n  -h, --help               Show this help\n\nEXAMPLES:\n  sayukiclus project init lab-gaussian-orca -o dopamine-job\n  sayukiclus project init lab-quick -o quick-job\n  sayukiclus project init --print"
    );
}

pub(crate) fn print_stage_help() {
    println!(
        "USAGE:\n  sayukiclus stage <SUBCOMMAND> [STAGE] [OPTIONS]\n\nSUBCOMMANDS:\n  list                    List stages from sayuki.project.toml\n  plan <STAGE>            Alias for dry-run\n  dry-run <STAGE>         Dry-run the stage using its configured command\n  run <STAGE>             Run the stage\n  submit <STAGE>          Submit a workflow scheduler stage\n  collect <STAGE>         Collect a workflow scheduler stage\n  status <STAGE>          Show scheduler/job summary and all frame status\n  failed <STAGE>          Show scheduler/job summary plus failed/cancelled/lost frames\n  log <STAGE> <FRAME>     Show the path and tail of one frame run.log\n  stop <STAGE> --frame N  Request cancellation for selected frame jobs\n  retry <STAGE> --failed  Rerun failed frame jobs with append/resume\n  clean <STAGE>           Remove selected frame work directories; dry-run by default\n  archive <STAGE>         Move selected frame work directories aside; dry-run by default\n\nBUILT-IN CHAINS:\n  final                   Run gaussian-thermo -> combine-free-energy -> final-isostat\n  standard-free-energy    Alias for final\n\nOPTIONS:\n  -p, --project <PATH>    Project file [default: sayuki.project.toml]\n      --no-query          Do not call squeue/qstat for status/failed views\n      --lines <N>         stage log only: number of run.log lines to print\n      --path-only         stage log only: print only the resolved run.log path\n      --failed            Required by retry; selects failed frames from the stage workdir\n      --frame <N>         Frame to stop\n      --frames <LIST>     Frames/ranges to stop, e.g. 3,7,10-12\n      --force             Apply clean/archive changes; otherwise preview only\n      --status <LIST>     clean/archive statuses: failed,cancelled,lost,missing-result,ok,bad,all\n      --archive-dir <DIR> Archive root for stage archive\n      --older-than <DAYS> clean/archive only: select older frame dirs\n      --include-active    clean/archive only: allow pending/running when explicitly selected\n  -h, --help              Show this help\n\nEXAMPLES:\n  sayukiclus stage list\n  sayukiclus stage dry-run crest\n  sayukiclus stage submit gaussian-optfreq\n  sayukiclus stage status gaussian-optfreq\n  sayukiclus stage status gaussian-optfreq --no-query\n  sayukiclus stage failed gaussian-optfreq\n  sayukiclus stage log gaussian-optfreq 37\n  sayukiclus stage stop gaussian-optfreq --frame 37\n  sayukiclus stage retry gaussian-optfreq --failed\n  sayukiclus stage archive gaussian-optfreq --force\n  sayukiclus stage clean gaussian-optfreq --force\n  sayukiclus stage collect gaussian-optfreq\n  sayukiclus stage run final"
    );
}

pub(crate) fn print_recipe_help() {
    println!(
        "USAGE:\n  sayukiclus recipe <SUBCOMMAND> [OPTIONS]\n\nSUBCOMMANDS:\n  list                    List available recipes\n  write <NAME>            Write a recipe task file\n\nWRITE OPTIONS:\n  -o, --output <PATH>     Output config path [default: <recipe>.toml]\n      --force             Overwrite an existing output file\n      --print             Print recipe to stdout instead of writing a file\n  -h, --help              Show this help\n\nEXAMPLES:\n  sayukiclus recipe list\n  sayukiclus recipe write xtb-preopt\n  sayukiclus recipe write crest-sample\n  sayukiclus recipe write orca-opt\n  sayukiclus recipe write orca-sp\n  sayukiclus recipe write orca-freq\n  sayukiclus recipe write gaussian-optfreq\n  sayukiclus recipe write orca-final-sp\n  sayukiclus recipe write final-free-energy\n  sayukiclus recipe write standard-free-energy\n  sayukiclus recipe write xtb-preopt -o xtb.toml\n  sayukiclus recipe write xtb-preopt --print"
    );
    println!("  sayukiclus recipe write gxtb-refine");
}

pub(crate) fn print_script_help() {
    println!(
        "USAGE:\n  sayukiclus script <SUBCOMMAND> [OPTIONS]\n\nSUBCOMMANDS:\n  write                   Write a Linux/POSIX workflow wrapper script\n\nWRITE OPTIONS:\n      --config <PATH>     Task file used by the wrapper [default: sayuki.toml]\n  -o, --output <PATH>     Output script path [default: run-sayuki.sh]\n      --force             Overwrite an existing output file\n      --print             Print script to stdout instead of writing a file\n      --no-doctor         Do not include a strict doctor preflight in the script\n  -h, --help              Show this help\n\nEXAMPLES:\n  sayukiclus script write --config sayuki.toml --output run-sayuki.sh\n  sayukiclus script write --config xtb-preopt.toml -o run-xtb.sh\n  SAYUKICLUS_SKIP_DOCTOR=1 ./run-sayuki.sh --dry-run"
    );
}

pub(crate) fn print_generate_help() {
    println!(
        "USAGE:\n  sayukiclus seed <SUBCOMMAND> [OPTIONS]\n  sayukiclus generate <SUBCOMMAND> [OPTIONS]\n\nALIASES:\n  seed, gen, generate      Same command family\n  torsion, gentor          Torsion seed generation\n  assemble, genmer, cluster Rigid-fragment assembly\n\nSUBCOMMANDS:\n  torsion                 Generate torsion conformers from explicit or auto-detected torsions\n  assemble                Assemble cluster/multimer seeds from fragment coordinate files\n\nEXAMPLES:\n  sayukiclus seed torsion --config gentor.toml\n  sayukiclus seed assemble --config genmer-host-guest.toml\n  sayukiclus gen torsion -i input.xyz -o traj.xyz --auto-torsions --report gentor.txt"
    );
}

pub(crate) fn print_gentor_help() {
    println!(
        "{}",
        "USAGE:\n  sayukiclus seed torsion [OPTIONS]\n  sayukiclus generate gentor [OPTIONS]\n\nOPTIONS:\n      --config <PATH>             Load [generate]/[gentor] config before CLI overrides\n  -i, --input <PATH>              Input single-frame coordinate file [default: input.xyz]\n  -o, --output <PATH>             Output multi-frame XYZ [default: traj.xyz]\n      --torsion <A-B-C-D>         1-based torsion; repeat or pass comma-separated entries\n      --torsion-file <PATH>       Read 1-based torsions from a text file, e.g. RDKit output\n      --auto-torsions             Detect simple non-ring rotatable bonds from the input geometry\n      --auto-include-bonds <A-B>  Keep only these 1-based central bonds from auto torsion detection\n      --auto-exclude-bonds <A-B>  Drop these 1-based central bonds from auto torsion detection\n      --auto-include-patterns <E-F> Keep auto torsions matching element patterns such as C-N or C-*\n      --auto-exclude-patterns <E-F> Drop auto torsions matching element patterns such as C-N or C-*\n      --auto-include-atoms <LIST> Keep auto torsions whose central bond touches these atoms\n      --auto-exclude-atoms <LIST> Drop auto torsions whose central bond touches these atoms\n      --rotor-mode <MODE>         Auto torsion mode: simple, rdkit-like, chemical [default: simple]\n      --count <N>                 Number of accepted frames to write [default: 24]\n      --seed <N>                  Deterministic random seed [default: 1]\n      --angle-step <DEG>          Torsion grid step; must divide 360 [default: 60]\n      --collision-min-distance <A> Reject nonbonded contacts below this distance [default: 0.75]\n      --dedup-thresh <A>          Reject distance-fingerprint duplicates within this RMS threshold\n      --max-attempts <N>          Maximum random attempts [default: count * 100]\n      --report <PATH>             Write a generator report\n      --angle-table <PATH>        Write TSV table of accepted frame torsion angles\n      --rotor-audit <PATH>        Write TSV table of automatic rotor decisions\n      --dry-run                   Validate and plan without writing output\n  -q, --quiet                     Suppress summary output\n  -h, --help                      Show this help"
            .replace(
                "simple, rdkit-like, chemical",
                "simple, rdkit-like, rdkit-strict, chemical",
            )
    );
}

pub(crate) fn print_genmer_help() {
    println!(
        "{}",
        concat!(
            "USAGE:\n",
            "  sayukiclus seed assemble [OPTIONS]\n",
            "  sayukiclus generate genmer [OPTIONS]\n\n",
            "OPTIONS:\n",
            "      --config <PATH>             Load [generate]/[genmer] config before CLI overrides\n",
            "      --fragment <PATH>           Fragment single-frame XYZ; repeat for multiple fragment types\n",
            "      --copies <N>                Copies of the most recent --fragment [default: 1]\n",
            "      --placement-preset <MODE>   Placement defaults: free, cluster, host-guest, or surface\n",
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
            "      --host-guest-region-label <I:LABEL> Treat same-label explicit regions as equivalent in symmetry/shape dedup\n",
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
            "      --dedup-mode <MODE>         Dedup fingerprint mode: distance, fragment, centroid, symmetry, or shape [default: distance]\n",
            "      --dedup-quantize <A>        Round dedup fingerprint distances to this Angstrom step before comparison\n",
            "      --dedup-audit <PATH>        Write full duplicate-match audit TSV\n",
            "      --assembly-table <PATH>     Write TSV table of accepted assembly frames\n",
            "      --rejection-audit <PATH>    Write TSV table of every rejected assembly attempt\n",
            "      --fragment-label <I:LABEL> Treat same-label fragment types as equivalent in fragment/centroid/symmetry/shape dedup\n",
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

pub(crate) fn print_run_worker_help() {
    println!(
        "USAGE:\n  sayukiclus run-worker --frame-dir <PATH>\n\nInternal scheduler worker. Generated Slurm/PBS scripts call this command for one prepared frame directory."
    );
}

pub(crate) fn print_run_pool_help() {
    println!(
        "USAGE:\n  sayukiclus run-pool --workdir <PATH>\n\nInternal scheduler pool supervisor. Generated Slurm/PBS pool scripts call this command once for a prepared stage work directory."
    );
}
