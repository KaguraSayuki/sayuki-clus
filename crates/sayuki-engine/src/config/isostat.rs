use super::SayukiConfig;
use sayuki_core::isostat::{
    parse_atom_exclusion, parse_atom_selection, parse_dihedral_selection, parse_isostat_mode,
    IsostatOptions, IsostatOutputs, SweepRequest, TopologyMode,
};
use sayuki_core::xyz::EnergyUnit;
use sayuki_core::{Result, SayukiError};

// Isostat config maps CREGEN-like cleanup controls into the strongly typed
// options object. Keep topology-reference auto-enabling here: it is a config
// convenience, while the isostat engine itself still receives an explicit mode.
impl SayukiConfig {
    pub fn apply_isostat(&self, options: &mut IsostatOptions) -> Result<()> {
        if let Some(value) = self.string("isostat", &["mode"])? {
            options.mode = parse_isostat_mode(&value)?;
        }
        // Alias order is intentional: complete, user-facing names win when a
        // new task file and an older shorthand both appear. The shorthands stay
        // here as compatibility aliases because many alpha-era examples and
        // downstream wrappers used CREGEN/Molclus-style abbreviated names.
        if let Some(value) = self.f64(
            "isostat",
            &[
                "geometry_threshold",
                "structure_threshold",
                "geom_thresh",
                "geom_threshold",
            ],
        )? {
            options.geom_threshold = value;
        }
        if let Some(value) = self.f64(
            "isostat",
            &["energy_threshold", "energy_threshold_kcal", "energy_thresh"],
        )? {
            options.energy_threshold_kcal = Some(value);
        }
        if let Some(value) =
            self.f64("isostat", &["energy_window", "energy_window_kcal", "ewin"])?
        {
            options.energy_window_kcal = Some(value);
        }
        if let Some(value) = self.f64(
            "isostat",
            &["rmsd_threshold", "rmsd_threshold_angstrom", "rmsd_thresh"],
        )? {
            options.rmsd_threshold_angstrom = Some(value);
        }
        if let Some(value) = self.f64(
            "isostat",
            &[
                "rotational_constant_threshold",
                "rotational_threshold",
                "rot_threshold",
                "rot_thresh",
                "bthr",
            ],
        )? {
            options.rotational_threshold = Some(value);
        }
        if let Some(value) = self.f64(
            "isostat",
            &[
                "boltzmann_threshold",
                "population_threshold",
                "min_population",
                "min_boltzmann_weight",
                "boltzmann_thresh",
            ],
        )? {
            options.boltzmann_threshold = Some(value);
        }
        if let Some(value) = self.f64(
            "isostat",
            &[
                "cumulative_population",
                "population_coverage",
                "cumulative_boltzmann",
                "cum_pop",
            ],
        )? {
            options.cumulative_population = Some(value);
        }
        if let Some(value) = self.bool("isostat", &["mirror_degeneracy", "mirror_degen"])? {
            options.mirror_degeneracy = value;
        }
        if let Some(value) = self.f64("isostat", &["temperature", "t"])? {
            options.temperature = Some(value);
        }
        if let Some(value) = self.usize("isostat", &["top"])? {
            options.top = Some(value);
        }
        if let Some(value) = self.string_list("isostat", &["energy_key", "energy_keys"])? {
            if !value.is_empty() {
                options.energy_keys = Some(value);
            }
        }
        if let Some(value) = self.string("isostat", &["energy_unit"])? {
            options.energy_unit = Some(EnergyUnit::parse_label(&value)?);
        }
        if let Some(value) = self.string_list(
            "isostat",
            &["subrmsd_atoms", "subrmsd", "rmsd_atoms", "compare_atoms"],
        )? {
            if !value.is_empty() {
                options.subrmsd_atoms = Some(parse_atom_selection(&value.join(","))?);
            }
        }
        if let Some(value) = self.bool("isostat", &["pca", "cluster_analysis"])? {
            options.pca = value;
        }
        if let Some(value) = self.usize("isostat", &["pca_components", "pccap", "pc_cap"])? {
            options.pca_components = value;
        }
        if let Some(value) =
            self.string_list("isostat", &["pca_exclude_atoms", "pcaex", "pca_exclude"])?
        {
            if !value.is_empty() {
                options.pca_exclude_atoms = Some(parse_atom_exclusion(&value.join(","))?);
            }
        }
        if let Some(value) = self.string_list(
            "isostat",
            &[
                "dihedral_pca",
                "dihedral_pca_dihedrals",
                "dihedrals",
                "torsions",
            ],
        )? {
            if !value.is_empty() {
                options.dihedral_pca = Some(parse_dihedral_selection(&value.join(","))?);
            }
        }
        if let Some(value) = self.usize(
            "isostat",
            &["kmeans", "k_means", "dihedral_kmeans", "dihedral_k_means"],
        )? {
            options.dihedral_kmeans = Some(value);
        }
        if let Some(value) =
            self.string("isostat", &["topology", "topology_check", "topology_mode"])?
        {
            options.topology_mode = parse_topology_mode(&value)?;
        }
        if let Some(value) = self.f64("isostat", &["topology_scale", "bond_scale"])? {
            options.topology_scale = value;
        }
        if let Some(value) = self.path(
            "isostat",
            &[
                "topology_reference",
                "reference",
                "reference_topology",
                "origin",
            ],
        )? {
            options.topology_reference_path = Some(value);
            if options.topology_mode == TopologyMode::Off {
                options.topology_mode = TopologyMode::Filter;
            }
        }
        Ok(())
    }
}

