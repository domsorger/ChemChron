// SPDX-License-Identifier: GPL-3.0-or-later
//! Exports for publication: per-selection results with full metadata, Excel,
//! IsoplotR-ready input, and every sweep of a selection for hand checks.

use crate::drs::qa::QaStatus;
use crate::drs::upb::{sweeps_for, RatioKind};
use crate::drs::Reduction;
use crate::model::*;
use std::fmt::Write as _;
use std::path::Path;

/// A value for a table: numbers stay numbers in Excel.
#[derive(Clone, Debug)]
pub enum Cell {
    Text(String),
    Num(f64),
    Empty,
}

impl Cell {
    fn csv(&self) -> String {
        match self {
            Cell::Text(s) => {
                if s.contains([',', '"', '\n']) {
                    format!("\"{}\"", s.replace('"', "\"\""))
                } else {
                    s.clone()
                }
            }
            Cell::Num(v) => format_number(*v),
            Cell::Empty => String::new(),
        }
    }
}

fn format_number(v: f64) -> String {
    if !v.is_finite() {
        return String::new();
    }
    if v == 0.0 {
        return "0".to_string();
    }
    format!("{:.6e}", v)
        .parse::<f64>()
        .map_or_else(|_| v.to_string(), |rounded| rounded.to_string())
}

fn num(v: f64) -> Cell {
    if v.is_finite() {
        Cell::Num(v)
    } else {
        Cell::Empty
    }
}

pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

/// Which columns the results hold.
pub fn results_table(session: &Session, red: &Reduction) -> Table {
    results_table_where(session, red, &|_| true)
}

