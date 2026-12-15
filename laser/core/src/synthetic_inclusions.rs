// SPDX-License-Identifier: GPL-3.0-or-later
//! A simulated trace-element session with inclusions of known composition:
//! granitic melt inclusions (glassy and polyphase) and a zircon inclusion in
//! garnet, melt inclusions in monazite. The calibration glasses SYN-G1 and
//! SYN-G2 are fictitious and exist only in this demo. Compositions, zoning and
//! sensitivities are invented but of realistic size.

use crate::autosel::{from_log, AutoOptions};
use crate::model::*;
use crate::refmat::{self, ReferenceMaterial, RmValue};
use crate::synthetic::{Rng, DWELL_S, EPOCH, SWEEP_S};

/// Channels of the inclusion demo (element, mass).
pub const CHANNELS: [(&str, u32); 26] = [
    ("Na", 23), ("Mg", 24), ("Al", 27), ("Si", 29), ("P", 31), ("K", 39), ("Ca", 43), ("Mn", 55), ("Fe", 57),
    ("Rb", 85), ("Sr", 88), ("Y", 89), ("Zr", 90), ("Cs", 133), ("Ba", 137), ("La", 139), ("Ce", 140),
    ("Nd", 146), ("Sm", 147), ("Gd", 157), ("Dy", 163), ("Yb", 172), ("Lu", 175), ("Hf", 178), ("Th", 232), ("U", 238),
];

pub const PRIMARY: &str = "SYN-G1";
pub const SECONDARY: &str = "SYN-G2";
pub const GARNET: &str = "DEMO-GRT";
pub const MONAZITE: &str = "DEMO-MNZ";

/// Contents (µg/g) of a material of the demo, by element.
fn table(rows: &[(&str, f64)], e: &str) -> f64 {
    rows.iter().find(|r| r.0 == e).map_or(0.0, |r| r.1)
}

