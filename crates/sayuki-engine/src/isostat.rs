//! Isostat on files: reading the ensemble, writing `cluster.xyz`, the text
//! report, and every extra output a run requests.
//!
//! The decisions are `crate::isostat`, which may not touch files; the HTML
//! page is `sayuki_web`. This module re-exports core's isostat so engine and CLI
//! code import one module, and adds only reading, writing, and the checks that
//! need the file system, such as two outputs naming the same file.

use crate::coordinates::read_coordinate_frames;
use crate::safe_write::atomic_write;
use crate::xyz::{read_xyz_in_unit, write_xyz, EnergyUnit};
use sayuki_core::frame_list::parse_frame_list;
use sayuki_core::{Result, SayukiError};
use sayuki_web::{isostat_html, DEFAULT_HTML_MAX_MEMBERS};
use std::fs;
use std::path::{Component, Path, PathBuf};

pub use sayuki_core::isostat::*;

/// Read the configured topology reference without clustering anything. Workflows
/// call this before their source stage: isostat runs last, so an unreadable
/// reference would otherwise surface only after the expensive jobs had finished.
pub fn check_topology_reference(options: &IsostatOptions) -> Result<()> {
    resolve_topology_reference(options, |path| read_coordinate_frames(path)).map(|_| ())
}

pub fn analyze_isostat(
    input_path: impl AsRef<Path>,
    options: &IsostatOptions,
) -> Result<IsostatAnalysis> {
    let frames = read_xyz_in_unit(
        input_path,
        options.energy_keys.as_deref(),
        options.energy_unit.unwrap_or(EnergyUnit::Hartree),
    )?;
    analyze_frames(frames, options, |path| read_coordinate_frames(path))
}

pub fn run_isostat(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    options: &IsostatOptions,
) -> Result<IsostatResult> {
    let analysis = analyze_isostat(input_path, options)?;
    write_cluster_xyz(output_path, &analysis.result)?;
    Ok(analysis.result)
}

pub fn write_cluster_xyz(path: impl AsRef<Path>, result: &IsostatResult) -> Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    atomic_write(path, cluster_xyz_text(result)?.as_bytes())
}

pub fn write_report(
    path: impl AsRef<Path>,
    result: &IsostatResult,
    input_path: Option<&Path>,
    output_path: Option<&Path>,
) -> Result<()> {
    fs::write(path, report_text(result, input_path, output_path))?;
    Ok(())
}

pub fn write_cluster_members(
    path: impl AsRef<Path>,
    result: &IsostatResult,
    alignments: &[Vec<MemberAlignment>],
    clusters: &[usize],
    align: bool,
) -> Result<()> {
    write_xyz(
        path,
        &extraction_frames(result, alignments, clusters, align)?,
    )
}

/// Extra files one isostat run may write beside `cluster.xyz`.
#[derive(Clone, Debug)]
pub struct IsostatOutputs {
    pub json: Option<PathBuf>,
    pub tsv: Option<PathBuf>,
    pub html: Option<PathBuf>,
    pub html_max_members: usize,
    pub sweep: SweepRequest,
    pub sweep_output: Option<PathBuf>,
    pub extract_clusters: Option<Vec<usize>>,
    pub extract_output: Option<PathBuf>,
    pub extract_align: bool,
}

impl Default for IsostatOutputs {
    fn default() -> Self {
        Self {
            json: None,
            tsv: None,
            html: None,
            html_max_members: DEFAULT_HTML_MAX_MEMBERS,
            sweep: SweepRequest::default(),
            sweep_output: None,
            extract_clusters: None,
            extract_output: None,
            extract_align: true,
        }
    }
}

impl IsostatOutputs {
    /// Parse a cluster list such as `1,3-5`. Clusters are numbered like frames,
    /// so this reuses that syntax and names the right option in its errors.
    pub fn parse_cluster_list(raw: &str, label: &str) -> Result<Vec<usize>> {
        parse_frame_list(raw)
            .map_err(|err| SayukiError::new(err.to_string().replace("--frames", label)))
    }

