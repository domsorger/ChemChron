// SPDX-License-Identifier: GPL-3.0-or-later
//! Calibration checks for trace elements:
//!
//! * every reference material of the session against its accepted values,
//!   element by element and side by side, with what calibrating an element
//!   with another material would change;
//! * each reference spot against the other spots of its group: a spot that
//!   was mislabelled or missed (a different glass, the mount) stands out by
//!   its sensitivities, and the material it does look like is named.

use super::Reduction;
use crate::model::*;
use crate::stats;

/// One reference material for one element.
#[derive(Clone, Debug)]
pub struct MaterialCell {
    pub group: u64,
    /// Measured / accepted (1 = agrees).
    pub ratio: f64,
    /// 2 standard errors of the ratio over the spots (from the single spot's
    /// own uncertainty when there is only one).
    pub ratio2se: f64,
    pub n: usize,
}

/// One element: every reference material of the session that has an accepted value.
#[derive(Clone, Debug)]
pub struct MaterialRow {
    pub channel: usize,
    /// The group the channel is calibrated with.
    pub cal_group: u64,
    pub cells: Vec<MaterialCell>,
    /// The material whose use would bring the others closest to their accepted
    /// values (median relative difference), when that is clearly better than
    /// the one used; needs three materials or more.
    pub suggested: Option<u64>,
    /// Median |difference| of the other materials with the material used and
    /// with the suggested one (fractions).
    pub spread_now: f64,
    pub spread_suggested: f64,
}

/// Groups of the session that are reference materials, in session order.
pub fn material_groups(session: &Session) -> Vec<u64> {
    session.groups.iter().filter(|g| g.kind == GroupKind::ReferenceMaterial && session.rm_of(g.id).is_some()).map(|g| g.id).collect()
}

/// Median relative difference of the other materials when calibrating with `h`.
fn spread_with(cells: &[MaterialCell], h: usize) -> f64 {
    let others: Vec<f64> = cells
        .iter()
        .enumerate()
        .filter(|(i, c)| *i != h && c.ratio > 0.0)
        .map(|(_, c)| (c.ratio / cells[h].ratio).ln().abs())
        .collect();
    if others.is_empty() {
        f64::NAN
    } else {
        stats::median(&others).exp() - 1.0
    }
}

/// Every element with its reference materials side by side.
pub fn material_matrix(session: &Session, red: &Reduction) -> Vec<MaterialRow> {
    let Some(te) = red.te.as_ref() else { return Vec::new() };
    let groups = material_groups(session);
    let mut out = Vec::new();
    for (channel, cal) in te.calibrations.iter().enumerate() {
        let Some(cal) = cal else { continue };
        let Some(element) = session.inputs.channels[channel].isotope.as_ref().map(|i| i.element.clone()) else { continue };
        let mut cells = Vec::new();
        for g in &groups {
            let Some(accepted) = session.rm_of(*g).and_then(|m| m.get(&element)).map(|v| v.value).filter(|v| *v > 0.0) else { continue };
            let values: Vec<(f64, f64)> = session
                .selections
                .iter()
                .zip(&red.selections)
                .filter(|(s, _)| s.group == *g && !s.excluded && s.inclusion.is_none())
                .filter_map(|(_, r)| r.te.get(channel)?.as_ref().map(|v| (v.ppm / accepted, v.prop2s / accepted)))
                .filter(|v| v.0.is_finite())
                .collect();
            if values.is_empty() {
                continue;
            }
            let n = values.len();
            let ratios: Vec<f64> = values.iter().map(|v| v.0).collect();
            let mean = ratios.iter().sum::<f64>() / n as f64;
            let ratio2se = if n >= 2 {
                let var = ratios.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
                2.0 * (var / n as f64).sqrt()
            } else {
                values[0].1
            };
            cells.push(MaterialCell { group: *g, ratio: mean, ratio2se, n });
        }
        if cells.is_empty() {
            continue;
        }
        let used = cells.iter().position(|c| c.group == cal.group);
        let spread_now = used.map_or(f64::NAN, |h| spread_with(&cells, h));
        let mut suggested = None;
        let mut spread_suggested = spread_now;
        if cells.len() >= 3 {
            let best = (0..cells.len())
                .map(|h| (h, spread_with(&cells, h)))
                .filter(|(_, s)| s.is_finite())
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((h, s)) = best {
                // only when clearly better (two percentage points and a third less)
                if Some(h) != used && (!spread_now.is_finite() || (s < spread_now - 0.02 && s < 0.67 * spread_now)) {
                    suggested = Some(cells[h].group);
                    spread_suggested = s;
                }
            }
        }
        out.push(MaterialRow { channel, cal_group: cal.group, cells, suggested, spread_now, spread_suggested });
    }
    out
}