const G1: [(&str, f64); 26] = [
    ("Na", 99000.0), ("Mg", 465.0), ("Al", 10300.0), ("Si", 327000.0), ("P", 413.0), ("K", 486.0), ("Ca", 81500.0),
    ("Mn", 444.0), ("Fe", 458.0), ("Rb", 426.0), ("Sr", 515.0), ("Y", 462.0), ("Zr", 448.0), ("Cs", 361.0),
    ("Ba", 453.0), ("La", 440.0), ("Ce", 453.0), ("Nd", 430.0), ("Sm", 453.0), ("Gd", 449.0), ("Dy", 437.0),
    ("Yb", 450.0), ("Lu", 439.0), ("Hf", 435.0), ("Th", 457.0), ("U", 461.0),
];
const G2: [(&str, f64); 26] = [
    ("Na", 104000.0), ("Mg", 77.0), ("Al", 11200.0), ("Si", 337000.0), ("P", 47.0), ("K", 66.0), ("Ca", 85000.0),
    ("Mn", 38.0), ("Fe", 51.0), ("Rb", 31.0), ("Sr", 78.0), ("Y", 38.0), ("Zr", 38.0), ("Cs", 42.0),
    ("Ba", 39.0), ("La", 36.0), ("Ce", 38.0), ("Nd", 36.0), ("Sm", 38.0), ("Gd", 37.0), ("Dy", 36.0),
    ("Yb", 39.0), ("Lu", 37.0), ("Hf", 37.0), ("Th", 38.0), ("U", 37.0),
];
/// Almandine-rich garnet (Si 17.3 wt% as from its EPMA analysis).
pub const GARNET_HOST: [(&str, f64); 26] = [
    ("Na", 60.0), ("Mg", 27100.0), ("Al", 111000.0), ("Si", 173000.0), ("P", 90.0), ("K", 0.5), ("Ca", 14300.0),
    ("Mn", 11600.0), ("Fe", 264000.0), ("Rb", 0.05), ("Sr", 0.3), ("Y", 250.0), ("Zr", 5.0), ("Cs", 0.01),
    ("Ba", 0.1), ("La", 0.02), ("Ce", 0.15), ("Nd", 0.6), ("Sm", 1.5), ("Gd", 6.0), ("Dy", 20.0),
    ("Yb", 30.0), ("Lu", 5.0), ("Hf", 0.1), ("Th", 0.02), ("U", 0.15),
];
pub const MONAZITE_HOST: [(&str, f64); 26] = [
    ("Na", 0.0), ("Mg", 0.0), ("Al", 0.0), ("Si", 4670.0), ("P", 127000.0), ("K", 0.0), ("Ca", 7150.0),
    ("Mn", 10.0), ("Fe", 50.0), ("Rb", 0.0), ("Sr", 20.0), ("Y", 15000.0), ("Zr", 2.0), ("Cs", 0.0),
    ("Ba", 1.0), ("La", 120000.0), ("Ce", 240000.0), ("Nd", 100000.0), ("Sm", 18000.0), ("Gd", 12000.0),
    ("Dy", 4000.0), ("Yb", 600.0), ("Lu", 70.0), ("Hf", 0.1), ("Th", 60000.0), ("U", 4000.0),
];
/// Granitic melt (anhydrous oxides 98.6 wt%; H₂O by difference).
pub const MELT: [(&str, f64); 26] = [
    ("Na", 25970.0), ("Mg", 2410.0), ("Al", 77060.0), ("Si", 340300.0), ("P", 350.0), ("K", 40090.0), ("Ca", 4360.0),
    ("Mn", 155.0), ("Fe", 12440.0), ("Rb", 233.0), ("Sr", 66.0), ("Y", 18.0), ("Zr", 60.0), ("Cs", 11.0),
    ("Ba", 175.0), ("La", 25.0), ("Ce", 55.0), ("Nd", 25.0), ("Sm", 5.0), ("Gd", 4.0), ("Dy", 3.5),
    ("Yb", 1.6), ("Lu", 0.25), ("Hf", 1.8), ("Th", 15.0), ("U", 6.0),
];
pub const ZIRCON: [(&str, f64); 26] = [
    ("Na", 0.0), ("Mg", 0.0), ("Al", 0.0), ("Si", 152000.0), ("P", 300.0), ("K", 0.0), ("Ca", 0.0),
    ("Mn", 0.0), ("Fe", 0.0), ("Rb", 0.0), ("Sr", 0.0), ("Y", 1500.0), ("Zr", 480000.0), ("Cs", 0.0),
    ("Ba", 0.0), ("La", 0.0), ("Ce", 2.0), ("Nd", 0.5), ("Sm", 1.5), ("Gd", 15.0), ("Dy", 60.0),
    ("Yb", 300.0), ("Lu", 50.0), ("Hf", 14000.0), ("Th", 150.0), ("U", 900.0),
];

