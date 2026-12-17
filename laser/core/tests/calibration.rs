// SPDX-License-Identifier: GPL-3.0-or-later
//! Calibration and checks (stage 7) on the simulated trace-element session,
//! whose true contents are known: sum of oxides as internal standard, the
//! internal standard's uncertainty, reference materials side by side, the
//! check of each reference spot against its group, and element ratios.

use chemchron_laser_core::drs::{calib, reduce, series, subtracted, SeriesKey};
use chemchron_laser_core::model::*;
use chemchron_laser_core::oxides::sum_oxide;
use chemchron_laser_core::synthetic::{demo_session_part, test_elements, true_ppm};

fn te_demo() -> Session {
    demo_session_part(1, DemoPart::TraceElements)
}

fn gid(s: &Session, name: &str) -> u64 {
    s.groups.iter().find(|g| g.name == name).unwrap_or_else(|| panic!("group {name}")).id
}

fn channel_of(s: &Session, element: &str) -> usize {
    s.inputs.channels.iter().position(|c| c.isotope.as_ref().is_some_and(|i| i.element == element)).unwrap()
}

/// Elements of the simulated monazite (all measured; lead left out of the truth).
const MONAZITE: [&str; 19] = ["P", "Ca", "Y", "La", "Ce", "Pr", "Nd", "Sm", "Eu", "Gd", "Tb", "Dy", "Ho", "Er", "Tm", "Yb", "Lu", "Th", "U"];

fn true_total(material: &str) -> f64 {
    MONAZITE.iter().map(|e| true_ppm(material, e).unwrap_or(0.0) * sum_oxide(e).unwrap().1 / 1e4).sum()
}

#[test]
fn sum_of_oxides_recovers_the_internal_standard_and_the_contents() {
    let mut s = te_demo();
    for name in ["Sample A", "Sample B"] {
        let total = true_total(name);
        assert!(total > 80.0 && total < 110.0, "{name}: {total}");
        let g = s.groups.iter_mut().find(|g| g.name == name).unwrap();
        g.is_ppm = None;
        g.oxide_total = Some(total);
    }
    let red = reduce(&s);
    let te = red.te.as_ref().unwrap();
    for name in ["Sample A", "Sample B"] {
        let id = gid(&s, name);
        let ce_true = true_ppm(name, "Ce").unwrap();
        let mut ratios = Vec::new();
        for (sel, r) in s.selections.iter().zip(&red.selections).filter(|(x, _)| x.group == id && !x.excluded) {
            let d = te.derived_is.get(&sel.id).unwrap_or_else(|| panic!("{} has no sum-of-oxides value", sel.label));
            ratios.push(d.ppm / ce_true);
            assert!((d.ppm / ce_true - 1.0).abs() < 0.05, "{}: Ce {} vs {ce_true}", sel.label, d.ppm);
            assert!(d.rel2s > 0.0 && d.rel2s < 0.05, "{}: {}", sel.label, d.rel2s);
            assert!((d.oxides.iter().map(|o| o.1).sum::<f64>() - d.total).abs() < 1e-6);
            // the internal standard itself and the other elements follow
            let ce = r.te[channel_of(&s, "Ce")].as_ref().unwrap();
            assert!((ce.ppm / d.ppm - 1.0).abs() < 0.02, "{}", sel.label);
        }
        ratios.sort_by(f64::total_cmp);
        let median = ratios[ratios.len() / 2];
        assert!((median - 1.0).abs() < 0.02, "{name}: median Ce / truth {median}");
        for e in test_elements() {
            let c = channel_of(&s, e);
            let truth = true_ppm(name, e).unwrap();
            let mut v: Vec<f64> = s
                .selections
                .iter()
                .zip(&red.selections)
                .filter(|(x, _)| x.group == id && !x.excluded)
                .filter_map(|(_, r)| r.te[c].as_ref().map(|t| t.ppm / truth))
                .collect();
            v.sort_by(f64::total_cmp);
            let m = v[v.len() / 2];
            assert!((m - 1.0).abs() < 0.05, "{name} {e}: median {m} of truth");
        }
    }
    // the reference materials keep their accepted values
    let glass = gid(&s, "NIST612");
    assert!(s.selections.iter().filter(|x| x.group == glass).all(|x| !te.derived_is.contains_key(&x.id)));
}

