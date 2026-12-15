// SPDX-License-Identifier: GPL-3.0-or-later
//! Structural formula (apfu), CSUTPS, ternary end-members, exchange vector and
//! automatic mineral identification.

use crate::constants::*;
use crate::row::*;
use std::collections::BTreeMap;

pub type OxideWt = BTreeMap<String, f64>;
pub type Atoms = BTreeMap<String, f64>;

fn wt(w: &OxideWt, ox: &str) -> f64 {
    w.get(ox).copied().unwrap_or(0.0)
}

fn at(a: &Atoms, key: &str) -> f64 {
    a.get(key).copied().unwrap_or(0.0)
}

fn all_oxides(active: &[String]) -> Vec<String> {
    let mut v: Vec<String> = active.to_vec();
    v.extend(PARENT_OXIDES.iter().map(|s| s.to_string()));
    v
}

pub struct Structural {
    pub atoms: Atoms,
    pub a_site: f64,
    pub b_site: f64,
    pub csutps: f64,
}

pub fn compute_structural_formula(w: &OxideWt, active: &[String], mineral: &str) -> Structural {
    let profile = mineral_profile(mineral);
    let mut atoms = Atoms::new();
    let mut oxygen_sum = 0.0;
    let all = all_oxides(active);
    for ox in &all {
        if !is_structural_oxide(ox, mineral) {
            continue;
        }
        let Some(mm) = oxide_molar_mass(ox) else { continue };
        let moles = wt(w, ox) / mm;
        atoms.insert(af_field(ox), moles * oxide_cations(ox));
        oxygen_sum += moles * oxide_oxygens(ox);
    }
    let factor = if oxygen_sum != 0.0 { profile.oxygen_basis / oxygen_sum } else { 0.0 };
    for v in atoms.values_mut() {
        *v *= factor;
    }
    let (a_site, b_site) = if profile.single_site {
        (atoms.values().sum(), 0.0)
    } else {
        let a: f64 = all
            .iter()
            .filter(|ox| is_a_site(ox) || (QA_ONLY_OXIDES.contains(&ox.as_str()) && is_structural_oxide(ox, mineral)))
            .map(|ox| at(&atoms, &af_field(ox)))
            .sum();
        let b: f64 = all.iter().filter(|ox| is_b_site(ox)).map(|ox| at(&atoms, &af_field(ox))).sum();
        (a, b)
    };
    let csutps = if csutps_mineral(mineral) {
        let den = at(&atoms, "Th_af") + at(&atoms, "U_af") + at(&atoms, "Pb_af") + at(&atoms, "S_af");
        if den > 0.0 {
            (at(&atoms, "Ca_af") + at(&atoms, "Si_af")) / den
        } else {
            f64::NAN
        }
    } else {
        f64::NAN
    };
    Structural { atoms, a_site, b_site, csutps }
}

pub const TERNARY_FIELDS: [&str; 5] = ["X_huttonite", "X_cheralite", "X_monazite", "X_LREE", "X_HREE"];
pub const EXCHANGE_FIELDS: [&str; 2] = ["ThUSi_af", "REEYP_af"];

pub fn ternary_endmembers(atoms: &Atoms, a_site: f64, mineral: &str) -> Vec<(&'static str, f64)> {
    if !csutps_mineral(mineral) || a_site <= 0.0 {
        return TERNARY_FIELDS.iter().map(|f| (*f, f64::NAN)).collect();
    }
    let ca = at(atoms, "Ca_af");
    let thupb = at(atoms, "Th_af") + at(atoms, "U_af") + at(atoms, "Pb_af");
    let y = at(atoms, "Y_af");
    let lree: f64 = REE_LREE_OXIDES.iter().map(|o| at(atoms, &af_field(o))).sum();
    let hree: f64 = REE_HREE_OXIDES.iter().map(|o| at(atoms, &af_field(o))).sum();
    let paired = ca.min(thupb);
    let hutt = thupb - paired;
    let excess_ca = ca - paired;
    vec![
        ("X_huttonite", hutt / a_site),
        ("X_cheralite", 2.0 * paired / a_site),
        ("X_monazite", (lree + hree + y + excess_ca) / a_site),
        ("X_LREE", lree / a_site),
        ("X_HREE", (hree + y) / a_site),
    ]
}

pub fn exchange_vector(atoms: &Atoms, mineral: &str) -> Vec<(&'static str, f64)> {
    if !csutps_mineral(mineral) {
        return EXCHANGE_FIELDS.iter().map(|f| (*f, f64::NAN)).collect();
    }
    let thusi = at(atoms, "Th_af") + at(atoms, "U_af") + at(atoms, "Si_af");
    let ree: f64 = FULL_REE_OXIDES.iter().map(|o| at(atoms, &af_field(o))).sum();
    vec![("ThUSi_af", thusi), ("REEYP_af", ree + at(atoms, "Y_af") + at(atoms, "P_af"))]
}

