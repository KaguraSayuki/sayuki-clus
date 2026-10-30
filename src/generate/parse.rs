// Compact generate specs are shared by CLI flags and sayuki.toml parsing.
// Keep this module syntax-focused: it should turn Molclus-style short strings
// into typed specs, while chemistry validation against actual structures stays
// in the gentor/genmer execution paths. That split keeps config loading cheap
// and prevents parser aliases from learning geometry-specific assumptions.
use super::{
    BondSpec, GenmerAcceptanceQuota, GenmerCentroidRegion, GenmerDistanceWindow,
    GenmerFragmentLabel, GenmerPairDistance, GenmerPairDistanceWindow, GenmerRegionLabel,
    GenmerRegionRequirement, GentorBondPattern, Torsion,
};
use crate::text_file::read_user_text;
use crate::{Result, SayukiError};
use std::path::Path;

pub fn parse_torsion_spec(raw: &str) -> Result<Vec<Torsion>> {
    let normalized = raw.replace([',', ':', ';'], " ");
    let mut torsions = Vec::new();
    for item in normalized.split_whitespace() {
        let parts = item
            .split(['-', '_'])
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() != 4 {
            return Err(SayukiError::new(format!(
                "torsion spec expects 1-2-3-4 style entries, got {}",
                item
            )));
        }
        let mut indices = [0usize; 4];
        for (idx, part) in parts.iter().enumerate() {
            indices[idx] = part.parse::<usize>().map_err(|_| {
                SayukiError::new(format!(
                    "torsion atom index expects a positive integer, got {}",
                    part
                ))
            })?;
        }
        torsions.push(Torsion::new_one_based(
            indices[0], indices[1], indices[2], indices[3],
        )?);
    }
    if torsions.is_empty() {
        return Err(SayukiError::new("torsion spec is empty"));
    }
    Ok(torsions)
}

pub fn parse_torsion_file(path: &Path) -> Result<Vec<Torsion>> {
    let text = read_user_text(path)
        .map_err(|err| {
            SayukiError::new(format!(
                "failed to read torsion file {}: {}",
                path.display(),
                err
            ))
        })?
        .text;
    parse_torsion_file_text(&text, &path.display().to_string())
}

pub fn parse_torsion_file_text(text: &str, source: &str) -> Result<Vec<Torsion>> {
    // Torsion files are the lowest-friction bridge for external cheminformatics
    // tools such as RDKit: they can write the same one-based A-B-C-D labels
    // that users already pass on the CLI, while SayukiClus keeps all geometry
    // validation and rotor execution inside the Rust generator. Only `#`
    // starts a comment here so semicolon-separated torsion lists keep the same
    // meaning as `--torsion`.
    let mut torsions = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let stripped = line.split('#').next().unwrap_or("").trim();
        if stripped.is_empty() {
            continue;
        }
        let mut parsed = parse_torsion_spec(stripped)
            .map_err(|err| SayukiError::new(format!("{}:{}: {}", source, idx + 1, err)))?;
        torsions.append(&mut parsed);
    }
    if torsions.is_empty() {
        return Err(SayukiError::new(format!(
            "torsion file {} contains no torsion entries",
            source
        )));
    }
    Ok(torsions)
}

pub fn parse_bond_spec(raw: &str) -> Result<Vec<BondSpec>> {
    let normalized = raw.replace([',', ':', ';'], " ");
    let mut bonds = Vec::new();
    for item in normalized.split_whitespace() {
        let parts = item
            .split(['-', '_'])
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() != 2 {
            return Err(SayukiError::new(format!(
                "bond spec expects 1-2 style entries, got {}",
                item
            )));
        }
        let left = parts[0].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "bond atom index expects a positive integer, got {}",
                parts[0]
            ))
        })?;
        let right = parts[1].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "bond atom index expects a positive integer, got {}",
                parts[1]
            ))
        })?;
        bonds.push(BondSpec::new_one_based(left, right)?);
    }
    if bonds.is_empty() {
        return Err(SayukiError::new("bond spec is empty"));
    }
    Ok(bonds)
}

