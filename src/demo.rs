// SPDX-License-Identifier: GPL-3.0-or-later
//! The demo: the simulated laser session and, for the same spots, simulated
//! EPMA analyses (same labels, compositions from the same "true" materials,
//! PbO from the true age), linked in Combined results. Every part of
//! ChemChron can be tried with it.

use crate::app::{ChemApp, Part};
use chemchron_core::constants::{oxide_element_fraction, DecayConstants};
use chemchron_core::row::*;
use chemchron_laser_core::synthetic::{true_ppm, truths};

/// Small reproducible scatter (± `rel`, relative).
fn wiggle(k: usize, salt: u64, rel: f64) -> f64 {
    let mut x = (k as u64).wrapping_mul(6364136223846793005).wrapping_add(salt.wrapping_mul(1442695040888963407));
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    let u = (x % 10_000) as f64 / 10_000.0; // 0..1
    1.0 + rel * (2.0 * u - 1.0)
}

/// EPMA table (CSV text) for the sample and reference spots of the demo laser session.
pub fn demo_epma_csv(labels: &[(String, String)]) -> String {
    let d = DecayConstants::default();
    let oxides: [(&str, &str); 14] = [
        ("P2O5", "P"), ("SiO2", ""), ("CaO", "Ca"), ("Y2O3", "Y"), ("La2O3", "La"), ("Ce2O3", "Ce"), ("Pr2O3", "Pr"),
        ("Nd2O3", "Nd"), ("Sm2O3", "Sm"), ("Gd2O3", "Gd"), ("Dy2O3", "Dy"), ("ThO2", ""), ("UO2", ""), ("PbO", ""),
    ];
    let mut out = String::from("Label");
    for (o, _) in &oxides {
        out.push_str(&format!(",{o}"));
    }
    out.push('\n');
    for (k, (label, material)) in labels.iter().enumerate() {
        let Some(t) = truths().into_iter().find(|t| t.name == material) else { continue };
        let th = t.th * wiggle(k, 1, 0.08);
        let u = t.u * wiggle(k, 2, 0.08);
        let pb = chemchron_core::age::total_radiogenic_pb_ppm(th, u, t.age_ma * 1e6, &d) * wiggle(k, 3, 0.012);
        out.push_str(label);
        for (o, el) in &oxides {
            let ppm = match *o {
                "ThO2" => th,
                "UO2" => u,
                "PbO" => pb,
                "SiO2" => 1500.0 * wiggle(k, 4, 0.3),
                _ => true_ppm(material, el).unwrap_or(0.0) * wiggle(k, 5 + el.len() as u64, 0.04),
            };
            let wt = ppm / 1e4 / oxide_element_fraction(o);
            out.push_str(&format!(",{wt:.4}"));
        }
        out.push('\n');
    }
    out
}