// Output settings mirror the CLI flags in `parse_isostat_output_arg`. Lists go
// through the same parsers, so a grid means the same thing in a task file and on
// the command line. A grid or output path without an explicit `sweep` key leaves
// `enabled` unset and the sweep still runs, because `sweep_wanted` infers it. An
// explicit `sweep = false` keeps a template's grid in place while switching the
// sweep off.
impl SayukiConfig {
    pub fn apply_isostat_outputs(&self, outputs: &mut IsostatOutputs) -> Result<()> {
        if let Some(value) = self.path("isostat", &["json", "json_output", "json_path"])? {
            outputs.json = Some(value);
        }
        if let Some(value) = self.path("isostat", &["tsv", "tsv_output", "tsv_path"])? {
            outputs.tsv = Some(value);
        }
        if let Some(value) = self.path("isostat", &["html", "html_output", "html_path"])? {
            outputs.html = Some(value);
        }
        if let Some(value) = self.usize("isostat", &["html_max_members"])? {
            outputs.html_max_members = value;
        }
        if let Some(value) = self.bool("isostat", &["sweep"])? {
            outputs.sweep.enabled = Some(value);
        }
        if let Some(value) = self.string_list("isostat", &["sweep_energy"])? {
            outputs.sweep.energy_kcal = Some(SweepRequest::parse_thresholds(
                &value.join(" "),
                "[isostat].sweep_energy",
            )?);
        }
        if let Some(value) = self.string_list("isostat", &["sweep_geometry", "sweep_geom"])? {
            outputs.sweep.geometry_angstrom = Some(SweepRequest::parse_thresholds(
                &value.join(" "),
                "[isostat].sweep_geometry",
            )?);
        }
        if let Some(value) = self.string_list("isostat", &["sweep_rmsd"])? {
            outputs.sweep.rmsd_angstrom = Some(SweepRequest::parse_rmsd_thresholds(
                &value.join(" "),
                "[isostat].sweep_rmsd",
            )?);
        }
        if let Some(value) = self.path("isostat", &["sweep_output", "sweep_path"])? {
            outputs.sweep_output = Some(value);
        }
        if let Some(value) = self.string_list("isostat", &["extract_clusters"])? {
            outputs.extract_clusters = Some(IsostatOutputs::parse_cluster_list(
                &value.join(","),
                "[isostat].extract_clusters",
            )?);
        }
        if let Some(value) = self.path("isostat", &["extract_output", "extract_path"])? {
            outputs.extract_output = Some(value);
        }
        if let Some(value) = self.bool("isostat", &["extract_align"])? {
            outputs.extract_align = value;
        }
        Ok(())
    }
}

fn parse_topology_mode(raw: &str) -> Result<TopologyMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "false" | "no" => Ok(TopologyMode::Off),
        "filter" | "on" | "true" | "yes" => Ok(TopologyMode::Filter),
        other => Err(SayukiError::new(format!(
            "topology mode expects off or filter, got {}",
            other
        ))),
    }
}