pub fn parse_gentor_bond_pattern_spec(raw: &str) -> Result<Vec<GentorBondPattern>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut patterns = Vec::new();
    for item in normalized.split_whitespace() {
        let parts = item
            .split(['-', '_', ':'])
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() != 2 {
            return Err(SayukiError::new(format!(
                "gentor bond pattern expects C-N or C-* style entries, got {}",
                item
            )));
        }
        patterns.push(GentorBondPattern::new(parts[0], parts[1])?);
    }
    if patterns.is_empty() {
        return Err(SayukiError::new("gentor bond pattern list is empty"));
    }
    Ok(patterns)
}

pub fn parse_gentor_atom_spec(raw: &str) -> Result<Vec<usize>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut atoms = Vec::new();
    for item in normalized.split_whitespace() {
        if let Some((start, end)) = item.split_once('-') {
            let start = parse_one_based_atom_index(start, item)?;
            let end = parse_one_based_atom_index(end, item)?;
            if start > end {
                return Err(SayukiError::new(format!(
                    "gentor atom range expects start <= end, got {}",
                    item
                )));
            }
            atoms.extend((start - 1)..=(end - 1));
        } else {
            atoms.push(parse_one_based_atom_index(item, item)? - 1);
        }
    }
    atoms.sort_unstable();
    atoms.dedup();
    if atoms.is_empty() {
        return Err(SayukiError::new("gentor atom list is empty"));
    }
    Ok(atoms)
}

fn parse_one_based_atom_index(raw: &str, item: &str) -> Result<usize> {
    let index = raw.parse::<usize>().map_err(|_| {
        SayukiError::new(format!(
            "gentor atom list expects positive integer atoms/ranges, got {}",
            item
        ))
    })?;
    if index == 0 {
        return Err(SayukiError::new(
            "gentor atom indices are 1-based and must be positive",
        ));
    }
    Ok(index)
}

pub fn parse_genmer_pair_distance_spec(raw: &str) -> Result<Vec<GenmerPairDistance>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut rules = Vec::new();
    for item in normalized.split_whitespace() {
        let (pair, distance) = item.split_once([':', '=']).ok_or_else(|| {
            SayukiError::new(format!(
                "genmer pair distance expects 1-2:3.4 style entries, got {}",
                item
            ))
        })?;
        let parts = pair
            .split(['-', '_'])
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() != 2 {
            return Err(SayukiError::new(format!(
                "genmer pair distance expects a 1-2 fragment pair, got {}",
                pair
            )));
        }
        let left = parts[0].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer pair distance fragment index expects a positive integer, got {}",
                parts[0]
            ))
        })?;
        let right = parts[1].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer pair distance fragment index expects a positive integer, got {}",
                parts[1]
            ))
        })?;
        let distance = distance.parse::<f64>().map_err(|_| {
            SayukiError::new(format!(
                "genmer pair distance expects a number after ':', got {}",
                distance
            ))
        })?;
        rules.push(GenmerPairDistance::new_one_based(left, right, distance)?);
    }
    if rules.is_empty() {
        return Err(SayukiError::new("genmer pair distance spec is empty"));
    }
    Ok(rules)
}

pub fn parse_genmer_pair_distance_window_spec(raw: &str) -> Result<Vec<GenmerPairDistanceWindow>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut rules = Vec::new();
    for item in normalized.split_whitespace() {
        let (pair, bounds) = item.split_once([':', '=']).ok_or_else(|| {
            SayukiError::new(format!(
                "genmer pair distance window expects 1-2:1.0-2.0 style entries, got {}",
                item
            ))
        })?;
        let parts = pair
            .split(['-', '_'])
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() != 2 {
            return Err(SayukiError::new(format!(
                "genmer pair distance window expects a 1-2 fragment pair, got {}",
                pair
            )));
        }
        let left = parts[0].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer pair distance window fragment index expects a positive integer, got {}",
                parts[0]
            ))
        })?;
        let right = parts[1].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer pair distance window fragment index expects a positive integer, got {}",
                parts[1]
            ))
        })?;
        let (min_distance, max_distance) = parse_genmer_distance_window_bounds(bounds, item)?;
        rules.push(GenmerPairDistanceWindow::new_one_based(
            left,
            right,
            min_distance,
            max_distance,
        )?);
    }
    if rules.is_empty() {
        return Err(SayukiError::new(
            "genmer pair distance window spec is empty",
        ));
    }
    Ok(rules)
}