    /// The report page has a sweep section, so `--html` turns the sweep on
    /// unless the user said otherwise. An explicit `--no-sweep` wins over
    /// everything: the sweep is the one optional step here that can take a
    /// noticeable share of the run time.
    pub fn sweep_wanted(&self) -> bool {
        self.sweep
            .enabled
            .unwrap_or(self.html.is_some() || self.sweep_output.is_some() || self.sweep.has_axes())
    }

    pub fn extract_path(&self) -> PathBuf {
        self.extract_output
            .clone()
            .unwrap_or_else(|| PathBuf::from(DEFAULT_EXTRACT_OUTPUT))
    }

    /// Files this configuration would write, labelled as the CLI announces them.
    pub fn targets(&self) -> Vec<(&'static str, PathBuf)> {
        let mut targets = Vec::new();
        if let Some(path) = &self.json {
            targets.push(("json", path.clone()));
        }
        if let Some(path) = &self.tsv {
            targets.push(("tsv", path.clone()));
        }
        if let (Some(path), true) = (&self.sweep_output, self.sweep_wanted()) {
            targets.push(("sweep", path.clone()));
        }
        if self.extract_clusters.is_some() {
            targets.push(("cluster members", self.extract_path()));
        }
        if let Some(path) = &self.html {
            targets.push(("html", path.clone()));
        }
        targets
    }

    fn needs_alignment(&self) -> bool {
        self.json.is_some()
            || self.tsv.is_some()
            || self.html.is_some()
            || self.extract_clusters.is_some()
    }

    /// Catch mistakes that would otherwise surface after clustering, or that
    /// would overwrite the input. `-o` and `--report` are not checked against
    /// `-i` here: in-place cluster output is existing behaviour.
    pub fn validate(&self, input: &Path, output: &Path, report: Option<&Path>) -> Result<()> {
        if self.extract_output.is_some() && self.extract_clusters.is_none() {
            return Err(SayukiError::new(
                "--extract-output needs --extract-clusters to select what to write",
            ));
        }
        if self.html_max_members == 0 && self.html.is_some() {
            return Err(SayukiError::new("--html-max-members must be positive"));
        }
        let mut taken = vec![
            ("input", comparable_path(input)),
            ("output", comparable_path(output)),
        ];
        if let Some(report) = report {
            taken.push(("report", comparable_path(report)));
        }
        for (label, path) in self.targets() {
            let path = comparable_path(&path);
            if let Some((other, _)) = taken.iter().find(|(_, known)| *known == path) {
                return Err(SayukiError::new(format!(
                    "{} output {} must differ from the {} path",
                    label,
                    path.display(),
                    other
                )));
            }
            taken.push((label, path));
        }
        Ok(())
    }
}

impl IsostatOutputs {
    /// Everything that can be rejected without reading the ensemble. A workflow
    /// runs isostat last, so this runs before its source stage: a mistyped
    /// request should cost seconds, not the queue time of the frame jobs.
    pub fn preflight(
        &self,
        input: &Path,
        output: &Path,
        report: Option<&Path>,
        options: &IsostatOptions,
    ) -> Result<()> {
        self.validate(input, output, report)?;
        if self.sweep_wanted() {
            planned_sweep_grid(options, &self.sweep)?;
        }
        Ok(())
    }
}

fn comparable_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| {
        path.components()
            .filter(|component| !matches!(component, Component::CurDir))
            .collect()
    })
}

