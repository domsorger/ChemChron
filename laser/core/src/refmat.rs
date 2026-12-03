// SPDX-License-Identifier: GPL-3.0-or-later
//! Reference materials: accepted values with uncertainties, editable per
//! session and importable from a CSV file. The built-in list is a small
//! starting set of published values; each entry stays unconfirmed until the
//! user checks it against the certificate, because the accepted value decides
//! every result.

use crate::geochron::DecayConstants;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const K_R68: &str = "206Pb/238U";
pub const K_R75: &str = "207Pb/235U";
pub const K_R76: &str = "207Pb/206Pb";
pub const K_R82: &str = "208Pb/232Th";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RmValue {
    pub value: f64,
    /// Two sigma uncertainty in the same unit; 0 when unknown.
    pub unc2s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReferenceMaterial {
    pub name: String,
    /// Names that also match this material in sample labels.
    pub aliases: Vec<String>,
    pub matrix: String,
    pub source: String,
    /// True once somebody has checked the values against a certificate.
    pub confirmed: bool,
    /// Isotope ratios under their ratio key; element contents in ppm under the element symbol.
    pub values: BTreeMap<String, RmValue>,
}

impl ReferenceMaterial {
    pub fn get(&self, key: &str) -> Option<&RmValue> {
        self.values.get(key)
    }

    /// Does this label name the material, ignoring case and punctuation?
    pub fn matches_label(&self, label: &str) -> bool {
        let wanted = squash(label);
        if wanted.is_empty() {
            return false;
        }
        std::iter::once(&self.name)
            .chain(self.aliases.iter())
            .any(|n| squash(n) == wanted)
    }
}

fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Ratio values from a concordant age and its 2 sigma, in Ma (for synthetic
/// materials of the demo and tests).
pub fn ages(
    d: &DecayConstants,
    t68: f64,
    u68: f64,
    t76: f64,
    u76: f64,
    t82: Option<(f64, f64)>,
) -> BTreeMap<String, RmValue> {
    let mut v = BTreeMap::new();
    let r68 = d.r68(t68);
    let s68 = (d.r68(t68 + u68) - r68).abs();
    v.insert(K_R68.to_string(), RmValue { value: r68, unc2s: s68 });
    let r76 = d.r76(t76);
    let s76 = (d.r76(t76 + u76) - r76).abs();
    v.insert(K_R76.to_string(), RmValue { value: r76, unc2s: s76 });
    let r75 = r76 * r68 * d.u85;
    let rel = ((s68 / r68).powi(2) + (s76 / r76).powi(2)).sqrt();
    v.insert(K_R75.to_string(), RmValue { value: r75, unc2s: r75 * rel });
    if let Some((t, u)) = t82 {
        let r = d.r82(t);
        v.insert(K_R82.to_string(), RmValue { value: r, unc2s: (d.r82(t + u) - r).abs() });
    }
    v
}

/// The bundled reference list of the program (`assets/reference_materials.json`):
/// published materials only, each with its literature source. The laser part
/// takes its starting set from there, so both parts have the same values.
pub const BUNDLED_LIST: &str = include_str!("../../../assets/reference_materials.json");

/// The starting set of reference materials: the laser values of every entry of
/// the bundled list that has them, never confirmed (each lab checks them).
pub fn builtin(_d: &DecayConstants) -> Vec<ReferenceMaterial> {
    let Ok(serde_json::Value::Object(sections)) = serde_json::from_str::<serde_json::Value>(BUNDLED_LIST) else {
        return Vec::new();
    };
    let mut out: Vec<ReferenceMaterial> = Vec::new();
    for entries in sections.values() {
        let Some(entries) = entries.as_object() else { continue };
        for e in entries.values() {
            let Some(laser) = e.get("laser") else { continue };
            if let Ok(mut m) = serde_json::from_value::<ReferenceMaterial>(laser.clone()) {
                m.confirmed = false;
                if !out.iter().any(|x| x.name == m.name) {
                    out.push(m);
                }
            }
        }
    }
    out
}

pub fn find<'a>(db: &'a [ReferenceMaterial], name: &str) -> Option<&'a ReferenceMaterial> {
    db.iter().find(|m| m.name == name)
}