#[test]
fn sum_of_oxides_without_an_internal_standard_channel_warns() {
    let mut s = te_demo();
    s.settings.te.use_internal_standard = false;
    s.groups.iter_mut().find(|g| g.name == "Sample A").unwrap().oxide_total = Some(98.0);
    let red = reduce(&s);
    assert!(red.warnings.iter().any(|w| w.contains("sum of oxides needs an internal-standard channel")), "{:?}", red.warnings);
}

#[test]
fn internal_standard_uncertainty_is_added_to_every_content() {
    let s0 = te_demo();
    let red0 = reduce(&s0);
    let mut s = te_demo();
    let a = gid(&s, "Sample A");
    s.groups.iter_mut().find(|g| g.id == a).unwrap().is_unc_pct = Some(10.0);
    // one spot with its own value and its own uncertainty
    let own = s.selections.iter().position(|x| x.group == a).unwrap();
    let ce_group = s.group(a).unwrap().is_ppm.unwrap();
    s.selections[own].is_ppm = Some(ce_group);
    s.selections[own].is_unc_pct = Some(4.0);
    let red = reduce(&s);
    let la = channel_of(&s, "La");
    for (i, (sel, r)) in s.selections.iter().zip(&red.selections).enumerate() {
        let (Some(v), Some(v0)) = (r.te[la].as_ref(), red0.selections[i].te[la].as_ref()) else { continue };
        assert!((v.ppm - v0.ppm).abs() < 1e-9 * v0.ppm.abs(), "contents don't change");
        let rel = if i == own { 0.04 } else if sel.group == a { 0.10 } else { 0.0 };
        assert!((v.is2s - rel * v.ppm.abs()).abs() < 1e-9 * v.ppm.abs(), "{}", sel.label);
        let expected = (v0.prop2s.powi(2) + v.is2s.powi(2)).sqrt();
        assert!((v.prop2s - expected).abs() < 1e-9 * expected, "{}", sel.label);
        assert!(v.rminc2s >= v.prop2s);
    }
}

#[test]
fn reference_materials_side_by_side() {
    let mut s = te_demo();
    let red = reduce(&s);
    let rows = calib::material_matrix(&s, &red);
    let g610 = gid(&s, "NIST610");
    let g612 = gid(&s, "NIST612");
    let la = channel_of(&s, "La");
    let row = rows.iter().find(|r| r.channel == la).expect("La row");
    assert_eq!(row.cal_group, g610);
    let c610 = row.cells.iter().find(|c| c.group == g610).unwrap();
    let c612 = row.cells.iter().find(|c| c.group == g612).unwrap();
    assert!((c610.ratio - 1.0).abs() < 0.02, "{}", c610.ratio);
    assert!((c612.ratio - 1.0).abs() < 0.05, "{}", c612.ratio);
    assert_eq!(c610.n, 13);
    assert_eq!(c612.n, 7);
    assert!(row.suggested.is_none(), "two materials: nothing to suggest");
    // a wrong accepted value shows as an offset of that material only
    for m in s.rms.iter_mut().filter(|m| m.name == "NIST612") {
        m.values.get_mut("La").unwrap().value *= 1.2;
    }
    let red = reduce(&s);
    let rows = calib::material_matrix(&s, &red);
    let row = rows.iter().find(|r| r.channel == la).unwrap();
    let c612 = row.cells.iter().find(|c| c.group == g612).unwrap();
    assert!((c612.ratio - 1.0 / 1.2).abs() < 0.05, "{}", c612.ratio);
    // calibrating La with NIST612 moves the unknowns' La by about the factor the
    // table names (about: the fewer NIST612 spots follow the drift less closely)
    s.settings.te.channel_group.insert(s.inputs.channels[la].name.clone(), g612);
    let red2 = reduce(&s);
    let rows2 = calib::material_matrix(&s, &red2);
    let row2 = rows2.iter().find(|r| r.channel == la).unwrap();
    assert_eq!(row2.cal_group, g612);
    let a = gid(&s, "Sample A");
    let mut factors: Vec<f64> = s
        .selections
        .iter()
        .enumerate()
        .filter(|(_, x)| x.group == a && !x.excluded)
        .filter_map(|(i, _)| Some(red2.selections[i].te[la].as_ref()?.ppm / red.selections[i].te[la].as_ref()?.ppm))
        .collect();
    factors.sort_by(f64::total_cmp);
    let median = factors[factors.len() / 2];
    let expected = row.cells.iter().find(|c| c.group == g610).unwrap().ratio / c612.ratio;
    assert!((median / expected - 1.0).abs() < 0.05, "{median} vs {expected}");
}