/// A value with three decimals.
fn f3(v: f64) -> String {
    format!("{v:.3}")
}

pub fn mineral_formula_string(atoms: &Atoms, active: &[String], mineral: &str) -> String {
    let profile = mineral_profile(mineral);
    let selected: Vec<String> = all_oxides(active);
    let has = |o: &str| selected.iter().any(|s| s == o);
    let mut parts = String::new();
    let mut order: Vec<&str> = profile.structural_qa_oxides.iter().copied().filter(|o| has(o)).collect();
    order.extend(formula_order());
    for ox in order {
        if !has(ox) {
            continue;
        }
        let v = at(atoms, &af_field(ox));
        if v >= MINERAL_FORMULA_MIN_APFU_DISPLAY {
            parts.push_str(element_symbol(ox));
            parts.push_str(&f3(v));
        }
    }
    format!("({parts}){}", profile.formula_suffix)
}

/// Garnet formula on 12 oxygens, all Fe as Fe2+: X site, Y site, Si.
pub fn garnet_formula_string(atoms: &Atoms) -> String {
    let a = |e: &str| at(atoms, &format!("{e}_af"));
    let part = |els: &[&str]| -> String {
        els.iter().filter(|e| a(e) >= MINERAL_FORMULA_MIN_APFU_DISPLAY).map(|e| format!("{e}{}", f3(a(e)))).collect::<String>()
    };
    format!("({})({})Si{}O12", part(&["Fe", "Mg", "Mn", "Ca", "Na"]), part(&["Al", "Cr", "Ti"]), f3(a("Si")))
}

pub fn identify_mineral(w: &OxideWt, t: &MineralIdThresholds) -> &'static str {
    let p2o5 = wt(w, "P2O5");
    let sio2 = wt(w, "SiO2");
    let tho2 = wt(w, "ThO2");
    let uo2 = wt(w, "UO2");
    if p2o5 >= t.phosphate_p2o5_min && sio2 < t.phosphate_sio2_max {
        let lree: f64 = REE_LREE_OXIDES.iter().map(|o| wt(w, o)).sum();
        let hree_y: f64 = REE_HREE_OXIDES.iter().map(|o| wt(w, o)).sum::<f64>() + wt(w, "Y2O3");
        return if hree_y > lree { "Xenotime" } else { "Monazite" };
    }
    if sio2 >= t.thorite_sio2_min && tho2 >= t.thorite_tho2_min && p2o5 < t.thorite_p2o5_max {
        return "Thorite";
    }
    if tho2 + uo2 >= t.oxide_thpu_min && p2o5 < t.oxide_p2o5_max && sio2 < t.oxide_sio2_max {
        return if tho2 >= uo2 { "Thorianite" } else { "Uraninite" };
    }
    // silicates analysed for their composition (no Th, U, Pb needed)
    let fmmc = wt(w, "FeO") + wt(w, "MgO") + wt(w, "MnO") + wt(w, "CaO");
    if (t.garnet_sio2_min..=t.garnet_sio2_max).contains(&sio2)
        && (t.garnet_al2o3_min..=t.garnet_al2o3_max).contains(&wt(w, "Al2O3"))
        && fmmc >= t.garnet_fmmc_min
    {
        return "Garnet";
    }
    if sio2 >= t.melt_sio2_min
        && (t.melt_al2o3_min..=t.melt_al2o3_max).contains(&wt(w, "Al2O3"))
        && wt(w, "Na2O") + wt(w, "K2O") >= t.melt_alkali_min
        && p2o5 < 5.0
    {
        return "Melt";
    }
    UNCLASSIFIED
}

pub fn oxide_wt_from_processed(row: &Row, active: &[String]) -> OxideWt {
    all_oxides(active).into_iter().map(|o| {
        let v = num(row, &format!("{o}_wt%")).unwrap_or(0.0);
        (o, v)
    }).collect()
}

/// Garnet quantities: end-members (all Fe as Fe2+, or with Fe3+ from charge
/// balance on 8 cations and 12 O after Droop 1987, as set), XMg, Fe3+ and the
/// cation sum as a check.
pub const GARNET_FIELDS: [&str; 9] = ["X_alm", "X_prp", "X_grs", "X_sps", "X_adr", "X_uv", "XMg_grt", "Fe3_apfu", "Grt_cations_12O"];

/// Melt (glass) quantities: H2O by difference, A/CNK, A/NK, Mg# and the norm
/// of the felsic minerals.
pub const MELT_FIELDS: [&str; 9] = ["H2O_by_diff", "ASI", "A_NK", "Mg_number", "Norm_Qz", "Norm_Or", "Norm_Ab", "Norm_An", "Norm_C"];
/// Oxides of a melt used for its quantities.
pub const MELT_OXIDES: [&str; 10] = ["SiO2", "TiO2", "Al2O3", "FeO", "MnO", "MgO", "CaO", "Na2O", "K2O", "P2O5"];