/// The phases of a crystallised melt inclusion: modal share and a factor on the
/// melt contents for each element, so that the mass-weighted mean is the melt.
fn phases() -> Vec<(f64, Vec<f64>)> {
    // quartz, plagioclase, K-feldspar, mica (biotite + muscovite), per element of CHANNELS
    let f = |pairs: &[(&str, f64)], default: f64| -> Vec<f64> {
        CHANNELS.iter().map(|(e, _)| pairs.iter().find(|p| p.0 == *e).map_or(default, |p| p.1)).collect()
    };
    let qz = f(&[("Si", 1.37), ("Al", 0.0), ("Na", 0.0), ("K", 0.0), ("Ca", 0.0), ("Fe", 0.0), ("Mg", 0.0), ("Mn", 0.0), ("Rb", 0.0), ("Sr", 0.0), ("Ba", 0.0), ("Cs", 0.0)], 1.0);
    let pl = f(&[("Si", 0.91), ("Al", 1.46), ("Na", 2.97), ("K", 0.05), ("Ca", 3.44), ("Fe", 0.0), ("Mg", 0.0), ("Mn", 0.0), ("Rb", 0.02), ("Sr", 2.27), ("Ba", 0.34), ("Cs", 0.0)], 1.0);
    let kf = f(&[("Si", 0.89), ("Al", 1.28), ("Na", 0.54), ("K", 3.0), ("Ca", 0.0), ("Fe", 0.0), ("Mg", 0.0), ("Mn", 0.0), ("Rb", 1.72), ("Sr", 1.52), ("Ba", 2.86), ("Cs", 0.45)], 1.0);
    let modes = [0.33, 0.29, 0.22, 0.16];
    // mica takes the rest, so each element's weighted mean is exactly 1
    let mi: Vec<f64> = (0..CHANNELS.len())
        .map(|j| ((1.0 - modes[0] * qz[j] - modes[1] * pl[j] - modes[2] * kf[j]) / modes[3]).max(0.0))
        .collect();
    vec![(modes[0], qz), (modes[1], pl), (modes[2], kf), (modes[3], mi)]
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Content {
    Glass(&'static str),
    Garnet,
    Monazite,
}

/// One planned spot.
struct Spot {
    label: String,
    host: Content,
    /// What is in it: none, glassy melt, polyphase melt, zircon.
    inclusion: Option<InclusionKind>,
    zircon: bool,
    /// Largest share of the inclusion in the ablated material.
    x_peak: f64,
    /// The garnet around the inclusion is richer in Y and HREE by this factor.
    zoning: f64,
    /// A small zircon crystal trapped with the melt (the accessory warning).
    trapped: bool,
    /// Garnet of the profile: factor on Y and the HREE (core-rim zoning) over the whole spot.
    hree: f64,
}

/// Seconds after laser-on: host interval and inclusion interval.
pub const HOST_WINDOW: (f64, f64) = (2.0, 7.0);
pub const INCLUSION_WINDOW: (f64, f64) = (7.5, 15.0);
const INCLUSION_CENTRE: f64 = 11.0;

fn plan() -> Vec<Spot> {
    let mut v = Vec::new();
    let mut n: std::collections::BTreeMap<&str, usize> = Default::default();
    let mut next = |name: &'static str| {
        let c = n.entry(name).or_insert(0);
        *c += 1;
        format!("{name}_{c}")
    };
    let spot = |label: String, host: Content, inclusion: Option<InclusionKind>, zircon: bool, x_peak: f64, zoning: f64| Spot { label, host, inclusion, zircon, x_peak, zoning, trapped: false, hree: 1.0 };
    for _ in 0..2 {
        v.push(spot(next(PRIMARY), Content::Glass(PRIMARY), None, false, 0.0, 1.0));
    }
    v.push(spot(next(SECONDARY), Content::Glass(SECONDARY), None, false, 0.0, 1.0));
    let garnet: [(Option<InclusionKind>, bool, f64, f64); 8] = [
        (None, false, 0.0, 1.0),
        (Some(InclusionKind::Glassy), false, 0.45, 1.0),
        (Some(InclusionKind::Glassy), false, 0.7, 1.0),
        (Some(InclusionKind::Glassy), false, 0.6, 1.2),
        (Some(InclusionKind::Polyphase), false, 0.45, 1.0),
        (Some(InclusionKind::Polyphase), false, 0.5, 1.0),
        (Some(InclusionKind::Polyphase), false, 0.4, 1.0),
        (Some(InclusionKind::Mineral), true, 0.06, 1.0),
    ];
    for (k, (kind, zircon, x, z)) in garnet.iter().enumerate() {
        let mut sp = spot(next(GARNET), Content::Garnet, *kind, *zircon, *x, *z);
        // the second glassy inclusion has trapped a tiny zircon
        sp.trapped = k == 2;
        v.push(sp);
        if k == 3 {
            v.push(spot(next(PRIMARY), Content::Glass(PRIMARY), None, false, 0.0, 1.0));
            v.push(spot(next(SECONDARY), Content::Glass(SECONDARY), None, false, 0.0, 1.0));
        }
    }
    v.push(spot(next(PRIMARY), Content::Glass(PRIMARY), None, false, 0.0, 1.0));
    for (kind, x) in [(None, 0.0), (Some(InclusionKind::Glassy), 0.5), (Some(InclusionKind::Glassy), 0.6), (Some(InclusionKind::Polyphase), 0.5)] {
        v.push(spot(next(MONAZITE), Content::Monazite, kind, false, x, 1.0));
    }
    for _ in 0..2 {
        v.push(spot(next(PRIMARY), Content::Glass(PRIMARY), None, false, 0.0, 1.0));
    }
    v.push(spot(next(SECONDARY), Content::Glass(SECONDARY), None, false, 0.0, 1.0));
    // laser spots along the EPMA garnet profile, labelled like its points: Y and the HREE high in the core
    for line in (1..=41).step_by(5) {
        let u = (line as f64 - 21.0) / 20.0;
        let mut sp = spot(format!("{GARNET}_profile Line {line:03}"), Content::Garnet, None, false, 0.0, 1.0);
        sp.hree = 0.6 + 2.4 * (1.0 - u * u);
        v.push(sp);
    }
    v.push(spot(next(PRIMARY), Content::Glass(PRIMARY), None, false, 0.0, 1.0));
    v.push(spot(next(SECONDARY), Content::Glass(SECONDARY), None, false, 0.0, 1.0));
    v
}

fn sensitivity(mass: u32) -> f64 {
    900.0 * (0.45 + 0.55 * (mass as f64 / 100.0).min(1.6))
}

/// Keeps major elements in a realistic count range (same in every material).
fn abundance(e: &str) -> f64 {
    match e {
        "Si" | "Al" | "Na" | "Fe" | "Mg" | "K" | "Ca" => 0.01,
        "P" => 0.02,
        "Ce" | "La" | "Nd" => 0.05,
        "Mn" | "Sm" | "Gd" | "Y" | "Th" => 0.1,
        _ => 0.3,
    }
}

fn background(e: &str) -> f64 {
    match e {
        "K" => 2000.0,
        "Si" => 8000.0,
        "Na" => 3000.0,
        "Ca" => 2500.0,
        "Fe" => 1500.0,
        "P" => 900.0,
        "Al" => 300.0,
        "Mg" => 50.0,
        _ => 6.0,
    }
}

/// The demo glasses as reference materials (simulation values).
pub fn glasses() -> Vec<ReferenceMaterial> {
    let make = |name: &str, rows: &[(&str, f64)]| ReferenceMaterial {
        name: name.to_string(),
        aliases: Vec::new(),
        matrix: "Glass".to_string(),
        source: "Fictitious glass of the simulated inclusion demo; values are the simulation's truth.".to_string(),
        confirmed: true,
        values: rows.iter().map(|(k, v)| (k.to_string(), RmValue { value: *v, unc2s: 0.0, unit: None })).collect(),
    };
    vec![make(PRIMARY, &G1), make(SECONDARY, &G2)]
}

/// The true composition of the inclusion of a demo spot (µg/g), by element.
pub fn true_inclusion(zircon: bool) -> &'static [(&'static str, f64); 26] {
    if zircon {
        &ZIRCON
    } else {
        &MELT
    }
}