/// The results of the analyses that `keep` lets through.
fn results_table_where(session: &Session, red: &Reduction, keep: &dyn Fn(&Selection) -> bool) -> Table {
    let mut headers: Vec<String> = [
        "Selection", "Group", "Type", "Reference material", "Source", "Left out", "Start (s)", "End (s)",
        "Laser on (s)", "Beam start (s)", "X (um)", "Y (um)", "Spot (um)", "Sweeps", "Flags",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let has_upb = red.upb.is_some();
    if has_upb {
        for key in ["206Pb/238U", "207Pb/235U", "207Pb/206Pb", "208Pb/232Th"] {
            for suffix in ["", " Int2SE", " Prop2s", " RMInc2s", " n", " outliers"] {
                headers.push(format!("{key}{suffix}"));
            }
        }
        headers.extend(
            [
                "238U/206Pb", "238U/206Pb Prop2s", "rho 206Pb/238U v 207Pb/235U",
                "rho 207Pb/206Pb v 238U/206Pb",
                "Age 206Pb/238U (Ma)", "Int2SE", "Prop2s", "RMInc2s",
                "Age 207Pb/235U (Ma)", "Int2SE", "Prop2s", "RMInc2s",
                "Age 207Pb/206Pb (Ma)", "Int2SE", "Prop2s", "RMInc2s",
                "Age 208Pb/232Th (Ma)", "Int2SE", "Prop2s", "RMInc2s",
                "Discordance (%)", "Th/U (count rates)", "f206 from 204Pb (%)",
                "Common-Pb method", "f206 corrected (%)", "206Pb/238U corr", "2s",
                "207Pb/235U corr", "2s", "208Pb/232Th corr", "2s",
                "Age 206/238 corr (Ma)", "2s", "Age 207/235 corr (Ma)", "2s", "Age 208/232 corr (Ma)", "2s",
                "Age 206/238 230Th corr (Ma)", "2s",
            ]
            .iter()
            .map(|s| s.to_string()),
        );
    }
    let te_channels: Vec<usize> = red
        .te
        .as_ref()
        .map_or_else(Vec::new, |t| {
            t.calibrations
                .iter()
                .enumerate()
                .filter(|(_, c)| c.is_some())
                .map(|(i, _)| i)
                .collect()
        });
    for &c in &te_channels {
        let name = &session.inputs.channels[c].name;
        for suffix in ["µg/g", "Int2SE", "Int2SE %", "Prop2s", "Prop2s %", "RMInc2s", "RMInc2s %", "LOD", "n", "outliers"] {
            headers.push(format!("{name} {suffix}"));
        }
    }
    let mut rows = Vec::new();
    for (s, r) in session.selections.iter().zip(&red.selections) {
        let Some(group) = session.group_of(s) else { continue };
        if group.kind == GroupKind::Baseline || !keep(s) {
            continue;
        }
        let mut row = vec![
            Cell::Text(s.label.clone()),
            Cell::Text(group.name.clone()),
            Cell::Text(match group.kind {
                GroupKind::ReferenceMaterial => "Reference material",
                GroupKind::Sample => "Sample",
                GroupKind::Baseline => "Baseline",
            }
            .to_string()),
            Cell::Text(group.rm.clone().unwrap_or_default()),
            Cell::Text(format!("{:?}", s.source)),
            Cell::Text(if s.excluded { "yes" } else { "" }.to_string()),
            num(s.start),
            num(s.end),
            s.laser_on.map_or(Cell::Empty, num),
            r.upb.as_ref().map_or(Cell::Empty, |u| num(u.beam_start)),
            s.x.map_or(Cell::Empty, num),
            s.y.map_or(Cell::Empty, num),
            s.spot_size.map_or(Cell::Empty, num),
            Cell::Num(r.range.len() as f64),
            Cell::Text(r.flags.join("; ")),
        ];
        if has_upb {
            match &r.upb {
                Some(u) => {
                    for ratio in [Some(&u.r68), Some(&u.r75), Some(&u.r76), u.r82.as_ref()] {
                        match ratio {
                            Some(v) => row.extend([
                                num(v.mean), num(v.int2se), num(v.prop2s), num(v.rminc2s),
                                Cell::Num(v.n as f64), Cell::Num(v.n_outliers as f64),
                            ]),
                            None => row.extend(std::iter::repeat_n(Cell::Empty, 6)),
                        }
                    }
                    row.extend([num(u.r38), num(u.r38_prop2s), num(u.rho_68_75), num(u.rho_76_38)]);
                    for a in [Some(u.a68), Some(u.a75), Some(u.a76), u.a82] {
                        match a {
                            Some(a) => row.extend([num(a.age), num(a.int2s), num(a.prop2s), num(a.rminc2s)]),
                            None => row.extend(std::iter::repeat_n(Cell::Empty, 4)),
                        }
                    }
                    row.extend([num(u.discordance_pct), num(u.th_u), num(u.f206_pct_204)]);
                    match &u.common {
                        Some(c) => row.extend([
                            Cell::Text(c.method.to_string()),
                            num(c.f206_pct), num(c.r68), num(c.r68_2s), num(c.r75), num(c.r75_2s),
                            num(c.r82), num(c.r82_2s), num(c.age68), num(c.age68_2s),
                            num(c.age75), num(c.age75_2s), num(c.age82), num(c.age82_2s),
                        ]),
                        None => row.extend(std::iter::repeat_n(Cell::Empty, 14)),
                    }
                    match u.a68_th230 {
                        Some(a) => row.extend([num(a.age), num(a.prop2s)]),
                        None => row.extend([Cell::Empty, Cell::Empty]),
                    }
                }
                None => row.extend(std::iter::repeat_n(Cell::Empty, 24 + 4 + 16 + 3 + 14 + 2)),
            }
        }
        let lod_method = session.settings.te.lod;
        for &c in &te_channels {
            match r.te.get(c).and_then(|v| v.as_ref()) {
                Some(v) if v.below_lod => row.extend([
                    Cell::Text("b.d.l.".to_string()),
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Empty,
                    num(v.lod(lod_method)),
                    Cell::Num(v.n as f64),
                    Cell::Num(v.n_outliers as f64),
                ]),
                Some(v) => {
                    // the same uncertainty in % of the content
                    let rel = |u: f64| if v.ppm.is_finite() && v.ppm != 0.0 { num(100.0 * u / v.ppm.abs()) } else { Cell::Empty };
                    row.extend([
                        num(v.ppm), num(v.int2se), rel(v.int2se), num(v.prop2s), rel(v.prop2s), num(v.rminc2s), rel(v.rminc2s),
                        num(v.lod(lod_method)), Cell::Num(v.n as f64), Cell::Num(v.n_outliers as f64),
                    ]);
                }
                None => row.extend(std::iter::repeat_n(Cell::Empty, 10)),
            }
        }
        rows.push(row);
    }
    Table { headers, rows }
}

/// Host-subtracted contents of every inclusion analysis: one row per
/// inclusion, per element content, 2s (analytical), 2s with the calibration
/// scatter, detection limit and the host's share of the signal. Values below
/// the detection limit are given as "b.d.l.".
pub fn inclusion_table(session: &Session, red: &Reduction) -> Option<Table> {
    let rows_in: Vec<(&Selection, &crate::drs::SelResult)> = session.selections.iter().zip(&red.selections).filter(|(s, _)| s.inclusion.is_some()).collect();
    if rows_in.is_empty() {
        return None;
    }
    // channels in session order that any inclusion has
    let mut channels: Vec<usize> = Vec::new();
    for (_, r) in &rows_in {
        if let Some(Ok(res)) = &r.inclusion {
            for v in &res.values {
                if !channels.contains(&v.channel) {
                    channels.push(v.channel);
                }
            }
        }
    }
    channels.sort_unstable();
    let mut headers: Vec<String> = [
        "Inclusion", "Group", "Kind", "Host mineral", "Host spot", "Assemblage", "Method", "Host reference",
        "Internal standard / scale", "Host standard", "Mass fraction x", "Host amount R", "Status",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for &c in &channels {
        let name = &session.inputs.channels[c].name;
        for suffix in ["µg/g", "2s", "2s with excess", "LOD", "host share"] {
            headers.push(format!("{name} {suffix}"));
        }
    }
    let mut rows = Vec::new();
    for (s, r) in rows_in {
        let Some(setup) = &s.inclusion else { continue };
        let host_label = setup.host_selection.and_then(|id| session.selections.iter().find(|x| x.id == id)).map(|x| x.label.clone()).unwrap_or_default();
        let reference = match &setup.host_amount {
            HostAmountSetup::Reference(c) => format!("{} ({} µg/g in the inclusion)", c.channel, c.ppm),
            HostAmountSetup::KnownX { x, sd } => format!("known x = {x} ± {sd}"),
        };
        let scale = match &setup.scale {
            InclusionScale::InternalStandard(c) => format!("{} = {} ± {} µg/g", c.channel, c.ppm, c.sd),
            InclusionScale::OxideSum { total_wt, sd_wt, left_out } => format!("sum of oxides {total_wt} ± {sd_wt} wt% (without {})", left_out.join(", ")),
        };
        let host_std = setup.host_standard.as_ref().map(|c| format!("{} = {} µg/g", c.channel, c.ppm)).unwrap_or_default();
        let mut row = vec![
            Cell::Text(s.label.clone()),
            Cell::Text(session.group_of(s).map(|g| g.name.clone()).unwrap_or_default()),
            Cell::Text(setup.kind.label().to_string()),
            Cell::Text(setup.host_mineral.clone()),
            Cell::Text(host_label),
            Cell::Text(setup.assemblage.clone()),
            Cell::Text(match setup.method {
                InclusionMethod::HostInterval => "host interval",
                InclusionMethod::SweepFit => "sweep fit",
            }
            .to_string()),
            Cell::Text(reference),
            Cell::Text(scale),
            Cell::Text(host_std),
        ];
        match &r.inclusion {
            Some(Ok(res)) => {
                row.push(res.x.map_or(Cell::Empty, num));
                row.push(num(res.r_host));
                row.push(Cell::Text(if res.warnings.is_empty() { "ok".to_string() } else { res.warnings.join(" ") }));
                for &c in &channels {
                    match res.values.iter().find(|v| v.channel == c) {
                        Some(v) if v.below_lod => row.extend([Cell::Text("b.d.l.".into()), Cell::Empty, Cell::Empty, num(v.lod), num(v.host_share)]),
                        Some(v) => row.extend([num(v.ppm), num(v.unc2s), num(v.unc2s_excess), num(v.lod), num(v.host_share)]),
                        None => row.extend(std::iter::repeat_n(Cell::Empty, 5)),
                    }
                }
            }
            Some(Err(e)) => {
                row.extend([Cell::Empty, Cell::Empty, Cell::Text(format!("not calculated: {e}"))]);
                row.extend(std::iter::repeat_n(Cell::Empty, 5 * channels.len()));
            }
            None => {
                row.extend([Cell::Empty, Cell::Empty, Cell::Text("not calculated (trace elements off, or left out)".into())]);
                row.extend(std::iter::repeat_n(Cell::Empty, 5 * channels.len()));
            }
        }
        rows.push(row);
    }
    // assemblage means: mean, SD between inclusions and number, per element
    let mut names: Vec<String> = session.selections.iter().filter_map(|s| s.inclusion.as_ref()).map(|i| i.assemblage.clone()).filter(|a| !a.is_empty()).collect();
    names.sort();
    names.dedup();
    for name in names {
        let res: Vec<&crate::drs::inclusion::InclusionResult> = session
            .selections
            .iter()
            .zip(&red.selections)
            .filter(|(s, _)| s.inclusion.as_ref().is_some_and(|i| i.assemblage == name))
            .filter_map(|(_, r)| r.inclusion.as_ref().and_then(|x| x.as_ref().ok()))
            .collect();
        if res.is_empty() {
            continue;
        }
        let mut row = vec![Cell::Text(format!("Mean of assemblage {name}")), Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty, Cell::Text(name.clone())];
        row.extend(std::iter::repeat_n(Cell::Empty, 6));
        row.push(Cell::Text(format!("{} inclusions; 2s column: SD between inclusions; LOD column: number used", res.len())));
        for &c in &channels {
            match crate::drs::inclusion::assemblage_mean(&res, c) {
                Some((m, sd, n)) => row.extend([num(m), num(sd), Cell::Empty, Cell::Num(n as f64), Cell::Empty]),
                None => row.extend([Cell::Text("b.d.l.".into()), Cell::Empty, Cell::Empty, Cell::Num(0.0), Cell::Empty]),
            }
        }
        rows.push(row);
        // the mixing line across the assemblage, read at x = 1
        let lines: Vec<Option<crate::drs::inclusion::AssemblageLine>> = channels.iter().map(|&c| crate::drs::inclusion::assemblage_line(&res, c)).collect();
        if lines.iter().any(|l| l.is_some()) {
            let mut row = vec![Cell::Text(format!("Mixing line of assemblage {name}")), Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty, Cell::Text(name.clone())];
            row.extend(std::iter::repeat_n(Cell::Empty, 6));
            row.push(Cell::Text(
                "mixed intervals (host + inclusion) against x, straight line read at x = 1; 2s column: 2 SE of the line; LOD column: number of inclusions; host share column: the line at x = 0 (host)".into(),
            ));
            for l in &lines {
                match l {
                    Some(l) => row.extend([num(l.inclusion), num(l.inclusion_2se), Cell::Empty, Cell::Num(l.points.len() as f64), num(l.host_at_zero)]),
                    None => row.extend(std::iter::repeat_n(Cell::Empty, 5)),
                }
            }
            rows.push(row);
        }
    }
    Some(Table { headers, rows })
}

/// The inclusion table as CSV text.
pub fn inclusion_csv(session: &Session, red: &Reduction) -> Option<String> {
    let t = inclusion_table(session, red)?;
    let mut out = String::new();
    let _ = writeln!(out, "{}", t.headers.iter().map(|h| Cell::Text(h.clone()).csv()).collect::<Vec<_>>().join(","));
    for row in &t.rows {
        let _ = writeln!(out, "{}", row.iter().map(Cell::csv).collect::<Vec<_>>().join(","));
    }
    Some(out)
}

fn median_of<'a>(values: impl Iterator<Item = &'a f64>) -> f64 {
    let v: Vec<f64> = values.copied().collect();
    crate::stats::median(&v)
}

/// Facts about the session, the method and every setting: enough to repeat
/// the reduction and to fill a publication metadata table.
pub fn metadata_rows(session: &Session, red: &Reduction) -> Vec<(String, String)> {
    let mut m: Vec<(String, String)> = Vec::new();
    let mut push = |k: &str, v: String| m.push((k.to_string(), v));
    let s = &session.settings;
    push("Software", format!("ChemChron {}", crate::VERSION));
    push("Session", session.name.clone());
    if matches!(session.source, SessionSource::Synthetic { .. }) {
        push("Data", "SIMULATED DEMO DATA, not measurements".to_string());
    }
    push("Laboratory", session.metadata.laboratory.clone());
    push("Operator", session.metadata.operator.clone());
    push("Mass spectrometer", session.metadata.instrument.clone());
    push("Laser system", session.metadata.laser.clone());
    push("Carrier gas", session.metadata.carrier_gas.clone());
    push("Notes", session.metadata.notes.clone());
    let inputs = &session.inputs;
    let spots = &inputs.laser;
    if !spots.is_empty() {
        let rep = median_of(spots.iter().map(|s| &s.rep_rate));
        let size = median_of(spots.iter().map(|s| &s.spot_size));
        let flu: Vec<f64> = spots.iter().map(|s| s.fluence).filter(|f| *f > 0.0).collect();
        push("Repetition rate (Hz)", format!("{rep}"));
        push("Spot size (um)", format!("{size}"));
        if !flu.is_empty() {
            push("Fluence (J/cm2)", format!("{:.2}", crate::stats::median(&flu)));
        }
    }
    push("Sweep time (s)", format!("{:.4}", inputs.sweep_seconds()));
    push("Sweeps in session", inputs.time.len().to_string());
    push(
        "Channels",
        inputs.channels.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "),
    );
    push("Raw data files", session.files.len().to_string());
    if let Some(l) = &session.laser_log_file {
        push("Laser log", format!("{} (sha256 {})", l.path, l.sha256));
        push("Clock offset (s), laser log to mass spectrometer", format!("{:.2}", session.clock_offset_s));
        push("Clock offset method", session.clock_note.clone());
    }
    push(
        "Outlier rule",
        if s.outlier_k > 0.0 {
            format!(
                "Sweeps beyond {} robust standard deviations (1.4826 x median absolute deviation) from the median are rejected, up to 3 passes. They are counted in the outlier columns.",
                s.outlier_k
            )
        } else {
            "No outlier rejection".to_string()
        },
    );
    if let Some(g) = session.groups.iter().find(|g| g.kind == GroupKind::Baseline) {
        push("Baseline interpolation", g.interp.label());
    }
    push(
        "Uncertainty types",
        "Int2SE (analytical): 2 standard errors over the sweeps of the selection. Prop2s (analytical + excess): Int2SE plus the session's excess uncertainty in quadrature (from the primary and the secondary reference materials together, MSWD 1). RMInc2s: Prop2s plus the accepted-value uncertainty of the primary in quadrature. Long-term and decay-constant terms are added in ChemChron's Combined results and weighted means. Trace elements: the columns ending in % give the same uncertainty relative to the content (100 x 2s / content).".to_string(),
    );
    if let Some(te) = &red.te {
        let name = te.is_channel.map_or_else(
            || "None (semi-quantitative)".to_string(),
            |i| inputs.channels[i].name.clone(),
        );
        push("Trace elements: internal standard", name);
        for g in &session.groups {
            if let Some(total) = g.oxide_total {
                let n = session.selections.iter().filter(|x| x.group == g.id && te.derived_is.contains_key(&x.id)).count();
                push(
                    &format!("Trace elements: {} internal-standard content", g.name),
                    format!("from the sum of oxides = {total} wt% (all measured elements as oxides, iron as FeO; {n} spots)"),
                );
            }
            if let Some(u) = g.is_unc_pct {
                push(
                    &format!("Trace elements: {} internal-standard uncertainty", g.name),
                    format!("± {u} % (2s, relative), included in Prop2s and RMInc2s of every content"),
                );
            }
        }
        if session.selections.iter().any(|x| x.is_ppm.is_some() && x.is_unc_pct.is_some()) {
            push("Trace elements: internal-standard uncertainty per spot", "typed for some spots, included in Prop2s and RMInc2s".to_string());
        }
        if !s.te.channel_group.is_empty() {
            push(
                "Trace elements: calibration per element",
                s.te.channel_group.iter().map(|(c, g)| format!("{c}: {}", session.group(*g).map_or("?", |g| g.name.as_str()))).collect::<Vec<_>>().join(", "),
            );
        }
        if let Some(g) = s.te.primary_group.and_then(|g| session.group(g)) {
            push("Trace elements: calibration reference", g.name.clone());
        }
        push("Trace elements: limit of detection", s.te.lod.label().to_string());
        push(
            "Trace elements: dwell per channel (s)",
            if te.dwells.iter().any(|d| (*d - te.dwell_s).abs() > 1e-12) {
                session.inputs.channels.iter().zip(&te.dwells).map(|(c, d)| format!("{} {:.5}", c.name, d)).collect::<Vec<_>>().join(", ")
            } else {
                format!("{:.5}{}", te.dwell_s, if te.dwell_estimated { " (estimated as sweep time / channels)" } else { "" })
            },
        );
    }
    if let Some(u) = &red.upb {
        if let Some(g) = session.group(u.primary_group) {
            push("U-Th-Pb: primary reference", format!("{} ({} analyses)", g.name, u.primary_n));
        }
        push(
            "U-Th-Pb: beam seconds from",
            match s.upb.beam {
                BeamMethod::LaserLog => "Laser log".to_string(),
                BeamMethod::SignalJump => "Jump in the smoothed index channel".to_string(),
            },
        );
        if let Some(i) = s.upb.index_channel.as_ref() {
            push("U-Th-Pb: index channel", i.clone());
        }
        let d = s.upb.decay;
        push(
            "Decay constants (1/yr)",
            format!("238U {:e}, 235U {:e}, 232Th {:e}, 230Th {:e}", d.l238, d.l235, d.l232, d.l230),
        );
        push("238U/235U", format!("{} (207Pb/235U is calculated from 207Pb/238U with this value)", d.u85));
        for kind in RatioKind::ALL {
            let Some(r) = u.ratio(kind) else { continue };
            if let Some(f) = &r.dhf {
                push(
                    &format!("{}: down-hole model", kind.key()),
                    format!("{} (a={:.5}, b={:.5}, c={:.5}, m={:.6}; first {} s of beam left out of the fit)", f.model.label(), f.a, f.b, f.c, f.m, s.upb.dhf_trim_s),
                );
            }
            push(&format!("{}: accepted value", kind.key()), format!("{:.6} (2s rel {:.3} %)", r.accepted, r.accepted_rel2s * 100.0));
            push(&format!("{}: excess uncertainty", kind.key()), format!("{:.3} % (1 sigma; primary alone {:.3} %, jack-knifed against {}; {} secondary analyses)", r.excess * 100.0, r.excess_primary * 100.0, r.curve.kind.label(), r.n_secondary));
        }
        push("Common-Pb correction", s.upb.common_method.label().to_string());
        if s.upb.common_method != CommonPbMethod::None {
            push(
                "Common-Pb composition",
                match s.upb.common_composition {
                    CommonPbComposition::StaceyKramers => "Stacey & Kramers (1975) at the 206Pb/238U age".to_string(),
                    CommonPbComposition::User(a, b, c) => format!("206/204 {a}, 207/204 {b}, 208/204 {c}"),
                },
            );
        }
        if s.upb.hg_correction {
            push("204Hg correction", format!("204Hg = {} x 202Hg", s.upb.hg_204_202));
        }
        push(
            "230Th correction",
            if s.upb.th230_enabled {
                "Schaerer (1984), with Th/U of the melt or fluid set per group and Th/U of the mineral from count rates".to_string()
            } else {
                "Off".to_string()
            },
        );
        push("Discordance", "Below 1000 Ma: 1 - (206/238 age) / (207/235 age). Above: 1 - (206/238 age) / (207/206 age).".to_string());
    }
    for rm in &session.rms {
        let used = session.groups.iter().any(|g| g.rm.as_deref() == Some(&rm.name));
        if used {
            let status = if rm.confirmed { "" } else { " [NOT CONFIRMED]" };
            push(&format!("Reference material {}", rm.name), format!("{}{status}", rm.source));
        }
    }
    for w in &red.warnings {
        push("Warning", w.clone());
    }
    m
}

pub fn write_results_csv(session: &Session, red: &Reduction, path: &Path) -> Result<(), String> {
    write_csv_with(session, red, &ExportChoice::default(), path).map(|_| ())
}

/// One Excel workbook: metadata, results, reference-material checks, group summaries.
pub fn write_xlsx(session: &Session, red: &Reduction, path: &Path) -> Result<(), String> {
    write_xlsx_with(session, red, &ExportChoice::default(), path)
}

/// What an export holds: its sheets, the column blocks of the results and which analyses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportChoice {
    pub metadata: bool,
    pub results: bool,
    pub inclusions: bool,
    pub qaqc: bool,
    pub group_ages: bool,
    /// Results: times, position, spot size, sweeps, flags (label and group always).
    pub spot_details: bool,
    pub upb_ratios: bool,
    pub upb_ages: bool,
    /// Common-Pb and 230Th corrected ratios and ages.
    pub corrected: bool,
    pub trace: bool,
    /// Analyses that are left out of the calculations.
    pub left_out: bool,
    /// Groups not exported (by id).
    pub skip_groups: std::collections::BTreeSet<u64>,
}

