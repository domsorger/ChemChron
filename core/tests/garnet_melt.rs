// SPDX-License-Identifier: GPL-3.0-or-later
//! Garnet and melt analysed by EPMA for their composition: import of an
//! export without Th, U, Pb, the garnet formula with end-members (all Fe²⁺
//! and Fe³⁺ by charge balance) and the melt quantities. All values synthetic.

use chemchron_core::constants::*;
use chemchron_core::epma::process_csv_text;
use chemchron_core::formula::{melt_fields, write_mineral_fields};
use chemchron_core::processing::{Context, PerMineral};
use chemchron_core::reference::Refs;
use chemchron_core::row::*;

/// Oxide wt% of a garnet built from a known formula: Alm 60, Prp 25, Grs 8,
/// Sps 4, Adr 3 (Fe³⁺ 0.06 apfu), normalised to 100 %.
fn garnet_wt() -> Vec<(&'static str, f64)> {
    let m = |o: &str| oxide_molar_mass(o).unwrap();
    let (fe2, mg, ca, mn, fe3) = (3.0 * 0.60, 3.0 * 0.25, 3.0 * 0.11, 3.0 * 0.04, 0.06);
    let parts = [
        ("SiO2", 3.0 * m("SiO2")),
        ("Al2O3", (2.0 - fe3) / 2.0 * m("Al2O3")),
        ("FeO", (fe2 + fe3) * m("FeO")),
        ("MgO", mg * m("MgO")),
        ("CaO", ca * m("CaO")),
        ("MnO", mn * m("MnO")),
    ];
    let total: f64 = parts.iter().map(|p| p.1).sum();
    parts.iter().map(|(o, v)| (*o, 100.0 * v / total)).collect()
}

fn export_text() -> String {
    let g = garnet_wt();
    let v = |o: &str| g.iter().find(|x| x.0 == o).unwrap().1;
    let cols = ["F", "MgO", "SiO2", "Al2O3", "FeO", "MnO", "K2O", "CaO", "Cr2O3", "TiO2"];
    let mut s = String::from("ALL, ,,Group: Analyses,Sample: Analyses_0001_QNT,Page,1\n ,,,\nPoint,Comment,");
    s.push_str(&cols.iter().map(|c| format!("{c}(Mass%)")).collect::<Vec<_>>().join(","));
    s.push_str(",Total(Mass%),X,Y,Z,");
    s.push_str(&["F", "Mg", "Si", "Al", "Fe", "Mn", "K", "Ca", "Cr", "Ti"].iter().map(|c| format!("{c}(Error%)")).collect::<Vec<_>>().join(","));
    s.push('\n');
    for k in 0..3 {
        let vals: Vec<String> = cols.iter().map(|c| format!("{:.4}", if ["F", "K2O", "Cr2O3", "TiO2"].contains(c) { 0.0 } else { v(c) })).collect();
        s.push_str(&format!("{},demo_grt1 Line {:03},{},100.0,{:.4},15.8606,10.5965,{}\n", k + 1, k + 1, vals.join(","), 0.4516 + 0.03 * k as f64, ["2.0"; 10].join(",")));
    }
    // a quartz point on the same line and a melt (glass) point
    s.push_str("4,demo_grt1 Line 004,0,0,99.9,0,0.05,0,0,0,0,0,100.0,0.5416,15.8606,10.5965,2,2,2,2,2,2,2,2,2,2\n");
    s.push_str("5,demo_gl1,0.1,0.4,70.5,14.2,1.6,0.03,4.7,0.6,0,0.2,92.33,0.9,16.0,10.6,2,2,2,2,2,2,2,2,2,2\n");
    s
}

#[test]
fn a_garnet_export_without_th_u_pb_imports_for_composition() {
    let refs = Refs::new();
    let decay = DecayConstants::steiger_jaeger_1977();
    let ctx = |act: &[String]| Context {
        decay: &decay,
        refs: &refs,
        active: act.to_vec(),
        long_term: PerMineral::None,
        excess: PerMineral::None,
        dp: DecimalPlaces::default(),
        thresholds: MineralIdThresholds::default(),
    };
    let imp = process_csv_text(&export_text(), "demo_garnet.csv", &ctx).unwrap();
    assert_eq!(imp.results.len(), 5, "skipped: {:?}", imp.skipped);
    for o in ["MgO", "SiO2", "Al2O3", "FeO", "MnO", "K2O", "CaO", "Cr2O3", "TiO2", "F"] {
        assert!(imp.active.contains(&o.to_string()), "{o} active: {:?}", imp.active);
    }
    let g = &imp.results[0];
    assert_eq!(text(g, "Mineral"), "Garnet");
    assert!(num(g, "Age_Ma").is_none(), "no age for a garnet");
    assert!(num(g, "ThO2_wt%").is_none() && num(g, "PbO_wt%").is_none(), "Th, U, Pb not measured: empty, not 0");
    // all Fe as Fe²⁺: Fe end-member takes the andradite Fe
    let close = |k: &str, want: f64, tol: f64| {
        let v = num(g, k).unwrap_or(f64::NAN);
        assert!((v - want).abs() <= tol, "{k}: {v} against {want}");
    };
    close("X_alm", 1.86 / (1.86 + 0.75 + 0.12 + 0.33), 0.002);
    close("Fe3_apfu", 0.06, 0.002);
    close("X_adr", 0.0, 1e-9);
    // with Fe3+ by charge balance (EPMA settings) the true end-members come back
    let ctx3 = |act: &[String]| Context {
        decay: &decay,
        refs: &refs,
        active: act.to_vec(),
        long_term: PerMineral::None,
        excess: PerMineral::None,
        dp: DecimalPlaces::default(),
        thresholds: MineralIdThresholds { garnet_fe3: true, ..Default::default() },
    };
    let imp3 = process_csv_text(&export_text(), "demo_garnet.csv", &ctx3).unwrap();
    let g3 = &imp3.results[0];
    for (k, want) in [("X_alm", 0.60), ("X_prp", 0.25), ("X_grs", 0.08), ("X_sps", 0.04), ("X_adr", 0.03)] {
        let v = num(g3, k).unwrap_or(f64::NAN);
        assert!((v - want).abs() <= 0.002, "{k} with Fe3+: {v} against {want}");
    }
    assert!(text(g3, "Mineral_Formula").contains("Fe3+0.06"), "{}", text(g3, "Mineral_Formula"));
    assert!(text(g, "Mineral_Formula").contains("Si3.0"), "{}", text(g, "Mineral_Formula"));
    assert!(num(g, "Stage_X").is_some() && num(g, "EPMA_Total").is_some());
    assert_ne!(text(&imp.results[3], "Mineral"), "Garnet", "quartz point");
    let melt = &imp.results[4];
    assert_eq!(text(melt, "Mineral"), "Melt");
    // this export has no Na2O: no A/CNK rather than a wrong one
    assert!(num(melt, "ASI").is_none(), "{:?}", num(melt, "ASI"));
    assert!(num(melt, "H2O_by_diff").is_some_and(|h| (h - 7.67).abs() < 0.1));
}