fn inputs(seed: u64) -> (Inputs, Vec<Spot>) {
    let mut rng = Rng::new(seed);
    let spots = plan();
    let n_sweeps = 170usize;
    let (pre_on, burn) = (18.0, 22.0);
    let mut time = Vec::new();
    let mut columns: Vec<Vec<f64>> = vec![Vec::new(); CHANNELS.len()];
    let mut laser = Vec::new();
    let mut clock = 0.0;
    let session_len = spots.len() as f64 * (n_sweeps as f64 * SWEEP_S + 8.0);
    let ph = phases();
    for spot in &spots {
        let spot_start = clock;
        let on = spot_start + pre_on;
        let off = on + burn;
        laser.push(LaserSpot {
            label: spot.label.clone(),
            on: EPOCH + on,
            off: EPOCH + off,
            x: 1000.0 + rng.unit() * 8000.0,
            y: 1000.0 + rng.unit() * 8000.0,
            spot_size: 25.0,
            rep_rate: 5.0,
            fluence: 3.0,
        });
        let beam_scale = 0.8 + 0.4 * rng.unit();
        // each crystal of a polyphase inclusion at its own depth
        let mut centres = [9.2, 10.4, 11.6, 12.8];
        for i in (1..centres.len()).rev() {
            let j = (rng.unit() * (i + 1) as f64) as usize;
            centres.swap(i, j.min(i));
        }
        for k in 0..n_sweeps {
            let t = spot_start + k as f64 * SWEEP_S;
            let tau = t - on;
            let phase = t / session_len;
            let sens = 1.0 + 0.15 * (phase * 4.0).sin() - 0.1 * phase;
            let beam = if t >= on && t < off {
                beam_scale * (-tau / 45.0).exp() * (1.0 - (-tau / 0.6).exp())
            } else if t >= off {
                beam_scale * 0.5 * (-(t - off) / 1.2).exp()
            } else {
                0.0
            };
            // share of the inclusion in this sweep, and per element its local factor
            let gauss = |c: f64, w: f64| (-0.5 * ((tau - c) / w).powi(2)).exp();
            let (x, factor): (f64, Vec<f64>) = match spot.inclusion {
                None => (0.0, vec![1.0; CHANNELS.len()]),
                Some(InclusionKind::Polyphase) => {
                    let w: Vec<f64> = (0..4).map(|p| ph[p].0 * gauss(centres[p], 0.55)).collect();
                    let tot: f64 = w.iter().sum();
                    let norm: f64 = (0..4).map(|p| ph[p].0).sum::<f64>();
                    let x = (spot.x_peak * tot / (norm * 0.62)).min(0.95);
                    let f = (0..CHANNELS.len()).map(|j| if tot > 0.0 { (0..4).map(|p| w[p] * ph[p].1[j]).sum::<f64>() / tot } else { 1.0 }).collect();
                    (x, f)
                }
                Some(_) => (spot.x_peak * gauss(INCLUSION_CENTRE, 1.3), vec![1.0; CHANNELS.len()]),
            };
            for (j, (e, m)) in CHANNELS.iter().enumerate() {
                let content = match spot.host {
                    Content::Glass(name) => table(if name == PRIMARY { &G1 } else { &G2 }, e),
                    Content::Garnet | Content::Monazite => {
                        let host = if spot.host == Content::Garnet { table(&GARNET_HOST, e) } else { table(&MONAZITE_HOST, e) };
                        // zoning: the garnet around the inclusion differs from the host interval before it
                        let around = ((tau - HOST_WINDOW.1) / 1.0).clamp(0.0, 1.0);
                        let local = if matches!(*e, "Y" | "Gd" | "Dy" | "Yb" | "Lu") { host * spot.hree * (1.0 + (spot.zoning - 1.0) * around) } else { host };
                        let mut incl = table(true_inclusion(spot.zircon), e) * factor[j];
                        if spot.trapped && (tau - 11.4).abs() < 0.5 {
                            incl += 0.004 * table(&ZIRCON, e);
                        }
                        (1.0 - x) * local + x * incl
                    }
                };
                let cps = content * abundance(e) * sensitivity(*m) * sens * beam + background(e);
                let counts = rng.poisson(cps * DWELL_S);
                columns[j].push(counts / DWELL_S);
            }
            time.push(t);
        }
        clock = spot_start + n_sweeps as f64 * SWEEP_S + 8.0;
    }
    let channels = CHANNELS
        .iter()
        .zip(columns)
        .map(|((e, m), values)| {
            let name = format!("{e}{m}");
            InputChannel { isotope: parse_isotope(&name), name, values }
        })
        .collect();
    (Inputs { epoch_unix: EPOCH, time, channels, laser, warnings: Vec::new() }, spots)
}