pub fn parse_genmer_distance_window_spec(raw: &str) -> Result<Vec<GenmerDistanceWindow>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut windows = Vec::new();
    for item in normalized.split_whitespace() {
        let (min_distance, max_distance) = parse_genmer_distance_window_bounds(item, item)?;
        windows.push(GenmerDistanceWindow::new(min_distance, max_distance)?);
    }
    if windows.is_empty() {
        return Err(SayukiError::new("genmer distance window spec is empty"));
    }
    Ok(windows)
}

pub fn parse_genmer_centroid_region_spec(raw: &str) -> Result<Vec<GenmerCentroidRegion>> {
    let normalized = raw.replace(';', " ");
    let mut regions = Vec::new();
    for item in normalized.split_whitespace() {
        let (center, bounds) = item.split_once([':', '=']).ok_or_else(|| {
            SayukiError::new(format!(
                "genmer centroid region expects X,Y,Z:min-max entries, got {}",
                item
            ))
        })?;
        let center = parse_genmer_placement_center_spec(center)?;
        let (min_distance, max_distance) = parse_genmer_distance_window_bounds(bounds, item)?;
        regions.push(GenmerCentroidRegion::new(
            center,
            min_distance,
            max_distance,
        )?);
    }
    if regions.is_empty() {
        return Err(SayukiError::new("genmer centroid region spec is empty"));
    }
    Ok(regions)
}

fn parse_genmer_distance_window_bounds(raw: &str, item: &str) -> Result<(f64, f64)> {
    let bounds = raw.trim();
    let (min_raw, max_raw) = if let Some(parts) = bounds.split_once("..") {
        parts
    } else if let Some(parts) = bounds.split_once(':') {
        parts
    } else {
        let split = bounds
            .char_indices()
            .skip(1)
            .find(|(idx, ch)| {
                *ch == '-'
                    && bounds[..*idx]
                        .chars()
                        .last()
                        .is_some_and(|previous| previous != 'e' && previous != 'E')
            })
            .map(|(idx, _)| idx)
            .ok_or_else(|| {
                SayukiError::new(format!(
                    "genmer pair distance window expects min-max bounds in {}, got {}",
                    item, raw
                ))
            })?;
        (&bounds[..split], &bounds[split + 1..])
    };
    let min_distance = min_raw.trim().parse::<f64>().map_err(|_| {
        SayukiError::new(format!(
            "genmer pair distance window minimum expects a number in {}, got {}",
            item, min_raw
        ))
    })?;
    let max_distance = max_raw.trim().parse::<f64>().map_err(|_| {
        SayukiError::new(format!(
            "genmer pair distance window maximum expects a number in {}, got {}",
            item, max_raw
        ))
    })?;
    Ok((min_distance, max_distance))
}

pub fn parse_genmer_fixed_fragment_spec(raw: &str) -> Result<Vec<usize>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut fragments = Vec::new();
    for item in normalized.split_whitespace() {
        let index = item.parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer fixed fragments expect positive integer indices, got {}",
                item
            ))
        })?;
        if index == 0 {
            return Err(SayukiError::new(
                "genmer fixed fragment indices are 1-based and must be positive",
            ));
        }
        fragments.push(index);
    }
    if fragments.is_empty() {
        return Err(SayukiError::new("genmer fixed fragment spec is empty"));
    }
    Ok(fragments)
}

pub fn parse_genmer_fragment_label_spec(raw: &str) -> Result<Vec<GenmerFragmentLabel>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut labels = Vec::new();
    for item in normalized.split_whitespace() {
        let (fragment, label) = item.split_once([':', '=']).ok_or_else(|| {
            SayukiError::new(format!(
                "genmer fragment label expects I:LABEL entries, got {}",
                item
            ))
        })?;
        let fragment = fragment.parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer fragment label index expects a positive integer, got {}",
                fragment
            ))
        })?;
        labels.push(GenmerFragmentLabel::new_one_based(fragment, label)?);
    }
    if labels.is_empty() {
        return Err(SayukiError::new("genmer fragment label spec is empty"));
    }
    Ok(labels)
}

