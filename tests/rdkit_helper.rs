use std::path::PathBuf;
use std::process::Command;

fn python3() -> Option<String> {
    Command::new("python3")
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|_| "python3".to_string())
}

fn helper_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/rdkit_gentor_torsions.py")
}

#[test]
fn rdkit_helper_lists_smarts_presets_without_rdkit() {
    let Some(python) = python3() else {
        return;
    };
    let output = Command::new(python)
        .arg(helper_path())
        .arg("--list-smarts-presets")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("preset\tsmarts"));
    assert!(stdout.contains("lipinski\t[!$(*#*)&!D1]-&!@[!$(*#*)&!D1]"));
    assert!(stdout.contains("heavy\t"));
}

#[test]
fn rdkit_helper_formats_rejected_bond_audit_without_rdkit() {
    let Some(python) = python3() else {
        return;
    };
    let script = helper_path();
    let code = format!(
        r#"
import importlib.util
spec = importlib.util.spec_from_file_location("helper", {script:?})
helper = importlib.util.module_from_spec(spec)
spec.loader.exec_module(helper)

class Atom:
    def __init__(self, mol, idx, symbol, atomic_num):
        self._mol = mol
        self._idx = idx
        self._symbol = symbol
        self._atomic_num = atomic_num
        self._neighbors = []
    def GetIdx(self):
        return self._idx
    def GetSymbol(self):
        return self._symbol
    def GetAtomicNum(self):
        return self._atomic_num
    def GetNeighbors(self):
        return self._neighbors
    def GetOwningMol(self):
        return self._mol

class Mol:
    def __init__(self):
        self.atoms = [Atom(self, 0, "C", 6), Atom(self, 1, "C", 6)]
        self.atoms[0]._neighbors = [self.atoms[1]]
        self.atoms[1]._neighbors = [self.atoms[0]]
    def GetSubstructMatches(self, query):
        return [(0, 1)]
    def GetAtomWithIdx(self, idx):
        return self.atoms[idx]

class Chem:
    def MolFromSmarts(self, smarts):
        return object()

torsions, rejected = helper.torsions_from_matches(Mol(), helper.SMARTS_PRESETS["lipinski"], False, Chem())
assert torsions == []
print(helper.rejected_bond_table(rejected), end="")
"#,
        script = script.to_string_lossy()
    );
    let output = Command::new(python).arg("-c").arg(code).output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout,
        "central_bond\tcentral_elements\treason\n1-2\tC-C\tmissing-terminal\n"
    );
}