/// The inclusion demo's laser data only (to rebuild a saved demo session).
pub fn demo_inputs(seed: u64) -> Inputs {
    inputs(seed).0
}

/// The preset host subtraction of a demo inclusion.
fn setup_for(spot: &Spot, host_id: u64, on: f64) -> InclusionSetup {
    let host = vec![(on + HOST_WINDOW.0, on + HOST_WINDOW.1)];
    let kind = spot.inclusion.unwrap_or_default();
    let cc = |channel: &str, ppm: f64, sd: f64| ChannelContent { channel: channel.to_string(), ppm, sd };
    let mut s = InclusionSetup { kind, host_selection: Some(host_id), host, ..Default::default() };
    match (spot.host, spot.zircon) {
        (Content::Garnet, true) => {
            s.host_mineral = "Garnet".into();
            s.host_amount = HostAmountSetup::Reference(cc("Al27", 0.0, 0.0));
            s.scale = InclusionScale::InternalStandard(cc("Zr90", 480000.0, 10000.0));
            s.mineral = "Zircon".into();
            s.host_standard = Some(cc("Si29", 173000.0, 1700.0));
        }
        (Content::Garnet, false) => {
            // the garnet recipe: Al (stoichiometric in garnet) with its melt content, K as internal standard
            s.host_mineral = "Garnet".into();
            s.host_amount = HostAmountSetup::Reference(cc("Al27", table(&MELT, "Al"), 0.02 * table(&MELT, "Al")));
            s.scale = InclusionScale::InternalStandard(cc("K39", table(&MELT, "K"), 0.03 * table(&MELT, "K")));
            s.host_standard = Some(cc("Si29", 173000.0, 1700.0));
            if spot.zoning != 1.0 {
                s.method = InclusionMethod::SweepFit;
            }
            s.assemblage = format!("{GARNET} {}", if kind == InclusionKind::Glassy { "glassy" } else { "polyphase" });
        }
        _ => {
            // the monazite recipe: Ce as host reference, sum of oxides without the host's elements
            s.host_mineral = "Monazite".into();
            s.host_amount = HostAmountSetup::Reference(cc("Ce140", table(&MELT, "Ce"), 0.5 * table(&MELT, "Ce")));
            let left_out: Vec<String> = ["P", "Ca", "La", "Ce", "Nd", "Y", "Th", "U"].iter().map(|x| x.to_string()).collect();
            s.scale = InclusionScale::OxideSum { total_wt: melt_oxide_sum(&left_out), sd_wt: 1.0, left_out };
            s.host_standard = Some(cc("Ce140", 240000.0, 5000.0));
            s.assemblage = format!("{MONAZITE} {}", if kind == InclusionKind::Glassy { "glassy" } else { "polyphase" });
        }
    }
    s
}