/// What a completed run produced. `written` lists the extra files in the order
/// the CLI announces them.
#[derive(Clone, Debug)]
pub struct IsostatRun {
    pub result: IsostatResult,
    pub sweep: Option<SweepResult>,
    pub written: Vec<(&'static str, PathBuf)>,
}

impl IsostatRun {
    pub fn sweep_table(&self) -> Option<String> {
        self.sweep.as_ref().map(sweep_table)
    }
}

/// Run isostat and write `cluster.xyz` plus every requested extra output.
///
/// Everything that can reject the request happens before the first write:
/// clustering, the cluster selection, and the sweep grid. A run that fails on a
/// bad option therefore leaves the output directory as it found it, which
/// matters because downstream stages treat `cluster.xyz` as proof of completion.
pub fn run_isostat_outputs(
    input: &Path,
    output: &Path,
    report: Option<&Path>,
    options: &IsostatOptions,
    outputs: &IsostatOutputs,
) -> Result<IsostatRun> {
    outputs.validate(input, output, report)?;
    let analysis = analyze_isostat(input, options)?;
    let result = analysis.result;
    if let Some(clusters) = &outputs.extract_clusters {
        validate_extraction(clusters, &result)?;
    }
    let sweep = outputs
        .sweep_wanted()
        .then(|| sweep_thresholds(&analysis.frames, &analysis.options, &outputs.sweep))
        .transpose()?;
    let alignments = if outputs.needs_alignment() {
        align_members(&result)
    } else {
        Vec::new()
    };
    let paths = ExportPaths {
        input: Some(input),
        output: Some(output),
    };

    write_cluster_xyz(output, &result)?;
    if let Some(path) = &outputs.json {
        let text = isostat_json(&result, &alignments, sweep.as_ref(), paths);
        atomic_write(path, text.as_bytes())?;
    }
    if let Some(path) = &outputs.tsv {
        atomic_write(path, isostat_tsv(&result, &alignments, paths).as_bytes())?;
    }
    if let (Some(path), Some(sweep)) = (&outputs.sweep_output, sweep.as_ref()) {
        atomic_write(path, sweep_tsv(sweep).as_bytes())?;
    }
    if let Some(clusters) = &outputs.extract_clusters {
        write_cluster_members(
            outputs.extract_path(),
            &result,
            &alignments,
            clusters,
            outputs.extract_align,
        )?;
    }
    if let Some(path) = &outputs.html {
        let page = isostat_html(
            &result,
            &alignments,
            sweep.as_ref(),
            paths,
            outputs.html_max_members,
        );
        atomic_write(path, page.as_bytes())?;
    }
    Ok(IsostatRun {
        result,
        sweep,
        written: outputs.targets(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cluster_lists_name_the_option_in_their_errors() {
        assert_eq!(
            IsostatOutputs::parse_cluster_list("1,3-4", "--extract-clusters").unwrap(),
            vec![1, 3, 4]
        );
        let error = IsostatOutputs::parse_cluster_list("3-1", "--extract-clusters").unwrap_err();
        assert!(error.to_string().contains("--extract-clusters"));
        assert!(!error.to_string().contains("--frames"));
    }

    #[test]
    fn outputs_must_not_overwrite_the_input_or_each_other() {
        let input = Path::new("examples/isomers.xyz");
        let output = Path::new("cluster.xyz");
        let same_as_input = IsostatOutputs {
            json: Some(PathBuf::from("./examples/isomers.xyz")),
            ..IsostatOutputs::default()
        };
        let error = same_as_input.validate(input, output, None).unwrap_err();
        assert!(error.to_string().contains("input"));

        let colliding = IsostatOutputs {
            json: Some(PathBuf::from("out.dat")),
            tsv: Some(PathBuf::from("./out.dat")),
            ..IsostatOutputs::default()
        };
        assert!(colliding.validate(input, output, None).is_err());

        let orphan = IsostatOutputs {
            extract_output: Some(PathBuf::from("members.xyz")),
            ..IsostatOutputs::default()
        };
        let error = orphan.validate(input, output, None).unwrap_err();
        assert!(error.to_string().contains("--extract-clusters"));
    }

    #[test]
    fn html_turns_the_sweep_on_unless_it_was_refused() {
        let mut outputs = IsostatOutputs::default();
        assert!(!outputs.sweep_wanted());
        outputs.html = Some(PathBuf::from("report.html"));
        assert!(outputs.sweep_wanted());
        outputs.sweep.enabled = Some(false);
        assert!(!outputs.sweep_wanted());
    }
}