impl Default for ExportChoice {
    fn default() -> Self {
        ExportChoice {
            metadata: true,
            results: true,
            inclusions: true,
            qaqc: true,
            group_ages: true,
            spot_details: true,
            upb_ratios: true,
            upb_ages: true,
            corrected: true,
            trace: true,
            left_out: true,
            skip_groups: Default::default(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Always,
    Spot,
    Ratios,
    Ages,
    Corrected,
    Trace,
}

/// The block of every results column (see [`results_table`] for the order).
fn result_blocks(t: &Table, has_upb: bool) -> Vec<Block> {
    let mut b = vec![Block::Always; 2];
    b.extend(std::iter::repeat_n(Block::Spot, 13));
    if has_upb {
        b.extend(std::iter::repeat_n(Block::Ratios, 24 + 4));
        b.extend(std::iter::repeat_n(Block::Ages, 16 + 3));
        b.extend(std::iter::repeat_n(Block::Corrected, 14 + 2));
    }
    while b.len() < t.headers.len() {
        b.push(Block::Trace);
    }
    b
}

fn keep_columns(t: Table, keep: &[bool]) -> Table {
    let pick = |v: Vec<Cell>| v.into_iter().zip(keep).filter(|(_, k)| **k).map(|(c, _)| c).collect::<Vec<_>>();
    Table {
        headers: t.headers.into_iter().zip(keep).filter(|(_, k)| **k).map(|(h, _)| h).collect(),
        rows: t.rows.into_iter().map(pick).collect(),
    }
}

/// The sheets of an export, by name, as chosen.
pub fn export_sheets(session: &Session, red: &Reduction, choice: &ExportChoice) -> Vec<(String, Table)> {
    let skipped: std::collections::BTreeSet<String> = session.groups.iter().filter(|g| choice.skip_groups.contains(&g.id)).map(|g| g.name.clone()).collect();
    let mut out = Vec::new();
    if choice.metadata {
        let rows = metadata_rows(session, red).into_iter().map(|(k, v)| vec![Cell::Text(k), Cell::Text(v)]).collect();
        out.push(("Metadata".to_string(), Table { headers: vec!["Item".into(), "Value".into()], rows }));
    }
    if choice.results {
        let keep = |s: &Selection| !choice.skip_groups.contains(&s.group) && (choice.left_out || !s.excluded);
        let t = results_table_where(session, red, &keep);
        let blocks = result_blocks(&t, red.upb.is_some());
        let on: Vec<bool> = blocks
            .iter()
            .map(|b| match b {
                Block::Always => true,
                Block::Spot => choice.spot_details,
                Block::Ratios => choice.upb_ratios,
                Block::Ages => choice.upb_ages,
                Block::Corrected => choice.corrected,
                Block::Trace => choice.trace,
            })
            .collect();
        out.push(("Results".to_string(), keep_columns(t, &on)));
    }
    if choice.inclusions {
        if let Some(mut t) = inclusion_table(session, red) {
            t.rows.retain(|r| !matches!(r.get(1), Some(Cell::Text(g)) if skipped.contains(g)));
            out.push(("Inclusions".to_string(), t));
        }
    }
    if choice.qaqc && !red.qa.rows.is_empty() {
        let headers = ["Group", "Reference material", "Quantity", "Measured", "2s", "Accepted", "2s", "Difference (%)", "MSWD", "n", "Status"].iter().map(|s| s.to_string()).collect();
        let rows = red
            .qa
            .rows
            .iter()
            .filter(|r| !skipped.contains(&r.group))
            .map(|r| {
                let mut row = vec![Cell::Text(r.group.clone()), Cell::Text(r.material.clone()), Cell::Text(r.quantity.clone())];
                row.extend([r.measured, r.measured_2s, r.accepted, r.accepted_2s, r.diff_pct, r.mswd, r.n as f64].map(num));
                row.push(Cell::Text(qa_label(r.status).to_string()));
                row
            })
            .collect();
        out.push(("QA-QC".to_string(), Table { headers, rows }));
    }
    if choice.group_ages && red.upb.is_some() && !red.qa.groups.is_empty() {
        let headers = [
            "Group", "Analyses", "Concordia age (Ma)", "2s", "MSWD", "p",
            "Mean 206/238 age (Ma)", "2s", "MSWD", "Mean 207/206 age (Ma)", "2s", "MSWD", "Mean 208/232 age (Ma)", "2s", "MSWD",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let rows = red
            .qa
            .groups
            .iter()
            .filter(|g| !skipped.contains(&g.name))
            .map(|g| {
                let c = g.concordia.as_ref();
                let wm = |w: &Option<crate::stats::WeightedMean>| w.as_ref().map_or([f64::NAN; 3], |w| [w.mean, w.unc2s_mswd, w.mswd]);
                let (a, b, d) = (wm(&g.wm_a68), wm(&g.wm_a76), wm(&g.wm_a82));
                let mut row = vec![Cell::Text(g.name.clone()), Cell::Num(g.n as f64)];
                row.extend(
                    [
                        c.map_or(f64::NAN, |c| c.age), c.map_or(f64::NAN, |c| c.unc2s), c.map_or(f64::NAN, |c| c.mswd), c.map_or(f64::NAN, |c| c.p),
                        a[0], a[1], a[2], b[0], b[1], b[2], d[0], d[1], d[2],
                    ]
                    .map(num),
                );
                row
            })
            .collect();
        out.push(("Group ages".to_string(), Table { headers, rows }));
    }
    out
}

fn table_csv(t: &Table) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{}", t.headers.iter().map(|h| Cell::Text(h.clone()).csv()).collect::<Vec<_>>().join(","));
    for row in &t.rows {
        let _ = writeln!(out, "{}", row.iter().map(Cell::csv).collect::<Vec<_>>().join(","));
    }
    out
}

/// CSV: the metadata as `#` lines above the results; every other sheet in a file of its own
/// beside it (…_inclusions.csv, …_qa-qc.csv, …_group_ages.csv). Gives the files written.
pub fn write_csv_with(session: &Session, red: &Reduction, choice: &ExportChoice, path: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let sheets = export_sheets(session, red, choice);
    let mut main = String::new();
    let mut written = Vec::new();
    for (name, t) in &sheets {
        match name.as_str() {
            "Metadata" => {
                for r in &t.rows {
                    if let [Cell::Text(k), Cell::Text(v)] = r.as_slice() {
                        let _ = writeln!(main, "# {k}: {v}");
                    }
                }
            }
            "Results" => main.push_str(&table_csv(t)),
            _ => {}
        }
    }
    std::fs::write(path, main).map_err(|e| format!("{}: {e}", path.display()))?;
    written.push(path.to_path_buf());
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "results".into());
    for (name, t) in &sheets {
        if name == "Metadata" || name == "Results" {
            continue;
        }
        let other = path.with_file_name(format!("{stem}_{}.csv", name.to_lowercase().replace(' ', "_")));
        std::fs::write(&other, table_csv(t)).map_err(|e| format!("{}: {e}", other.display()))?;
        written.push(other);
    }
    Ok(written)
}

/// One Excel workbook with a sheet for each part chosen.
pub fn write_xlsx_with(session: &Session, red: &Reduction, choice: &ExportChoice, path: &Path) -> Result<(), String> {
    use rust_xlsxwriter::{Format, Workbook};
    let err = |e: rust_xlsxwriter::XlsxError| e.to_string();
    let mut book = Workbook::new();
    let bold = Format::new().set_bold();
    let sheets = export_sheets(session, red, choice);
    if sheets.is_empty() {
        return Err("Nothing chosen to export.".into());
    }
    for (name, t) in &sheets {
        let sheet = book.add_worksheet().set_name(name).map_err(err)?;
        for (c, h) in t.headers.iter().enumerate() {
            sheet.write_string_with_format(0, c as u16, h, &bold).map_err(err)?;
        }
        for (r, row) in t.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                match cell {
                    Cell::Text(s) => {
                        sheet.write_string(r as u32 + 1, c as u16, s).map_err(err)?;
                    }
                    Cell::Num(v) => {
                        sheet.write_number(r as u32 + 1, c as u16, *v).map_err(err)?;
                    }
                    Cell::Empty => {}
                }
            }
        }
        if name == "Metadata" {
            sheet.set_column_width(0, 44).map_err(err)?;
            sheet.set_column_width(1, 110).map_err(err)?;
        } else if name == "Results" || name == "Inclusions" {
            sheet.set_freeze_panes(1, 1).map_err(err)?;
        }
    }
    book.save(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// An OpenDocument spreadsheet (LibreOffice, OpenOffice) with a sheet for each part chosen;
/// numbers stay numbers.
pub fn write_ods_with(session: &Session, red: &Reduction, choice: &ExportChoice, path: &Path) -> Result<(), String> {
    use std::io::Write as _;
    let sheets = export_sheets(session, red, choice);
    if sheets.is_empty() {
        return Err("Nothing chosen to export.".into());
    }
    let mut content = String::from(r##"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.2"><office:automatic-styles><style:style style:name="h" style:family="table-cell"><style:text-properties fo:font-weight="bold"/></style:style></office:automatic-styles><office:body><office:spreadsheet>"##);
    for (name, t) in &sheets {
        let _ = write!(content, "<table:table table:name=\"{}\"><table:table-row>", xml(name));
        for h in &t.headers {
            let _ = write!(content, "<table:table-cell table:style-name=\"h\" office:value-type=\"string\"><text:p>{}</text:p></table:table-cell>", xml(h));
        }
        content += "</table:table-row>";
        for row in &t.rows {
            content += "<table:table-row>";
            for c in row {
                match c {
                    Cell::Num(v) if v.is_finite() => {
                        let _ = write!(content, "<table:table-cell office:value-type=\"float\" office:value=\"{v}\"><text:p>{}</text:p></table:table-cell>", c.csv());
                    }
                    Cell::Text(s) => {
                        let _ = write!(content, "<table:table-cell office:value-type=\"string\"><text:p>{}</text:p></table:table-cell>", xml(s));
                    }
                    _ => content += "<table:table-cell/>",
                }
            }
            content += "</table:table-row>";
        }
        content += "</table:table>";
    }
    content += "</office:spreadsheet></office:body></office:document-content>";
    let manifest = r##"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"##;
    let e = |e: std::io::Error| format!("{}: {e}", path.display());
    let z_err = |e: zip::result::ZipError| e.to_string();
    let f = std::fs::File::create(path).map_err(e)?;
    let mut z = zip::ZipWriter::new(f);
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    z.start_file("mimetype", stored).map_err(z_err)?;
    z.write_all(b"application/vnd.oasis.opendocument.spreadsheet").map_err(e)?;
    z.start_file("content.xml", deflated).map_err(z_err)?;
    z.write_all(content.as_bytes()).map_err(e)?;
    z.start_file("META-INF/manifest.xml", deflated).map_err(z_err)?;
    z.write_all(manifest.as_bytes()).map_err(e)?;
    z.finish().map_err(z_err)?;
    Ok(())
}

pub fn qa_label(s: QaStatus) -> &'static str {
    match s {
        QaStatus::Pass => "Pass",
        QaStatus::Warn => "Warning",
        QaStatus::Alarm => "Alarm",
        QaStatus::Primary => "Primary (agrees by construction)",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IsoplotFormat {
    /// x = 207Pb/235U, y = 206Pb/238U.
    Wetherill,
    /// x = 238U/206Pb, y = 207Pb/206Pb.
    TeraWasserburg,
}

/// CSV for IsoplotR's U-Pb input with propagated uncertainties at 1 sigma, its default.
pub fn isoplotr_text(session: &Session, red: &Reduction, format: IsoplotFormat, groups: &[u64]) -> String {
    let mut out = String::new();
    out.push_str(match format {
        IsoplotFormat::Wetherill => "Pb207U235,errPb207U235,Pb206U238,errPb206U238,rhoXY\n",
        IsoplotFormat::TeraWasserburg => "U238Pb206,errU238Pb206,Pb207Pb206,errPb207Pb206,rhoXY\n",
    });
    for (s, r) in session.selections.iter().zip(&red.selections) {
        if s.excluded || !groups.contains(&s.group) {
            continue;
        }
        let Some(u) = &r.upb else { continue };
        let row = match format {
            IsoplotFormat::Wetherill => [u.r75.mean, u.r75.prop2s / 2.0, u.r68.mean, u.r68.prop2s / 2.0, u.rho_68_75],
            IsoplotFormat::TeraWasserburg => [u.r38, u.r38_prop2s / 2.0, u.r76.mean, u.r76.prop2s / 2.0, u.rho_76_38],
        };
        if row.iter().all(|v| v.is_finite()) {
            let cells: Vec<String> = row.iter().map(|v| format!("{v:.7}")).collect();
            let _ = writeln!(out, "{}", cells.join(","));
        }
    }
    out
}

/// Every sweep of one selection at every step, so any number can be recalculated by hand.
pub fn sweeps_csv(session: &Session, red: &Reduction, selection: &Selection) -> String {
    let inputs = &session.inputs;
    let range = inputs.range(selection.start, selection.end);
    let mut headers = vec!["Time (s)".to_string()];
    for c in &inputs.channels {
        headers.push(format!("{} raw CPS", c.name));
        headers.push(format!("{} baseline", c.name));
    }
    let table = sweeps_for(session, red, selection);
    if table.is_some() {
        headers.push("Beam seconds".to_string());
        for kind in RatioKind::ALL {
            headers.push(format!("{} raw", kind.key()));
            headers.push(format!("{} down-hole corrected", kind.key()));
            headers.push(format!("{} final", kind.key()));
            headers.push(format!("{} kept", kind.key()));
        }
    }
    let mut out = String::new();
    let _ = writeln!(out, "# Selection {} from ChemChron {}", selection.label, crate::VERSION);
    let _ = writeln!(out, "{}", headers.join(","));
    for (row, i) in range.clone().enumerate() {
        let t = inputs.time[i];
        let mut cells = vec![format_number(t)];
        for (c, channel) in inputs.channels.iter().enumerate() {
            cells.push(format_number(channel.values[i]));
            let b = red.baseline.get(c).and_then(|b| b.as_ref()).map_or(0.0, |cv| cv.eval(t));
            cells.push(format_number(b));
        }
        if let Some(tb) = &table {
            cells.push(format_number(tb.tau[row]));
            for kind in RatioKind::ALL {
                let k = kind as usize;
                cells.push(format_number(tb.raw[k][row]));
                cells.push(format_number(tb.downhole[k][row]));
                cells.push(format_number(tb.fin[k][row]));
                cells.push(if tb.keep[k][row] { "yes" } else { "no" }.to_string());
            }
        }
        let _ = writeln!(out, "{}", cells.join(","));
    }
    out
}