pub fn parse_genmer_region_label_spec(raw: &str) -> Result<Vec<GenmerRegionLabel>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut labels = Vec::new();
    for item in normalized.split_whitespace() {
        let (region, label) = item.split_once([':', '=']).ok_or_else(|| {
            SayukiError::new(format!(
                "genmer region label expects I:LABEL entries, got {}",
                item
            ))
        })?;
        let region = region.parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer region label index expects a positive integer, got {}",
                region
            ))
        })?;
        labels.push(GenmerRegionLabel::new_one_based(region, label)?);
    }
    if labels.is_empty() {
        return Err(SayukiError::new("genmer region label spec is empty"));
    }
    Ok(labels)
}

pub fn parse_genmer_acceptance_quota_spec(raw: &str) -> Result<Vec<GenmerAcceptanceQuota>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut quotas = Vec::new();
    for item in normalized.split_whitespace() {
        let (key, limit) = item
            .split_once('=')
            .or_else(|| item.rsplit_once(':'))
            .ok_or_else(|| {
                SayukiError::new(format!(
                    "genmer acceptance quota expects KEY=LIMIT entries, got {}",
                    item
                ))
            })?;
        let limit = limit.parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer acceptance quota limit expects a positive integer, got {}",
                limit
            ))
        })?;
        quotas.push(GenmerAcceptanceQuota::new(key, limit)?);
    }
    if quotas.is_empty() {
        return Err(SayukiError::new("genmer acceptance quota spec is empty"));
    }
    Ok(quotas)
}

pub fn parse_genmer_region_requirement_spec(raw: &str) -> Result<Vec<GenmerRegionRequirement>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut requirements = Vec::new();
    for item in normalized.split_whitespace() {
        let (key, minimum) = item
            .split_once('=')
            .or_else(|| item.rsplit_once(':'))
            .ok_or_else(|| {
                SayukiError::new(format!(
                    "genmer region requirement expects KEY=MINIMUM entries, got {}",
                    item
                ))
            })?;
        let minimum = minimum.parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer region requirement minimum expects a positive integer, got {}",
                minimum
            ))
        })?;
        requirements.push(GenmerRegionRequirement::new(key, minimum)?);
    }
    if requirements.is_empty() {
        return Err(SayukiError::new("genmer region requirement spec is empty"));
    }
    Ok(requirements)
}

pub fn parse_genmer_placement_center_spec(raw: &str) -> Result<[f64; 3]> {
    let parts = raw
        .replace([',', ';'], " ")
        .split_whitespace()
        .map(|part| {
            part.parse::<f64>().map_err(|_| {
                SayukiError::new(format!(
                    "genmer placement center expects numeric x,y,z values, got {}",
                    part
                ))
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if parts.len() != 3 {
        return Err(SayukiError::new(format!(
            "genmer placement center expects exactly three coordinates, got {} value(s)",
            parts.len()
        )));
    }
    if parts.iter().any(|value| !value.is_finite()) {
        return Err(SayukiError::new(
            "genmer placement center coordinates must be finite numbers",
        ));
    }
    Ok([parts[0], parts[1], parts[2]])
}

pub fn parse_genmer_placement_centers_spec(raw: &str) -> Result<Vec<[f64; 3]>> {
    let parts = raw
        .replace([',', ';'], " ")
        .split_whitespace()
        .map(|part| {
            part.parse::<f64>().map_err(|_| {
                SayukiError::new(format!(
                    "genmer placement centers expect numeric x,y,z triples, got {}",
                    part
                ))
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if parts.is_empty() || parts.len() % 3 != 0 {
        return Err(SayukiError::new(format!(
            "genmer placement centers expect one or more x,y,z triples, got {} value(s)",
            parts.len()
        )));
    }
    if parts.iter().any(|value| !value.is_finite()) {
        return Err(SayukiError::new(
            "genmer placement center coordinates must be finite numbers",
        ));
    }
    Ok(parts
        .chunks(3)
        .map(|chunk| [chunk[0], chunk[1], chunk[2]])
        .collect())
}
