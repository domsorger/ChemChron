// SPDX-License-Identifier: GPL-3.0-or-later
//! The simulated inclusion session: every inclusion's host-subtracted
//! composition against the truth of the simulation.

use chemchron_laser_core::drs::reduce;
use chemchron_laser_core::model::*;
use chemchron_laser_core::synthetic_inclusions::{self as demo, MELT, ZIRCON};

fn truth(table: &[(&str, f64)], e: &str) -> f64 {
    table.iter().find(|r| r.0 == e).map_or(f64::NAN, |r| r.1)
}

fn report() -> Vec<(String, String, Vec<(String, f64, f64, bool, f64)>)> {
    report_for(1)
}

fn report_for(seed: u64) -> Vec<(String, String, Vec<(String, f64, f64, bool, f64)>)> {
    let s = demo::session(seed);
    let red = reduce(&s);
    let mut out = Vec::new();
    for (i, sel) in s.selections.iter().enumerate() {
        let Some(setup) = &sel.inclusion else { continue };
        let r = red.selections[i].inclusion.as_ref().expect("calculated");
        let r = match r {
            Ok(r) => r,
            Err(e) => panic!("{}: {e}", sel.label),
        };
        let table: &[(&str, f64)] = if sel.comment == "zircon inclusion" { &ZIRCON } else { &MELT };
        let vals = r
            .values
            .iter()
            .map(|v| (v.element.clone(), v.ppm / truth(table, &v.element), v.unc2s / v.ppm.abs(), v.below_lod, v.host_share))
            .collect();
        out.push((sel.label.clone(), format!("{:?} {:?} x={:?} {}", setup.kind, setup.method, r.x, r.warnings.join(" | ")), vals));
    }
    out
}

#[test]
#[ignore]
fn print_inclusion_demo() {
    for (label, info, vals) in report() {
        println!("{label}: {info}");
        let line: Vec<String> = vals
            .iter()
            .map(|(e, f, u, b, h)| format!("{e} {f:.2}±{:.0}%{}{}", 100.0 * u, if *b { "<" } else { "" }, if *h > 10.0 { "h" } else { "" }))
            .collect();
        println!("   {}", line.join(" "));
    }
}

fn value<'a>(vals: &'a [(String, f64, f64, bool, f64)], e: &str) -> &'a (String, f64, f64, bool, f64) {
    vals.iter().find(|v| v.0 == e).unwrap_or_else(|| panic!("{e} missing"))
}

#[test]
fn the_demo_inclusions_come_out_right() {
    let all = report();
    assert_eq!(all.len(), 10, "six melt inclusions and a zircon in garnet, three melt inclusions in monazite");
    for (label, info, vals) in &all {
        let near = |e: &str, tol: f64| {
            let v = value(vals, e);
            assert!((v.1 - 1.0).abs() <= tol, "{label} ({info}): {e} is {:.3} of the truth", v.1);
        };
        // only the inclusion with the trapped zircon warns of a crystal
        assert_eq!(info.contains("trapped crystal"), label == "DEMO-GRT_3_incl", "{label}: {info}");
        if info.contains("Mineral") {
            // zircon in garnet
            near("Zr", 0.1);
            near("Hf", 0.1);
            near("U", 0.15);
            continue;
        }
        if label.starts_with("DEMO-GRT") {
            for e in ["Na", "Rb", "Ba", "Sr"] {
                near(e, 0.2);
            }
            near("Cs", 0.3);
            for e in ["La", "Th", "U"] {
                near(e, 0.4);
            }
            for e in ["Rb", "Ba", "Cs"] {
                assert!(!value(vals, e).3, "{label}: {e} should be above its detection limit");
            }
            // the HREE are the garnet's: not determinable
            for e in ["Yb", "Lu"] {
                let v = value(vals, e);
                assert!(v.3 || v.4 > 10.0, "{label}: {e} should be flagged");
            }
        } else {
            for e in ["Na", "Al", "Si", "K", "Rb", "Ba"] {
                near(e, 0.1);
            }
            for e in ["La", "Th", "Yb"] {
                assert!(value(vals, e).3, "{label}: {e} of melt in monazite must be below the detection limit");
            }
        }
    }
}