/// One reference spot compared with the other spots of its group.
#[derive(Clone, Debug)]
pub struct SpotCheck {
    pub id: u64,
    pub label: String,
    pub group: u64,
    /// How far the spot's pattern of sensitivities (counts per µg/g, element
    /// by element) lies from that of its group's neighbouring spots, after
    /// removing its overall yield: the median difference as a fraction (0.05 = 5 %).
    pub off: f64,
    /// The spot's overall yield relative to its neighbours (1 = the same).
    /// Spots scatter by some tens of percent; a factor of 4 is not a yield.
    pub level: f64,
    /// The usual `off` of the group's spots (median).
    pub typical: f64,
    /// Channels compared.
    pub n_channels: usize,
    /// Off by much more than the group's other spots, or at a level no yield explains.
    pub unlike: bool,
    /// Another reference material of the session the spot fits much better:
    /// (group, its `off`).
    pub looks_like: Option<(u64, f64)>,
}

/// Sensitivity of a spot for each channel if it were the given material:
/// counts per µg/g (baseline removed), for channels clearly above zero.
fn sensitivities(session: &Session, red: &Reduction, index: usize, material: &crate::refmat::ReferenceMaterial) -> Vec<Option<f64>> {
    let r = &red.selections[index];
    session
        .inputs
        .channels
        .iter()
        .enumerate()
        .map(|(c, ch)| {
            let e = ch.isotope.as_ref()?.element.clone();
            if e == "Hg" {
                return None;
            }
            let content = material.get(&e)?.value;
            let m = r.cps.get(c)?;
            (content > 0.0 && m.n >= 3 && m.mean > 0.0 && m.mean > m.se2).then(|| m.mean / content)
        })
        .collect()
}

/// A spot against a reference: (pattern, level, channels). With d = ln(spot /
/// reference) per channel and L their median, the pattern is median |d − L|
/// and the level L (both natural logs).
fn distance(spot: &[Option<f64>], reference: &[Option<f64>]) -> (f64, f64, usize) {
    let d: Vec<f64> = spot
        .iter()
        .zip(reference)
        .filter_map(|(a, b)| Some((a.as_ref()? / b.as_ref()?).ln()))
        .filter(|x| x.is_finite())
        .collect();
    if d.is_empty() {
        return (f64::NAN, f64::NAN, 0);
    }
    let level = stats::median(&d);
    let dev: Vec<f64> = d.iter().map(|x| (x - level).abs()).collect();
    (stats::median(&dev), level, d.len())
}

/// Fewest channels for a spot check.
const MIN_CHANNELS: usize = 5;
/// Overall level (yield) factor beyond which a spot is not its material.
const MAX_LEVEL: f64 = 4.0;

/// One number for "how unlike": the pattern, plus the part of the level
/// beyond a factor of two (yields vary by less).
fn score(pattern: f64, level: f64) -> f64 {
    pattern + (level.abs() - 2f64.ln()).max(0.0)
}

