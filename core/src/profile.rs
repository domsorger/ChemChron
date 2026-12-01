// SPDX-License-Identifier: GPL-3.0-or-later
//! Profiles: analyses along a line across a grain (e.g. a zoned garnet),
//! recognised by labels "<name> Line <n>", with their distance along the line.
//!
//! EPMA points with stage coordinates (Stage_X, Stage_Y in mm) are projected
//! on the line from the first to the last point; points without coordinates
//! are placed by their number and a step. Laser spots of a profile (rows
//! without EPMA analysis, same name) have their own step and offset, since
//! laser and EPMA lines rarely have the same points.

use crate::row::*;

/// "grt1 Line 012" gives ("grt1", 12). Also "Line_012", "line-12".
pub fn parse_line_label(label: &str) -> Option<(String, u32)> {
    let l = label.trim();
    let low = l.to_lowercase();
    let at = low.rfind("line")?;
    let number: String = l[at + 4..].trim_start_matches([' ', '_', '-', '.']).to_string();
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let name = l[..at].trim_end_matches([' ', '_', '-', '.']).to_string();
    if name.is_empty() {
        return None;
    }
    Some((name, number.parse().ok()?))
}

/// The profiles of a set of rows with their number of points, in label order.
pub fn profile_names(rows: &[Row]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for r in rows {
        if let Some((name, _)) = parse_line_label(&text(r, "Label")) {
            match out.iter_mut().find(|x| x.0 == name) {
                Some(x) => x.1 += 1,
                None => out.push((name, 1)),
            }
        }
    }
    out.retain(|x| x.1 >= 2);
    out
}

/// How distances are made.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileOptions {
    /// Step (µm) between EPMA points without stage coordinates.
    pub step_um: f64,
    /// Step and start (µm) of the laser spots of the profile.
    pub laser_step_um: f64,
    pub laser_offset_um: f64,
    /// Count the distance from the other end.
    pub reverse: bool,
    /// Zero in the middle of the line (core), instead of at its start (rim).
    pub centre_zero: bool,
}

impl Default for ProfileOptions {
    fn default() -> Self {
        ProfileOptions { step_um: 10.0, laser_step_um: 10.0, laser_offset_um: 0.0, reverse: false, centre_zero: false }
    }
}

/// One point of a profile.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfilePoint {
    /// Index of the row.
    pub row: usize,
    /// Point number from the label.
    pub number: u32,
    pub distance_um: f64,
    /// A laser spot without EPMA analysis.
    pub laser_only: bool,
}

/// The points of a profile, ordered by distance; with whether the EPMA
/// distances came from stage coordinates.
pub fn profile_points(rows: &[Row], name: &str, o: &ProfileOptions) -> (Vec<ProfilePoint>, bool) {
    let mut epma: Vec<(usize, u32)> = Vec::new();
    let mut laser: Vec<(usize, u32)> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        if let Some((n, k)) = parse_line_label(&text(r, "Label")) {
            if n == name {
                if truthy(r, "No_EPMA") {
                    laser.push((i, k));
                } else {
                    epma.push((i, k));
                }
            }
        }
    }
    epma.sort_by_key(|x| x.1);
    laser.sort_by_key(|x| x.1);
    let xy = |i: usize| -> Option<(f64, f64)> { Some((num(&rows[i], "Stage_X")?, num(&rows[i], "Stage_Y")?)) };
    let with_xy = epma.len() >= 2 && epma.iter().all(|(i, _)| xy(*i).is_some());
    let mut pts: Vec<ProfilePoint> = Vec::new();
    if with_xy {
        // projection on the line from the first to the last point (mm to µm)
        let a = xy(epma[0].0).unwrap_or_default();
        let b = xy(epma[epma.len() - 1].0).unwrap_or_default();
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        for (i, k) in &epma {
            let p = xy(*i).unwrap_or_default();
            let d = if len > 0.0 { ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len } else { 0.0 };
            pts.push(ProfilePoint { row: *i, number: *k, distance_um: d * 1000.0, laser_only: false });
        }
    } else {
        let first = epma.first().map_or(1, |x| x.1);
        for (i, k) in &epma {
            pts.push(ProfilePoint { row: *i, number: *k, distance_um: (*k as f64 - first as f64) * o.step_um, laser_only: false });
        }
    }
    let first = laser.first().map_or(1, |x| x.1);
    for (i, k) in &laser {
        pts.push(ProfilePoint { row: *i, number: *k, distance_um: o.laser_offset_um + (*k as f64 - first as f64) * o.laser_step_um, laser_only: true });
    }
    // direction and zero
    let lo = pts.iter().map(|p| p.distance_um).fold(f64::INFINITY, f64::min);
    let hi = pts.iter().map(|p| p.distance_um).fold(f64::NEG_INFINITY, f64::max);
    if lo.is_finite() {
        for p in pts.iter_mut() {
            if o.reverse {
                p.distance_um = hi - p.distance_um + lo;
            }
            if o.centre_zero {
                p.distance_um -= 0.5 * (lo + hi);
            } else {
                p.distance_um -= lo;
            }
        }
    }
    pts.sort_by(|a, b| a.distance_um.total_cmp(&b.distance_um));
    (pts, with_xy)
}