/// The melt's oxide total (wt%) over the demo channels, leaving out some elements.
pub fn melt_oxide_sum(left_out: &[String]) -> f64 {
    CHANNELS
        .iter()
        .filter(|(e, _)| !left_out.iter().any(|x| x == e))
        .filter_map(|(e, _)| {
            let f = crate::oxides::default_oxide(e).and_then(crate::oxides::element_fraction)?;
            Some(table(&MELT, e) / f / 1e4)
        })
        .sum()
}

/// The inclusion demo session: selections from the laser log, and for each
/// spot with an inclusion an inclusion analysis with its host subtraction set.
pub fn session(seed: u64) -> Session {
    let d = crate::geochron::DecayConstants::default();
    let mut rms = refmat::builtin(&d);
    rms.extend(glasses());
    let (inputs, spots) = inputs(seed);
    let mut session = Session::new(
        "Demo inclusion session (simulated data)",
        SessionSource::Synthetic { seed, part: DemoPart::Inclusions },
        inputs,
        rms,
    );
    session.clock_offset_s = 0.0;
    session.clock_note = "Simulated data: both clocks agree.".to_string();
    session.metadata = Metadata {
        laboratory: "Simulated data, not from a laboratory".to_string(),
        operator: String::new(),
        instrument: "Simulated single-collector ICP-MS".to_string(),
        laser: "Simulated 193 nm excimer, 25 µm spots".to_string(),
        carrier_gas: String::new(),
        notes: "Granitic melt inclusions (glassy and polyphase) and a zircon inclusion in garnet; melt inclusions in monazite. Calibration glasses SYN-G1, SYN-G2 are fictitious.".to_string(),
    };
    from_log(&mut session, &AutoOptions::default());
    let id_of = |n: &str, s: &Session| s.groups.iter().find(|g| g.name == n).map(|g| g.id);
    session.settings.upb.enabled = false;
    session.settings.te.enabled = true;
    session.settings.te.primary_group = id_of(PRIMARY, &session);
    session.settings.te.is_channel = Some("Si29".to_string());
    session.settings.te.inclusions = InclusionMode::ByHand;
    session.apply_defaults();
    for g in session.groups.iter_mut() {
        // the garnet spots, also those of the profile (their own group)
        if g.name.starts_with(GARNET) {
            g.is_ppm = Some(173000.0);
            g.mineral = Some("Garnet".into());
        } else if g.name == MONAZITE {
            g.is_ppm = Some(4670.0);
            g.mineral = Some("Monazite".into());
        } else if g.name == SECONDARY {
            g.is_ppm = Some(table(&G2, "Si"));
        }
    }
    // the inclusion analyses
    let ons: Vec<(String, f64)> = session.inputs.laser.iter().map(|l| (l.label.clone(), l.on - EPOCH)).collect();
    for spot in spots.iter().filter(|s| s.inclusion.is_some()) {
        let Some(host) = session.selections.iter().find(|s| s.label == spot.label).cloned() else { continue };
        let Some(on) = ons.iter().find(|(l, _)| *l == spot.label).map(|x| x.1) else { continue };
        let host_name = if spot.host == Content::Garnet { GARNET } else { MONAZITE };
        let group_name = format!("{host_name} {} inclusions", if spot.zircon { "zircon" } else { "melt" });
        let group = session.ensure_group(&group_name, GroupKind::Sample);
        if let Some(g) = session.groups.iter_mut().find(|g| g.id == group) {
            g.mineral = Some(if spot.zircon { "Zircon" } else { "Melt" }.to_string());
        }
        let mut incl = host.clone();
        incl.id = session.next_id();
        incl.group = group;
        incl.label = format!("{}_incl", spot.label);
        incl.start = on + INCLUSION_WINDOW.0;
        incl.end = on + INCLUSION_WINDOW.1;
        incl.cutouts.clear();
        incl.source = SelectionSource::Manual;
        incl.comment = match (spot.inclusion, spot.zircon) {
            (_, true) => "zircon inclusion".into(),
            (Some(InclusionKind::Glassy), _) if spot.zoning != 1.0 => "glassy melt inclusion; garnet zoned around it (sweep fit)".into(),
            (Some(InclusionKind::Glassy), _) if spot.trapped => "glassy melt inclusion with a trapped zircon crystal".into(),
            (Some(k), _) => format!("{} inclusion", k.label().to_lowercase()),
            _ => String::new(),
        };
        incl.inclusion = Some(setup_for(spot, host.id, on));
        // the host spot keeps its value without the inclusion: Session::inclusion_ranges leaves it out
        session.selections.push(incl);
    }
    session.sort_selections();
    session
}