/// Import `material,quantity,value,unc2s[,source]` rows, adding to or updating
/// the list. Imported values count as confirmed: they are the lab's own.
pub fn merge_csv(db: &mut Vec<ReferenceMaterial>, text: &str) -> Result<usize, String> {
    let mut count = 0;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cells: Vec<&str> = line.split(',').map(str::trim).collect();
        if index == 0 && cells.len() >= 3 && cells[2].parse::<f64>().is_err() {
            continue;
        }
        if cells.len() < 3 {
            return Err(format!("Line {}: expected material, quantity, value, uncertainty.", index + 1));
        }
        let value: f64 = cells[2]
            .parse()
            .map_err(|_| format!("Line {}: \"{}\" is not a number.", index + 1, cells[2]))?;
        let unc2s: f64 = cells.get(3).and_then(|c| c.parse().ok()).unwrap_or(0.0);
        let position = match db.iter().position(|m| m.name == cells[0]) {
            Some(p) => p,
            None => {
                db.push(ReferenceMaterial {
                    name: cells[0].to_string(),
                    aliases: Vec::new(),
                    matrix: String::new(),
                    source: String::new(),
                    confirmed: true,
                    values: BTreeMap::new(),
                });
                db.len() - 1
            }
        };
        let m = &mut db[position];
        m.values.insert(cells[1].to_string(), RmValue { value, unc2s });
        m.confirmed = true;
        m.source = cells.get(4).map_or_else(|| "Imported from a file".to_string(), |s| s.to_string());
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_match_regardless_of_punctuation() {
        let d = DecayConstants::default();
        let db = builtin(&d);
        let m = find(&db, "NIST610").unwrap();
        assert!(m.matches_label("nist-610"));
        assert!(m.matches_label("SRM 610"));
        assert!(!m.matches_label("NIST612"));
        assert!(find(&db, "44069").unwrap().matches_label("M44"));
    }

    #[test]
    fn the_starting_set_is_the_bundled_list() {
        let db = builtin(&DecayConstants::default());
        // only the published materials of the bundled list, each with its source, none confirmed
        assert!(db.len() >= 25, "{}", db.len());
        assert!(db.iter().all(|m| !m.confirmed));
        assert!(db.iter().all(|m| !m.source.is_empty()));
        assert!(db.iter().all(|m| BUNDLED_LIST.contains(&format!("\"name\": \"{}\"", m.name))));
        // Trebilcock with its published, reversely discordant values (not concordant at 272 Ma)
        let t = find(&db, "Trebilcock").unwrap();
        assert!((t.get(K_R68).unwrap().value - 0.04439).abs() < 1e-9);
        // MI506 is also found by its alternative name
        assert!(find(&db, "MI506").unwrap().matches_label("MDI"));
        for need in ["TS-Mnz", "Diamantina", "GJ-1", "FC1", "NIST610", "NIST612", "NIST614", "NIST616"] {
            assert!(find(&db, need).is_some(), "{need}");
        }
    }

    #[test]
    fn csv_import_adds_a_lab_value_and_marks_it_confirmed() {
        let mut db = Vec::new();
        let n = merge_csv(
            &mut db,
            "material,quantity,value,unc2s\nSYN-LAB1,206Pb/238U,0.0680,0.0004,Lab sheet 2025\nSYN-LAB1,U,5000,100\n",
        )
        .unwrap();
        assert_eq!(n, 2);
        assert!(db[0].confirmed);
        assert_eq!(db[0].get("U").unwrap().value, 5000.0);
    }

    #[test]
    fn csv_import_reports_a_bad_number_with_its_line() {
        let mut db = Vec::new();
        let e = merge_csv(&mut db, "material,quantity,value\nSYN-LAB1,206Pb/238U,abc\nSYN-LAB1,U,5000\n").unwrap_err();
        assert!(e.contains("Line 2"), "{e}");
    }
}