/// Fields of earlier versions, removed when a row is calculated again.
const OLD_FIELDS: [&str; 12] = ["X_alm_Fe3", "X_prp_Fe3", "X_grs_Fe3", "X_sps_Fe3", "XMg_grt_Fe3", "Grt_formula_Fe3", "Fe2_apfu", "Na2O_K2O", "K2O_Na2O", "Norm_Hy", "Norm_Il", "Grt_formula"];

fn garnet_fields(row: &mut Row, atoms: &Atoms, dp: &DecimalPlaces, fe3_on: bool) -> String {
    let a = |e: &str| at(atoms, &format!("{e}_af"));
    let (fe, mg, mn, ca, al, cr, ti, si) = (a("Fe"), a("Mg"), a("Mn"), a("Ca"), a("Al"), a("Cr"), a("Ti"), a("Si"));
    let put = |row: &mut Row, k: &str, v: f64, d: usize| set(row, k, if v.is_finite() { jround(v, d) } else { serde_json::Value::Null });
    // cations on 12 O with all Fe2+; more than 8 means some Fe is Fe3+
    let total: f64 = atoms.values().sum();
    put(row, "Grt_cations_12O", total, dp.apfu);
    let f = if total > 0.0 { 8.0 / total } else { f64::NAN };
    let fe3_cb = if total > 0.0 { (2.0 * 12.0 * (1.0 - 8.0 / total)).clamp(0.0, fe * f) } else { 0.0 };
    put(row, "Fe3_apfu", fe3_cb, dp.apfu);
    // the cations used: on 8 cations with Fe3+, or on 12 O with all Fe2+
    let (k, fe3) = if fe3_on && total > 0.0 { (f, fe3_cb) } else { (1.0, 0.0) };
    let (fe2, mg, mn, ca, cr) = (fe * k - fe3, mg * k, mn * k, ca * k, cr * k);
    let x = fe2 + mg + mn + ca;
    if x > 0.0 {
        // Ca3Fe3+2 (andradite) and Ca3Cr2 (uvarovite) per formula unit, the rest of Ca grossular
        let n = x / 3.0;
        let (adr, uv) = (fe3 / 2.0, cr / 2.0);
        put(row, "X_alm", fe2 / 3.0 / n, dp.csutps);
        put(row, "X_prp", mg / 3.0 / n, dp.csutps);
        put(row, "X_sps", mn / 3.0 / n, dp.csutps);
        put(row, "X_grs", (ca / 3.0 - adr - uv) / n, dp.csutps);
        put(row, "X_adr", adr / n, dp.csutps);
        put(row, "X_uv", uv / n, dp.csutps);
    }
    put(row, "XMg_grt", mg / (mg + fe2), dp.csutps);
    let y = |v: f64| format!("{v:.3}");
    if fe3_on {
        format!("(Fe2+{}Mg{}Mn{}Ca{})(Al{}Fe3+{}Cr{}Ti{})Si{}O12", y(fe2), y(mg), y(mn), y(ca), y(al * k), y(fe3), y(cr), y(ti * k), y(si * k))
    } else {
        garnet_formula_string(atoms)
    }
}

/// Molar masses of the norm minerals (g/mol).
const M_OR: f64 = 278.33;
const M_AB: f64 = 262.22;
const M_AN: f64 = 278.21;
const M_EN: f64 = 100.39;
const M_FS: f64 = 131.93;
const M_IL: f64 = 151.71;