/// Microprobe export (the instrument's "Point, Comment, …(Mass%)" layout, no
/// Th, U, Pb) of the inclusion demo: a zoned garnet profile across a grain
/// (41 points, 30 µm apart, with stage X/Y, errors and detection limits; two
/// points hit quartz and a crack), the clean garnet spot of the laser session,
/// and the glassy melt inclusions under the labels of their laser spots.
pub fn demo_garnet_epma_csv() -> String {
    use chemchron_laser_core::synthetic_inclusions::{GARNET_HOST, MELT};
    let cols = ["MgO", "Na2O", "SiO2", "Al2O3", "FeO", "MnO", "K2O", "CaO", "Cr2O3", "TiO2", "P2O5"];
    let el = ["Mg", "Na", "Si", "Al", "Fe", "Mn", "K", "Ca", "Cr", "Ti", "P"];
    let mut s = String::from("ALL, ,,Group: Demo,Sample: Demo_garnet_QNT,Page,1\n ,,,\nPoint,Comment,");
    s.push_str(&cols.iter().map(|c| format!("{c}(Mass%)")).collect::<Vec<_>>().join(","));
    s.push_str(",Total(Mass%),X,Y,Z,");
    s.push_str(&el.iter().map(|e| format!("{e}(Error%)")).collect::<Vec<_>>().join(","));
    s.push(',');
    s.push_str(&el.iter().map(|e| format!("{e}(D.L.)")).collect::<Vec<_>>().join(","));
    s.push('\n');
    let dl = [190.0, 260.0, 340.0, 230.0, 560.0, 480.0, 150.0, 210.0, 420.0, 380.0, 300.0];
    let err = |w: f64, k: usize, j: usize| -> f64 { (100.0 * (0.012 + 0.04 / w.max(0.05).sqrt()) * wiggle(k, 90 + j as u64, 0.1)).min(99.0) };
    let mut point = 0;
    let mut line = |s: &mut String, label: &str, wt: &[f64; 11], x: f64, y: f64, k: usize| {
        point += 1;
        let total: f64 = wt.iter().sum();
        s.push_str(&format!("{point},{label},"));
        s.push_str(&wt.iter().map(|v| format!("{v:.3}")).collect::<Vec<_>>().join(","));
        s.push_str(&format!(",{total:.3},{x:.4},{y:.4},10.5960,"));
        s.push_str(&wt.iter().enumerate().map(|(j, v)| format!("{:.2}", err(*v, k, j))).collect::<Vec<_>>().join(","));
        s.push(',');
        s.push_str(&dl.iter().map(|d| format!("{d:.0}")).collect::<Vec<_>>().join(","));
        s.push('\n');
    };
    let oxide_wt = |ppm: f64, o: &str| ppm / 1e4 / oxide_element_fraction(o);
    // the garnet profile: core rich in Mn and Ca, rim richer in Mg and Fe (prograde growth zoning)
    for k in 0..41 {
        let u = (k as f64 - 20.0) / 20.0; // −1 rim … 0 core … +1 rim
        let core = 1.0 - u * u;
        let (alm, prp, grs, sps) = (0.66 + 0.10 * (1.0 - core), 0.22 - 0.08 * core, 0.06 + 0.05 * core, 0.06 * core + 0.015);
        let n = alm + prp + grs + sps;
        let (fe, mg, ca, mn) = (3.0 * alm / n, 3.0 * prp / n, 3.0 * grs / n, 3.0 * sps / n);
        let m = |o: &str| chemchron_core::constants::oxide_molar_mass(o).unwrap_or(f64::NAN);
        let parts = [mg * m("MgO"), 0.0, 3.0 * m("SiO2"), 1.0 * m("Al2O3"), fe * m("FeO"), mn * m("MnO"), 0.0, ca * m("CaO"), 0.0, 0.0, 0.0];
        let sum: f64 = parts.iter().sum();
        let mut wt = [0.0; 11];
        for j in 0..11 {
            wt[j] = 100.0 * parts[j] / sum * wiggle(k, 40 + j as u64, 0.006) * wiggle(k, 70, 0.004);
        }
        wt[1] = 0.02 * wiggle(k, 81, 0.5);
        wt[9] = 0.05 * wiggle(k, 82, 0.5);
        if k == 13 {
            // a quartz grain on the line
            wt = [0.01, 0.0, 99.6, 0.04, 0.1, 0.0, 0.0, 0.01, 0.0, 0.0, 0.0];
        }
        if k == 29 {
            // a crack: low total
            for v in wt.iter_mut() {
                *v *= 0.82;
            }
        }
        line(&mut s, &format!("DEMO-GRT_profile Line {:03}", k + 1), &wt, 2.0 + 0.0212 * k as f64, 14.0 + 0.0212 * k as f64, k);
    }
    let from = |table: &[(&str, f64); 26], k: usize| -> [f64; 11] {
        let g = |e: &str| table.iter().find(|r| r.0 == e).map_or(0.0, |r| r.1);
        let mut wt = [0.0; 11];
        for (j, (o, e)) in cols.iter().zip(el).enumerate() {
            wt[j] = oxide_wt(g(e), o) * wiggle(k, 120 + j as u64, 0.01);
        }
        wt
    };
    // the clean garnet spot of the laser session (its host composition)
    line(&mut s, "DEMO-GRT_1", &from(&GARNET_HOST, 200), 3.1, 15.2, 200);
    // glassy melt inclusions, labelled like their laser spots
    for (k, label) in ["DEMO-GRT_2", "DEMO-GRT_3", "DEMO-GRT_4", "DEMO-MNZ_2", "DEMO-MNZ_3"].iter().enumerate() {
        line(&mut s, label, &from(&MELT, 300 + k), 4.0 + 0.3 * k as f64, 16.0, 300 + k);
    }
    s
}