#[test]
fn the_norm_returns_the_minerals_a_melt_was_made_of() {
    // 30 quartz, 25 orthoclase, 30 albite, 10 anorthite, 5 corundum (wt%)
    let m = |o: &str| oxide_molar_mass(o).unwrap();
    let (qz, or, ab, an, c) = (30.0 / 60.0843, 25.0 / 278.33, 30.0 / 262.22, 10.0 / 278.21, 5.0 / 101.9613);
    let mut w = std::collections::BTreeMap::new();
    w.insert("SiO2".to_string(), (qz + 3.0 * or + 3.0 * ab + 2.0 * an) * m("SiO2"));
    w.insert("Al2O3".to_string(), (or / 2.0 + ab / 2.0 + an + c) * m("Al2O3"));
    w.insert("K2O".to_string(), or / 2.0 * m("K2O"));
    w.insert("Na2O".to_string(), ab / 2.0 * m("Na2O"));
    w.insert("CaO".to_string(), an * m("CaO"));
    let mut row = Row::new();
    melt_fields(&mut row, &w, &DecimalPlaces::default());
    for (k, want) in [("Norm_Qz", 30.0), ("Norm_Or", 25.0), ("Norm_Ab", 30.0), ("Norm_An", 10.0), ("Norm_C", 5.0)] {
        let v = num(&row, k).unwrap();
        assert!((v - want).abs() < 0.05, "{k}: {v} against {want}");
    }
    let al = w["Al2O3"] / m("Al2O3");
    let asi = al / (w["CaO"] / m("CaO") + w["Na2O"] / m("Na2O") + w["K2O"] / m("K2O"));
    assert!((num(&row, "ASI").unwrap() - asi).abs() < 2e-3);
    // a monazite analysis is not touched by the garnet and melt fields
    let mut mnz = Row::new();
    let mut wm = std::collections::BTreeMap::new();
    for (o, v) in [("P2O5", 29.0), ("Ce2O3", 29.0), ("La2O3", 14.0), ("CaO", 1.4), ("SiO2", 0.5), ("FeO", 0.3)] {
        wm.insert(o.to_string(), v);
    }
    let active: Vec<String> = ["P2O5", "Ce2O3", "La2O3", "CaO", "SiO2", "FeO"].iter().map(|s| s.to_string()).collect();
    write_mineral_fields(&mut mnz, &wm, &active, "Monazite", &DecimalPlaces::default(), false);
    assert!(mnz.get("X_alm").is_none() && mnz.get("ASI").is_none());
    assert!(mnz.get("Fe_af").is_none(), "FeO stays out of the monazite formula");
}

/// A real microprobe file, given by path (never part of the repository):
/// CHEMCHRON_GARNET_FILE=... cargo test -p chemchron-core --test garnet_melt local -- --ignored --nocapture
#[test]
#[ignore]
fn local_garnet_file() {
    let Ok(path) = std::env::var("CHEMCHRON_GARNET_FILE") else { return };
    let refs = Refs::new();
    let decay = DecayConstants::steiger_jaeger_1977();
    let ctx = |act: &[String]| Context {
        decay: &decay,
        refs: &refs,
        active: act.to_vec(),
        long_term: PerMineral::None,
        excess: PerMineral::None,
        dp: DecimalPlaces::default(),
        thresholds: MineralIdThresholds::default(),
    };
    let imp = chemchron_core::epma::process_csv_file(std::path::Path::new(&path), &ctx).unwrap();
    let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
    for r in &imp.results {
        *kinds.entry(text(r, "Mineral")).or_default() += 1;
    }
    println!("{} analyses, active {:?}, minerals {kinds:?}, skipped {}", imp.results.len(), imp.active, imp.skipped.len());
    let g: Vec<&Row> = imp.results.iter().filter(|r| text(r, "Mineral") == "Garnet").collect();
    let med = |k: &str| {
        let mut v: Vec<f64> = g.iter().filter_map(|r| num(r, k)).collect();
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
    };
    println!("garnet medians: Si {:.3} Fe3 {:.3} Alm {:.3} Prp {:.3} Grs {:.3} Sps {:.3}", med("Si_af"), med("Fe3_apfu"), med("X_alm"), med("X_prp"), med("X_grs"), med("X_sps"));
    println!("first: {} at X {:?} Y {:?}", text(g[0], "Mineral_Formula"), num(g[0], "Stage_X"), num(g[0], "Stage_Y"));
}