/// Anhydrous oxides, H₂O by difference, ASI (molar Al₂O₃/(CaO + Na₂O + K₂O),
/// CaO corrected for apatite), A/NK, Mg#, alkalis and a CIPW-type norm of the
/// felsic minerals (quartz, orthoclase, albite, anorthite, corundum,
/// hypersthene, ilmenite; wt%, apatite taken off first).
pub fn melt_fields(row: &mut Row, w: &OxideWt, _dp: &DecimalPlaces) {
    let g = |o: &str| wt(w, o);
    let total: f64 = w.iter().filter(|(o, _)| oxide_molar_mass(o).is_some()).map(|(_, v)| *v).sum::<f64>() - 0.4211 * g("F") - 0.2256 * g("Cl");
    let put = |row: &mut Row, k: &str, v: f64, d: usize| set(row, k, if v.is_finite() { jround(v, d) } else { serde_json::Value::Null });
    put(row, "H2O_by_diff", 100.0 - total, 2);
    let m = |o: &str| g(o) / oxide_molar_mass(o).unwrap_or(f64::NAN);
    let (si, ti, al, fe, mn, mg, ca, na, k, p) = (m("SiO2"), m("TiO2"), m("Al2O3"), m("FeO"), m("MnO"), m("MgO"), m("CaO"), m("Na2O"), m("K2O"), m("P2O5"));
    // indices and norm need both alkalis measured (an export without Na2O has none)
    if !(w.contains_key("Na2O") && w.contains_key("K2O")) {
        return;
    }
    let ca_free = (ca - 10.0 / 3.0 * p).max(0.0);
    put(row, "ASI", al / (ca_free + na + k), 3);
    put(row, "A_NK", al / (na + k), 3);
    put(row, "Mg_number", 100.0 * mg / (mg + fe + mn), 1);
    // norm (moles), in the CIPW order for felsic rocks
    let mut si_left = si;
    let mut al_left = al;
    let il = ti.min(fe);
    let fe_left = fe + mn - il;
    let or = k; // K2O·Al2O3·6SiO2 gives 2 KAlSi3O8
    al_left -= or;
    si_left -= 6.0 * or;
    let ab = na.min(al_left.max(0.0));
    al_left -= ab;
    si_left -= 6.0 * ab;
    let an = ca_free.min(al_left.max(0.0));
    al_left -= an;
    si_left -= 2.0 * an;
    let c = al_left.max(0.0);
    let hy_mg = mg;
    let hy_fe = fe_left.max(0.0);
    si_left -= hy_mg + hy_fe;
    let qz = si_left;
    let norm = [
        ("Norm_Qz", qz * 60.0843),
        ("Norm_Or", 2.0 * or * M_OR),
        ("Norm_Ab", 2.0 * ab * M_AB),
        ("Norm_An", an * M_AN),
        ("Norm_C", c * 101.9613),
        ("Norm_Hy", hy_mg * M_EN + hy_fe * M_FS),
        ("Norm_Il", il * M_IL),
    ];
    let sum: f64 = norm.iter().map(|x| x.1.max(0.0)).sum();
    // hypersthene and ilmenite count in the total but are not shown
    for (key, v) in norm.iter().filter(|x| MELT_FIELDS.contains(&x.0)) {
        put(row, key, if sum > 0.0 { 100.0 * v / sum } else { f64::NAN }, 2);
    }
}

/// Writes the mineral-dependent fields of a processed row for `mineral`.
pub fn write_mineral_fields(row: &mut Row, w: &OxideWt, active: &[String], mineral: &str, dp: &DecimalPlaces, garnet_fe3: bool) {
    for k in GARNET_FIELDS.iter().chain(MELT_FIELDS.iter()).chain(OLD_FIELDS.iter()) {
        row.remove(*k);
    }
    for o in MELT_OXIDES {
        row.remove(&format!("{o}_anh"));
    }
    if mineral == "Glass" {
        // a reference glass (NIST 61x, BCR-2G …): composition only, no formula
        set(row, "Mineral", jstr(mineral));
        set(row, "Mineral_Formula", jstr(""));
        for ox in all_oxides(active) {
            row.remove(&af_field(&ox));
        }
        return;
    }
    if mineral == "Melt" {
        // a glass has no structural formula
        set(row, "Mineral", jstr(mineral));
        set(row, "Mineral_Formula", jstr(""));
        melt_fields(row, w, dp);
        for ox in all_oxides(active) {
            row.remove(&af_field(&ox));
        }
        return;
    }
    let s = compute_structural_formula(w, active, mineral);
    set(row, "Mineral", jstr(mineral));
    if mineral == "Garnet" {
        let formula = garnet_fields(row, &s.atoms, dp, garnet_fe3);
        set(row, "Mineral_Formula", jstr(formula));
    } else {
        set(row, "Mineral_Formula", jstr(mineral_formula_string(&s.atoms, active, mineral)));
    }
    set(row, "CSUTPS", jround(s.csutps, dp.csutps));
    for (f, v) in ternary_endmembers(&s.atoms, s.a_site, mineral) {
        set(row, f, jround(v, dp.csutps));
    }
    for (f, v) in exchange_vector(&s.atoms, mineral) {
        set(row, f, jround(v, dp.apfu));
    }
    set(row, "A_site_sum", jnum(s.a_site));
    set(row, "B_site_sum", jnum(s.b_site));
    for ox in all_oxides(active) {
        if !is_structural_oxide(&ox, mineral) {
            row.remove(&af_field(&ox));
            continue;
        }
        set(row, &af_field(&ox), jnum(at(&s.atoms, &af_field(&ox))));
    }
}

/// After a manual mineral change: recompute only the mineral-dependent fields.
pub fn recompute_mineral_formula_for_row(row: &mut Row, active: &[String], mineral: &str, dp: &DecimalPlaces, garnet_fe3: bool) {
    let w = oxide_wt_from_processed(row, active);
    write_mineral_fields(row, &w, active, mineral, dp, garnet_fe3);
}