/// Each reference spot against the other spots of its group (groups with two
/// spots or more). The reference sensitivity of a channel is the median of
/// the group's three spots nearest in time (the sensitivity drifts), never
/// including the spot itself, so one odd spot can't hide itself.
pub fn spot_checks(session: &Session, red: &Reduction) -> Vec<SpotCheck> {
    let groups = material_groups(session);
    let mut out = Vec::new();
    for g in &groups {
        let Some(material) = session.rm_of(*g) else { continue };
        let spots: Vec<usize> = session
            .selections
            .iter()
            .enumerate()
            .filter(|(_, s)| s.group == *g && !s.excluded && s.inclusion.is_none())
            .map(|(i, _)| i)
            .collect();
        if spots.len() < 2 {
            continue;
        }
        let own: Vec<Vec<Option<f64>>> = spots.iter().map(|i| sensitivities(session, red, *i, material)).collect();
        let n_ch = session.inputs.channels.len();
        let mid = |i: usize| 0.5 * (session.selections[i].start + session.selections[i].end);
        let reference_without = |k: usize| -> Vec<Option<f64>> {
            let mut near: Vec<usize> = (0..spots.len()).filter(|j| *j != k).collect();
            near.sort_by(|a, b| (mid(spots[*a]) - mid(spots[k])).abs().total_cmp(&(mid(spots[*b]) - mid(spots[k])).abs()));
            near.truncate(3);
            (0..n_ch)
                .map(|c| {
                    let v: Vec<f64> = near.iter().filter_map(|j| own[*j][c]).collect();
                    (!v.is_empty()).then(|| stats::median(&v))
                })
                .collect()
        };
        let mut rows: Vec<(SpotCheck, Vec<Option<f64>>, usize, f64)> = Vec::new();
        for (k, index) in spots.iter().enumerate() {
            let reference = reference_without(k);
            let (pattern, level, n) = distance(&own[k], &reference);
            if n < MIN_CHANNELS {
                continue;
            }
            let s = &session.selections[*index];
            let check = SpotCheck {
                id: s.id,
                label: s.label.clone(),
                group: *g,
                off: pattern.exp() - 1.0,
                level: level.exp(),
                typical: f64::NAN,
                n_channels: n,
                unlike: false,
                looks_like: None,
            };
            rows.push((check, reference, *index, score(pattern, level)));
        }
        if rows.is_empty() {
            continue;
        }
        let typical = stats::median(&rows.iter().map(|r| r.0.off).collect::<Vec<_>>());
        for (row, reference, index, own_score) in rows.iter_mut() {
            row.typical = typical;
            let level_far = row.level > MAX_LEVEL || row.level < 1.0 / MAX_LEVEL;
            row.unlike = level_far || (row.off > 0.25 && row.off > 3.0 * typical.max(0.02));
            if !row.unlike {
                continue;
            }
            let mut best: Option<(u64, f64, f64)> = None;
            for h in groups.iter().filter(|h| *h != g) {
                let Some(other) = session.rm_of(*h) else { continue };
                if other.name == material.name {
                    continue;
                }
                let (pattern, level, n) = distance(&sensitivities(session, red, *index, other), reference);
                if n < MIN_CHANNELS || !pattern.is_finite() {
                    continue;
                }
                let sc = score(pattern, level);
                if best.is_none_or(|b| sc < b.2) && pattern.exp() - 1.0 < 0.25 && level.abs() < MAX_LEVEL.ln() {
                    best = Some((*h, pattern.exp() - 1.0, sc));
                }
            }
            row.looks_like = best.filter(|b| b.2 < 0.5 * *own_score).map(|b| (b.0, b.1));
        }
        out.extend(rows.into_iter().map(|r| r.0));
    }
    out
}

/// Flags the reference spots that don't look like their group.
pub fn flag_spots(session: &Session, red: &mut Reduction) {
    let checks = spot_checks(session, red);
    for c in checks.iter().filter(|c| c.unlike) {
        let Some(r) = red.selections.iter_mut().find(|r| r.id == c.id) else { continue };
        let like = c.looks_like.and_then(|(h, _)| session.group(h)).map_or(String::new(), |g| format!("; looks like {}", g.name));
        let group = session.group(c.group).map_or("", |g| g.name.as_str());
        let how = if c.off > 0.25 { format!("element pattern off by {:.0} %", 100.0 * c.off) } else { if c.level >= 1.0 { format!("{:.1} times the counts per µg/g", c.level) } else { format!("1/{:.1} of the counts per µg/g", 1.0 / c.level) } };
        r.flags.push(format!("Unlike the other {group} spots ({how}){like}"));
    }
}