#[test]
fn a_mislabelled_reference_spot_is_found() {
    let mut s = te_demo();
    let red = reduce(&s);
    let checks = calib::spot_checks(&s, &red);
    assert!(!checks.is_empty());
    assert!(checks.iter().all(|c| !c.unlike), "{:?}", checks.iter().filter(|c| c.unlike).map(|c| (&c.label, c.off)).collect::<Vec<_>>());
    // a NIST 612 spot labelled as NIST 610
    let g610 = gid(&s, "NIST610");
    let g612 = gid(&s, "NIST612");
    let k = s.selections.iter().position(|x| x.group == g612).unwrap();
    s.selections[k].group = g610;
    let label = s.selections[k].label.clone();
    let red = reduce(&s);
    let checks = calib::spot_checks(&s, &red);
    let c = checks.iter().find(|c| c.label == label).unwrap();
    assert!(c.unlike, "{c:?}");
    assert_eq!(c.looks_like.map(|l| l.0), Some(g612), "{c:?}");
    assert_eq!(checks.iter().filter(|c| c.unlike).count(), 1);
    let r = red.selections.iter().find(|r| r.id == s.selections[k].id).unwrap();
    assert!(r.flags.iter().any(|f| f.contains("looks like NIST612")), "{:?}", r.flags);
}

#[test]
fn any_element_over_any_element() {
    let s = te_demo();
    let red = reduce(&s);
    let (la, yb) = (channel_of(&s, "La"), channel_of(&s, "Yb"));
    let ratio = series(&s, &red, SeriesKey::CountRatio(la, yb));
    let n = s.inputs.time.len();
    let a = subtracted(&s, &red, la, 0..n);
    let b = subtracted(&s, &red, yb, 0..n);
    let sample = gid(&s, "Sample A");
    let sel = s.selections.iter().find(|x| x.group == sample).unwrap();
    let range = s.inputs.range(sel.start, sel.end);
    let mut seen = 0;
    for i in range {
        if b[i] > 0.0 {
            assert!((ratio[i] - a[i] / b[i]).abs() <= 1e-12 * ratio[i].abs());
            seen += 1;
        }
    }
    assert!(seen > 10);
    // nothing between the analyses
    let baseline = s.selections.iter().find(|x| s.group_of(x).unwrap().kind == GroupKind::Baseline).unwrap();
    let mid = s.inputs.range(baseline.start, baseline.end).start + 1;
    assert!(ratio[mid].is_nan());
    // contents: La/Yb of the monazite
    let content = series(&s, &red, SeriesKey::ContentRatio(la, yb));
    let r = red.selections.iter().find(|r| r.id == sel.id).unwrap();
    let expected = true_ppm("Sample A", "La").unwrap() / true_ppm("Sample A", "Yb").unwrap();
    let mut v: Vec<f64> = content[r.range.clone()].iter().copied().filter(|x| x.is_finite()).collect();
    v.sort_by(f64::total_cmp);
    let m = v[v.len() / 2];
    assert!((m / expected - 1.0).abs() < 0.1, "{m} vs {expected}");
}

#[test]
fn reference_materials_take_their_accepted_internal_standard() {
    let mut s = te_demo();
    let g612 = gid(&s, "NIST612");
    s.groups.iter_mut().find(|g| g.id == g612).unwrap().is_ppm = Some(1.0);
    let k = s.selections.iter().position(|x| x.group == g612).unwrap();
    s.selections[k].is_ppm = Some(2.0);
    let r = chemchron_laser_core::project::read_reference_is(&mut s, true).unwrap();
    assert_eq!(r.element, "Ce");
    assert!(r.set.iter().any(|(g, v)| g == "NIST612" && *v > 30.0 && *v < 45.0), "{:?}", r.set);
    assert_eq!(r.spots_cleared, 1);
    assert!(s.group(g612).unwrap().is_ppm.is_none());
    let accepted = s.rm_of(g612).unwrap().get("Ce").unwrap().value;
    assert_eq!(s.is_value(&s.selections[k], "Ce"), Some(accepted));
    // the unknowns keep their typed values
    let a = gid(&s, "Sample A");
    assert!(s.group(a).unwrap().is_ppm.is_some());
    // the La contents of NIST612 come back to its accepted value
    let red = reduce(&s);
    let la = channel_of(&s, "La");
    let v = red.selections[k].te[la].as_ref().unwrap().ppm;
    let acc = s.rm_of(g612).unwrap().get("La").unwrap().value;
    assert!((v / acc - 1.0).abs() < 0.2, "{v} vs {acc}");
}