/// Opens the demo in every part: two laser sessions as most labs run them (one
/// for U–Pb, one for trace elements, on the same grains), EPMA analyses of the
/// same spots, and the results of both sessions linked in Combined results.
pub fn load(app: &mut ChemApp) {
    use chemchron_laser_core::model::DemoPart;
    app.new_project();
    // the analyses of both sessions (the same sample spots; references of each)
    let mut labels: Vec<(String, String)> = Vec::new();
    for part in [DemoPart::UPb, DemoPart::TraceElements] {
        let s = chemchron_laser_core::synthetic::demo_session_part(1, part);
        for sel in &s.selections {
            let Some(g) = s.group_of(sel) else { continue };
            if truths().iter().any(|t| t.name == g.name) && !labels.iter().any(|(l, _)| *l == sel.label) {
                labels.push((sel.label.clone(), g.name.clone()));
            }
        }
    }
    let path = std::env::temp_dir().join(format!("chemchron_demo_epma_{}.csv", std::process::id()));
    if std::fs::write(&path, demo_epma_csv(&labels)).is_err() {
        app.say("The demo EPMA data could not be written to the temporary folder.", true);
        return;
    }
    crate::epma::import_files(app, vec![path.clone()], false);
    let _ = std::fs::remove_file(&path);
    // sample groups as in the laser sessions
    for r in app.data.rows.iter_mut() {
        if truthy(r, "Is_Reference") {
            continue;
        }
        let l = text(r, "Label");
        if let Some((_, g)) = labels.iter().find(|(x, _)| *x == l) {
            set(r, "Flag", jstr(g));
        }
    }
    app.data.refresh(&app.settings);
    // trace elements first: sent to Combined results, then kept in the project
    app.laser.load_demo_part(DemoPart::TraceElements);
    crate::combine::link_laser_now(app);
    crate::laser_sessions::add_new(app);
    // the inclusion session: garnet and glass analysed by EPMA, the glassy
    // inclusions take their contents from the glass analysis with their label,
    // the polyphase ones the mean of their sample's glassy inclusions
    let gpath = std::env::temp_dir().join(format!("chemchron_demo_garnet_{}.csv", std::process::id()));
    if std::fs::write(&gpath, demo_garnet_epma_csv()).is_ok() {
        crate::epma::import_files(app, vec![gpath.clone()], true);
        let _ = std::fs::remove_file(&gpath);
        for r in app.data.rows.iter_mut() {
            let l = text(r, "Label");
            if l.starts_with("DEMO-GRT") || l.starts_with("DEMO-MNZ") {
                set(r, "Flag", jstr(if l.starts_with("DEMO-MNZ") { "DEMO-MNZ" } else { "DEMO-GRT" }));
            }
        }
        app.data.refresh(&app.settings);
    }
    app.laser.load_demo_part(DemoPart::Inclusions);
    {
        use chemchron_laser_core::model::{InclusionKind, MajorsSource};
        for sel in app.laser.session.selections.iter_mut() {
            if let Some(i) = sel.inclusion.as_mut() {
                i.majors = match i.kind {
                    InclusionKind::Glassy => MajorsSource::EpmaByLabel,
                    InclusionKind::Polyphase => MajorsSource::SampleMean,
                    InclusionKind::Mineral => MajorsSource::Typed,
                };
            }
        }
    }
    let _ = crate::link::inclusions_from_epma(app);
    app.laser.recalculate();
    crate::combine::link_laser_now(app);
    crate::laser_sessions::add_new(app);
    // the U–Pb session stays open
    app.laser.load_demo_part(DemoPart::UPb);
    crate::combine::link_laser_now(app);
    app.data.clear_history();
    app.part = Part::Laser;
    app.say("Demo: a simulated U–Pb session, a trace-element session and an inclusion session (garnet and monazite with melt and zircon inclusions; switch above), and simulated EPMA analyses of the same spots, a garnet profile and the glassy inclusions, linked in Combined results.", false);
}

#[cfg(test)]
mod tests {
    /// The garnet and glass file of the sample dataset is the demo's (rewrite it
    /// with CHEMCHRON_WRITE_DEMO=1 after changing the demo).
    #[test]
    fn the_sample_garnet_file_matches_the_demo() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/epma/examples/demo_epma_garnet_glass.csv");
        let text = super::demo_garnet_epma_csv();
        if std::env::var("CHEMCHRON_WRITE_DEMO").is_ok() {
            std::fs::write(&path, &text).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap_or_default(), text, "rewrite with CHEMCHRON_WRITE_DEMO=1");
    }
}