/// A profile put together by hand: analyses (by Row_ID) in order, each with a
/// typed distance or none (then from the stage positions, else its place × step).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ManualProfile {
    pub name: String,
    pub points: Vec<ManualPoint>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ManualPoint {
    pub row_id: String,
    /// Distance typed by hand (µm).
    pub distance_um: Option<f64>,
}

/// The points of a hand-made profile: typed distances as they are; the others
/// projected on the line from the first to the last point with stage positions
/// (when at least two have them), else their place in the list × the step.
/// Direction and zero as for label profiles. Rows that are gone are skipped.
pub fn manual_profile_points(rows: &[Row], p: &ManualProfile, o: &ProfileOptions) -> (Vec<ProfilePoint>, bool) {
    let found: Vec<(usize, usize, Option<f64>)> = p
        .points
        .iter()
        .enumerate()
        .filter_map(|(k, m)| rows.iter().position(|r| text(r, "Row_ID") == m.row_id).map(|i| (k, i, m.distance_um)))
        .collect();
    let xy = |i: usize| -> Option<(f64, f64)> { Some((num(&rows[i], "Stage_X")?, num(&rows[i], "Stage_Y")?)) };
    let with_xy: Vec<(usize, (f64, f64))> = found.iter().filter_map(|(_, i, _)| xy(*i).map(|p| (*i, p))).collect();
    let line = if with_xy.len() >= 2 { Some((with_xy[0].1, with_xy[with_xy.len() - 1].1)) } else { None };
    let mut pts: Vec<ProfilePoint> = found
        .iter()
        .map(|(k, i, typed)| {
            let d = match (typed, line, xy(*i)) {
                (Some(d), _, _) => *d,
                (None, Some((a, b)), Some(p)) => {
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let len = (dx * dx + dy * dy).sqrt();
                    if len > 0.0 { ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len * 1000.0 } else { 0.0 }
                }
                _ => *k as f64 * o.step_um,
            };
            ProfilePoint { row: *i, number: *k as u32 + 1, distance_um: d, laser_only: truthy(&rows[*i], "No_EPMA") }
        })
        .collect();
    let lo = pts.iter().map(|p| p.distance_um).fold(f64::INFINITY, f64::min);
    let hi = pts.iter().map(|p| p.distance_um).fold(f64::NEG_INFINITY, f64::max);
    if lo.is_finite() {
        for p in pts.iter_mut() {
            if o.reverse {
                p.distance_um = hi - p.distance_um + lo;
            }
            p.distance_um -= if o.centre_zero { 0.5 * (lo + hi) } else { lo };
        }
    }
    pts.sort_by(|a, b| a.distance_um.total_cmp(&b.distance_um));
    (pts, line.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(label: &str, xy: Option<(f64, f64)>, laser: bool) -> Row {
        let mut r = Row::new();
        set(&mut r, "Label", jstr(label));
        if let Some((x, y)) = xy {
            set(&mut r, "Stage_X", jnum(x));
            set(&mut r, "Stage_Y", jnum(y));
        }
        if laser {
            set(&mut r, "No_EPMA", serde_json::Value::Bool(true));
        }
        r
    }

    #[test]
    fn a_hand_made_profile_takes_typed_distances_and_positions() {
        let mut rows: Vec<Row> = (0..4).map(|k| row(&format!("spot {k}"), Some((0.0, 0.03 * k as f64)), false)).collect();
        for (k, r) in rows.iter_mut().enumerate() {
            set(r, "Row_ID", jstr(format!("r{k}")));
        }
        let mut plain = row("laser 7", None, true);
        set(&mut plain, "Row_ID", jstr("r9"));
        rows.push(plain);
        let p = ManualProfile {
            name: "mine".into(),
            points: vec![
                ManualPoint { row_id: "r0".into(), distance_um: None },
                ManualPoint { row_id: "r2".into(), distance_um: None },
                ManualPoint { row_id: "r3".into(), distance_um: Some(100.0) },
                ManualPoint { row_id: "r9".into(), distance_um: Some(45.0) },
                ManualPoint { row_id: "gone".into(), distance_um: None },
            ],
        };
        let (pts, with_xy) = manual_profile_points(&rows, &p, &ProfileOptions::default());
        assert!(with_xy);
        let d: Vec<(usize, f64)> = pts.iter().map(|x| (x.row, (x.distance_um * 100.0).round() / 100.0)).collect();
        assert_eq!(d, vec![(0, 0.0), (4, 45.0), (2, 60.0), (3, 100.0)]);
        assert!(pts.iter().find(|x| x.row == 4).unwrap().laser_only);
    }

    #[test]
    fn labels_give_name_and_number() {
        assert_eq!(parse_line_label("demo_grt1 Line 012"), Some(("demo_grt1".into(), 12)));
        assert_eq!(parse_line_label("grt_2_Line_3"), Some(("grt_2".into(), 3)));
        assert_eq!(parse_line_label("Sample A_1"), None);
        assert_eq!(parse_line_label("Line 4"), None);
    }

    #[test]
    fn distances_from_stage_coordinates_and_steps() {
        // a diagonal line, 30 µm per point, one point a little off the line
        let mut rows: Vec<Row> = (0..5)
            .map(|k| row(&format!("g1 Line {:03}", k + 1), Some((1.0 + 0.0212132 * k as f64, 2.0 + 0.0212132 * k as f64)), false))
            .collect();
        rows.push(row("g1 Line 006", None, true)); // a laser spot of the same profile
        rows.push(row("other Line 001", Some((0.0, 0.0)), false));
        assert_eq!(profile_names(&rows), vec![("g1".to_string(), 6)]);
        let o = ProfileOptions { laser_step_um: 40.0, laser_offset_um: 15.0, ..Default::default() };
        let (pts, with_xy) = profile_points(&rows, "g1", &o);
        assert!(with_xy);
        let epma: Vec<f64> = pts.iter().filter(|p| !p.laser_only).map(|p| p.distance_um).collect();
        for (k, d) in epma.iter().enumerate() {
            assert!((d - 30.0 * k as f64).abs() < 0.01, "{d}");
        }
        assert!((pts.iter().find(|p| p.laser_only).unwrap().distance_um - 15.0).abs() < 1e-9);
        // reversed and zero in the middle (core)
        let (rev, _) = profile_points(&rows, "g1", &ProfileOptions { reverse: true, centre_zero: true, ..o.clone() });
        let first = rev.iter().find(|p| p.number == 1 && !p.laser_only).unwrap().distance_um;
        assert!((first - 60.0).abs() < 0.01, "point 1 at the far end, zero in the middle: {first}");
        // without coordinates: number × step
        let plain: Vec<Row> = (0..3).map(|k| row(&format!("p Line {}", k + 2), None, false)).collect();
        let (pts, with_xy) = profile_points(&plain, "p", &ProfileOptions { step_um: 5.0, ..Default::default() });
        assert!(!with_xy);
        assert_eq!(pts.iter().map(|p| p.distance_um).collect::<Vec<_>>(), vec![0.0, 5.0, 10.0]);
    }
}