#[test]
fn a_glass_name_without_its_g_finds_the_material() {
    let rms = chemchron_laser_core::refmat::builtin(&Default::default());
    let m = chemchron_laser_core::project::material_for_name(&rms, "BCR2").unwrap();
    assert_eq!(m.name, "BCR-2G");
    assert_eq!(chemchron_laser_core::project::material_for_name(&rms, "612").unwrap().name, "NIST612");
    assert!(chemchron_laser_core::project::material_for_name(&rms, "GA1_1").is_none());
}

#[test]
fn a_group_switches_to_a_value_for_each_spot_and_back() {
    let mut s = te_demo();
    let a = gid(&s, "Sample A");
    let group_value = s.group(a).unwrap().is_ppm.unwrap();
    let red0 = reduce(&s);
    let inherited: std::collections::BTreeMap<u64, Option<f64>> = s.selections.iter().map(|x| (x.id, s.is_value(x, "Ce"))).collect();
    let n_spots = s.selections.iter().filter(|x| x.group == a).count();
    let n = chemchron_laser_core::project::set_each_spot_is(&mut s, a, true, &inherited);
    assert_eq!(n, n_spots);
    assert!(s.selections.iter().filter(|x| x.group == a).all(|x| x.is_ppm == Some(group_value)));
    // the same values, so the same contents
    let red = reduce(&s);
    let la = channel_of(&s, "La");
    for (r, r0) in red.selections.iter().zip(&red0.selections) {
        if let (Some(v), Some(v0)) = (r.te[la].as_ref(), r0.te[la].as_ref()) {
            assert!((v.ppm - v0.ppm).abs() <= 1e-9 * v0.ppm.abs());
        }
    }
    // one spot changed, then back to the group value
    let k = s.selections.iter().position(|x| x.group == a).unwrap();
    s.selections[k].is_ppm = Some(1.0);
    let n = chemchron_laser_core::project::set_each_spot_is(&mut s, a, false, &inherited);
    assert_eq!(n, n_spots);
    assert!(s.selections.iter().filter(|x| x.group == a).all(|x| x.is_ppm.is_none()));
}

#[test]
fn reference_groups_are_recognised_again() {
    let mut s = te_demo();
    // groups as an older version made them from labels like 001_610, 002_610
    let g610 = gid(&s, "NIST610");
    let ids: Vec<usize> = s.selections.iter().enumerate().filter(|(_, x)| x.group == g610).map(|(i, _)| i).collect();
    s.settings.te.channel_group.insert("La139".into(), g610);
    for (k, i) in ids.iter().enumerate().skip(1) {
        let name = format!("{:03}_610", k + 1);
        let id = s.ensure_group(&name, GroupKind::Sample);
        let g = s.groups.iter_mut().find(|g| g.id == id).unwrap();
        g.kind = GroupKind::Sample;
        g.rm = None;
        s.selections[*i].group = id;
    }
    s.groups.iter_mut().find(|g| g.id == g610).unwrap().name = "001_610".into();
    let bcr = s.ensure_group("BCR2", GroupKind::Sample);
    {
        // an older version left "BCR2" a sample group
        let g = s.groups.iter_mut().find(|g| g.id == bcr).unwrap();
        g.kind = GroupKind::Sample;
        g.rm = None;
    }
    let n_groups = s.groups.len();
    let r = chemchron_laser_core::project::recognise_references(&mut s);
    assert!(r.linked.iter().any(|(g, m)| g == "002_610" && m == "NIST610"), "{:?}", r.linked);
    assert!(r.linked.iter().any(|(g, m)| g == "BCR2" && m == "BCR-2G"), "{:?}", r.linked);
    assert_eq!(r.joined.len(), ids.len() - 1, "{:?}", r.joined);
    assert_eq!(s.groups.len(), n_groups - (ids.len() - 1));
    let g = s.groups.iter().find(|g| g.rm.as_deref() == Some("NIST610")).unwrap();
    assert_eq!(g.name, "610");
    assert_eq!(g.id, g610, "the calibration group stays");
    assert_eq!(s.settings.te.primary_group, Some(g610));
    assert!(ids.iter().all(|i| s.selections[*i].group == g610));
    assert_eq!(s.group(bcr).unwrap().kind, GroupKind::ReferenceMaterial);
    // a second run changes nothing
    let r = chemchron_laser_core::project::recognise_references(&mut s);
    assert!(r.linked.is_empty() && r.joined.is_empty());
    assert!(reduce(&s).te.is_some());
}