#[test]
fn the_sweep_fit_handles_the_zoned_garnet() {
    // Y of a single small inclusion is noisy: the mean of several simulated sessions
    let (mut fit, mut interval) = (0.0, 0.0);
    let n = 8;
    for seed in 1..=n {
        let s = demo::session(seed);
        let i = s.selections.iter().position(|x| x.inclusion.as_ref().is_some_and(|u| u.method == InclusionMethod::SweepFit)).expect("a sweep-fit inclusion");
        let y_of = |sess: &Session| {
            let red = reduce(sess);
            let r = red.selections[i].inclusion.clone().unwrap().unwrap();
            r.values.iter().find(|v| v.element == "Y").unwrap().ppm / truth(&MELT, "Y")
        };
        fit += y_of(&s) / n as f64;
        let mut by_interval = s.clone();
        by_interval.selections[i].inclusion.as_mut().unwrap().method = InclusionMethod::HostInterval;
        let yi = y_of(&by_interval);
        interval += yi / n as f64;
    }
    assert!(interval > 3.0, "with the host interval the zoned garnet's Y goes into the melt: {interval}");
    assert!((fit - 1.0).abs() < 0.5, "sweep fit {fit} against host interval {interval}");
}

#[test]
fn a_saved_inclusion_setup_reads_back() {
    let s = demo::session(1);
    let sel = s.selections.iter().find(|x| x.inclusion.is_some()).unwrap();
    let text = serde_json::to_string(sel).unwrap();
    let back: Selection = serde_json::from_str(&text).unwrap();
    assert_eq!(back.inclusion, sel.inclusion);
    // an old selection without the field still reads
    let old = text.replace(&format!(",\"inclusion\":{}", serde_json::to_string(&sel.inclusion).unwrap()), "");
    assert!(!old.contains("\"inclusion\""));
    let back: Selection = serde_json::from_str(&old).unwrap();
    assert!(back.inclusion.is_none());
}

#[test]
#[ignore]
fn spread_over_seeds() {
    for e in ["Na", "K", "Rb", "Cs", "Ba", "La", "Nd", "Th", "U", "Zr", "Hf"] {
        let mut by: std::collections::BTreeMap<String, Vec<f64>> = Default::default();
        for seed in 1..=12 {
            for (label, info, vals) in report_for(seed) {
                let kind = format!("{} {}", &label[..8], info.split(' ').next().unwrap());
                by.entry(kind).or_default().push(value(&vals, e).1);
            }
        }
        let line: Vec<String> = by.iter().map(|(k, v)| {
            let m = v.iter().sum::<f64>() / v.len() as f64;
            let sd = (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt();
            format!("{k}: {m:.3}±{sd:.3}")
        }).collect();
        println!("{e}: {}", line.join("; "));
    }
}

/// The inclusions of one demo assemblage and their results.
fn assemblage(s: &Session, red: &chemchron_laser_core::drs::Reduction, name: &str) -> Vec<chemchron_laser_core::drs::inclusion::InclusionResult> {
    s.selections
        .iter()
        .zip(&red.selections)
        .filter(|(sel, _)| sel.inclusion.as_ref().is_some_and(|i| i.assemblage == name))
        .map(|(_, r)| r.inclusion.clone().unwrap().unwrap())
        .collect()
}

#[test]
fn the_mixing_line_across_an_assemblage_reads_the_melt() {
    use chemchron_laser_core::drs::inclusion::assemblage_line;
    let s = demo::session(1);
    let red = reduce(&s);
    let res = assemblage(&s, &red, &format!("{} glassy", demo::GARNET));
    assert_eq!(res.len(), 3);
    // the mixture's content is the mass balance of the host-interval solution
    let plain = &res[0];
    for v in &plain.values {
        let x = plain.x.unwrap();
        let expected = x * v.ppm + (1.0 - x) * v.host_ppm.unwrap();
        assert!((v.mix_ppm - expected).abs() <= 1e-6 * expected.abs().max(1.0), "{}: {} against {expected}", v.element, v.mix_ppm);
    }
    let refs: Vec<&_> = res.iter().collect();
    let channel = |e: &str| plain.values.iter().find(|v| v.element == e).unwrap().channel;
    for e in ["Na", "K", "Rb", "Ba"] {
        let line = assemblage_line(&refs, channel(e)).expect("three inclusions");
        assert_eq!(line.points.len(), 3);
        let f = line.inclusion / truth(&MELT, e);
        println!("{e}: line {:.3} of the truth ± {:.3}, host at 0 {:.3} measured {:.3}", f, line.inclusion_2se / truth(&MELT, e), line.host_at_zero, line.host_measured);
        assert!((f - 1.0).abs() < 0.2, "{e}: the line gives {f:.3} of the truth");
    }
    // Si: the line at x = 0 meets the garnet's own Si (its host standard)
    let si = assemblage_line(&refs, channel("Si")).unwrap();
    assert!((si.host_at_zero / si.host_measured - 1.0).abs() < 0.05, "Si host {} against {}", si.host_at_zero, si.host_measured);
    // fewer than three inclusions: no line
    assert!(assemblage_line(&refs[..2], channel("Rb")).is_none());
}
