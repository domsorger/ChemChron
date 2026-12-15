// SPDX-License-Identifier: GPL-3.0-or-later
//! Oxides used to give internal-standard contents as oxide wt% (as an EPMA
//! measures them): the element share of each oxide by mass.

/// (oxide, element, cations, oxygens)
pub const OXIDES: [(&str, &str, f64, f64); 18] = [
    ("CaO", "Ca", 1.0, 1.0),
    ("P2O5", "P", 2.0, 5.0),
    ("SiO2", "Si", 1.0, 2.0),
    ("Ce2O3", "Ce", 2.0, 3.0),
    ("La2O3", "La", 2.0, 3.0),
    ("Nd2O3", "Nd", 2.0, 3.0),
    ("Y2O3", "Y", 2.0, 3.0),
    ("TiO2", "Ti", 1.0, 2.0),
    ("ZrO2", "Zr", 1.0, 2.0),
    ("ThO2", "Th", 1.0, 2.0),
    ("UO2", "U", 1.0, 2.0),
    ("Al2O3", "Al", 2.0, 3.0),
    ("FeO", "Fe", 1.0, 1.0),
    ("MgO", "Mg", 1.0, 1.0),
    ("MnO", "Mn", 1.0, 1.0),
    ("Na2O", "Na", 2.0, 1.0),
    ("K2O", "K", 2.0, 1.0),
    ("HfO2", "Hf", 1.0, 2.0),
];

fn atomic_mass(element: &str) -> Option<f64> {
    Some(match element {
        "Ca" => 40.078,
        "P" => 30.974,
        "Si" => 28.086,
        "Ce" => 140.116,
        "La" => 138.905,
        "Nd" => 144.242,
        "Y" => 88.906,
        "Ti" => 47.867,
        "Zr" => 91.224,
        "Th" => 232.038,
        "U" => 238.029,
        "Al" => 26.982,
        "Fe" => 55.845,
        "Mg" => 24.305,
        "Mn" => 54.938,
        "Na" => 22.990,
        "K" => 39.098,
        "Hf" => 178.49,
        _ => return None,
    })
}

/// Mass share of the element in its oxide (CaO: 0.7147).
pub fn element_fraction(oxide: &str) -> Option<f64> {
    let (_, el, n, o) = OXIDES.iter().find(|x| x.0 == oxide)?;
    let m = atomic_mass(el)?;
    Some(n * m / (n * m + o * 15.999))
}

/// The usual oxide of an element (Ca: CaO).
pub fn default_oxide(element: &str) -> Option<&'static str> {
    OXIDES.iter().find(|x| x.1 == element).map(|x| x.0)
}

/// Element ppm per 1 wt% of the oxide.
pub fn ppm_per_wt_pct(oxide: &str) -> Option<f64> {
    element_fraction(oxide).map(|f| f * 1e4)
}

/// Oxides of the sum of oxides of a mineral (the usual form in mineral
/// analyses; iron as FeO): (oxide, element, cations, oxygens, atomic mass).
/// Halogens, S and the noble metals are not in it: they are left out of the sum.
pub const SUM_OXIDES: [(&str, &str, f64, f64, f64); 55] = [
    ("Li2O", "Li", 2.0, 1.0, 6.94),
    ("BeO", "Be", 1.0, 1.0, 9.0122),
    ("B2O3", "B", 2.0, 3.0, 10.81),
    ("Na2O", "Na", 2.0, 1.0, 22.990),
    ("MgO", "Mg", 1.0, 1.0, 24.305),
    ("Al2O3", "Al", 2.0, 3.0, 26.982),
    ("SiO2", "Si", 1.0, 2.0, 28.086),
    ("P2O5", "P", 2.0, 5.0, 30.974),
    ("K2O", "K", 2.0, 1.0, 39.098),
    ("CaO", "Ca", 1.0, 1.0, 40.078),
    ("Sc2O3", "Sc", 2.0, 3.0, 44.956),
    ("TiO2", "Ti", 1.0, 2.0, 47.867),
    ("V2O3", "V", 2.0, 3.0, 50.942),
    ("Cr2O3", "Cr", 2.0, 3.0, 51.996),
    ("MnO", "Mn", 1.0, 1.0, 54.938),
    ("FeO", "Fe", 1.0, 1.0, 55.845),
    ("CoO", "Co", 1.0, 1.0, 58.933),
    ("NiO", "Ni", 1.0, 1.0, 58.693),
    ("CuO", "Cu", 1.0, 1.0, 63.546),
    ("ZnO", "Zn", 1.0, 1.0, 65.38),
    ("Ga2O3", "Ga", 2.0, 3.0, 69.723),
    ("GeO2", "Ge", 1.0, 2.0, 72.63),
    ("As2O3", "As", 2.0, 3.0, 74.922),
    ("Rb2O", "Rb", 2.0, 1.0, 85.468),
    ("SrO", "Sr", 1.0, 1.0, 87.62),
    ("Y2O3", "Y", 2.0, 3.0, 88.906),
    ("ZrO2", "Zr", 1.0, 2.0, 91.224),
    ("Nb2O5", "Nb", 2.0, 5.0, 92.906),
    ("MoO3", "Mo", 1.0, 3.0, 95.95),
    ("SnO2", "Sn", 1.0, 2.0, 118.71),
    ("Sb2O3", "Sb", 2.0, 3.0, 121.76),
    ("Cs2O", "Cs", 2.0, 1.0, 132.905),
    ("BaO", "Ba", 1.0, 1.0, 137.327),
    ("La2O3", "La", 2.0, 3.0, 138.905),
    ("Ce2O3", "Ce", 2.0, 3.0, 140.116),
    ("Pr2O3", "Pr", 2.0, 3.0, 140.908),
    ("Nd2O3", "Nd", 2.0, 3.0, 144.242),
    ("Sm2O3", "Sm", 2.0, 3.0, 150.36),
    ("Eu2O3", "Eu", 2.0, 3.0, 151.964),
    ("Gd2O3", "Gd", 2.0, 3.0, 157.25),
    ("Tb2O3", "Tb", 2.0, 3.0, 158.925),
    ("Dy2O3", "Dy", 2.0, 3.0, 162.5),
    ("Ho2O3", "Ho", 2.0, 3.0, 164.930),
    ("Er2O3", "Er", 2.0, 3.0, 167.259),
    ("Tm2O3", "Tm", 2.0, 3.0, 168.934),
    ("Yb2O3", "Yb", 2.0, 3.0, 173.045),
    ("Lu2O3", "Lu", 2.0, 3.0, 174.967),
    ("HfO2", "Hf", 1.0, 2.0, 178.49),
    ("Ta2O5", "Ta", 2.0, 5.0, 180.948),
    ("WO3", "W", 1.0, 3.0, 183.84),
    ("PbO", "Pb", 1.0, 1.0, 207.2),
    ("Bi2O3", "Bi", 2.0, 3.0, 208.980),
    ("ThO2", "Th", 1.0, 2.0, 232.038),
    ("UO2", "U", 1.0, 2.0, 238.029),
    ("Tl2O", "Tl", 2.0, 1.0, 204.38),
];

/// Oxide of an element in the sum of oxides, and its mass per mass of the
/// element (Si: SiO2, 2.139).
pub fn sum_oxide(element: &str) -> Option<(&'static str, f64)> {
    let (oxide, _, n, o, m) = SUM_OXIDES.iter().find(|x| x.1 == element)?;
    Some((oxide, (n * m + o * 15.999) / (n * m)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn sum_oxides_agree_with_the_internal_standard_list() {
        for (oxide, element, _, _) in super::OXIDES {
            let (o, f) = super::sum_oxide(element).unwrap();
            assert_eq!(o, oxide);
            assert!((f * super::element_fraction(oxide).unwrap() - 1.0).abs() < 1e-4, "{oxide}");
        }
        assert!((super::sum_oxide("Si").unwrap().1 - 2.1393).abs() < 1e-3);
    }

    #[test]
    fn oxide_shares() {
        assert!((super::element_fraction("CaO").unwrap() - 0.7147).abs() < 1e-3);
        assert!((super::element_fraction("P2O5").unwrap() - 0.4364).abs() < 1e-3);
        assert_eq!(super::default_oxide("Ce"), Some("Ce2O3"));
    }
}
