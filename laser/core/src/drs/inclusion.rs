// SPDX-License-Identifier: GPL-3.0-or-later
//! Inclusions: the host ablated together with an inclusion is subtracted from
//! the mixed signal, and the inclusion is quantified on its own.
//!
//! The mixed interval is host + inclusion, the host interval is host only
//! (both background-subtracted). With q_e = signal / relative sensitivity
//! (proportional to content × ablated mass), the inclusion part is
//! P_e = Q_e − R·H_e (Q: mixed interval, H: host interval, both means of the
//! summed signal), and its content C_e = f·P_e. R (the amount of host) comes
//! from a host reference element, f from the scale of the inclusion:
//!
//! * scale by an internal standard of the inclusion: f = C_is / (Q_is − R·H_is);
//! * scale by the sum of oxides: f·Σ P_j/φ_j = total (φ: element share of the oxide);
//! * host reference t with content c_t in the inclusion (0: matrix-only tracer):
//!   R = (Q_t − c_t·A/T) / (H_t − c_t·B/T), where f = T/(A − R·B) is the scale above.
//!   With c_t > 0 this is the method of two internal standards.
//! * known mass fraction x of the inclusion in the mixture: contents of the
//!   mixture by the internal standard, C_incl = (C_mix − (1 − x)·C_host)/x.
//!
//! After Halter et al. (2002, Chem. Geol. 183, 63–86), Heinrich et al. (2003,
//! Geochim. Cosmochim. Acta 67, 3473–3497), Guillong et al. (2008, MAC Short
//! Course 40, 328–333) and Stumpf et al. (2026, Comput. Geosci. 219, 106300).
//!
//! The *sweep fit* uses the varying host amount inside the mixed signal:
//! each sweep is q_e,k = h_k·E_host + m_k·E_incl, with h_k and m_k from two
//! elements of known content in host and inclusion. The sweeps are summed in
//! two parts (core of the inclusion and flanks) and E_host and E_incl solved
//! from both, so the local host composition is found from the mixture itself
//! (zoned hosts). Only for homogeneous (glassy) inclusions.
//!
//! Inclusion intervals are always summed (no outlier rule): crystals of a
//! polyphase inclusion are part of it, not spikes.

use super::Reduction;
use crate::model::{ChannelContent, HostAmountSetup, InclusionKind, InclusionMethod, InclusionScale, InclusionSetup, Selection, Session};
use crate::oxides;

/// The signal of one channel for one inclusion.
#[derive(Clone, Debug, Default)]
pub struct ChannelSignal {
    pub element: String,
    /// Background-subtracted CPS per sweep of the host interval.
    pub host: Vec<f64>,
    /// A second host interval (e.g. after the inclusion), used together with
    /// the first; the difference shows how much the host varies.
    pub host2: Vec<f64>,
    /// Background-subtracted CPS per sweep of the mixed (host + inclusion) interval.
    pub mix: Vec<f64>,
    /// Sensitivity relative to a common reference (any common scale), at the
    /// time of the analysis: the calibration curve of the channel.
    pub sensitivity: f64,
    /// Background level in CPS, for counting statistics and detection limits.
    pub background_cps: f64,
    /// Dwell time of this channel (s); 0: the input's `dwell_s`.
    pub dwell_s: f64,
    /// Relative 1σ of the sensitivity (calibration scatter, the session's excess).
    pub sensitivity_rel_sd: f64,
}

/// A content with its 1σ uncertainty (µg/g).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Known {
    pub ppm: f64,
    pub sd: f64,
}

impl Known {
    pub fn new(ppm: f64, sd: f64) -> Self {
        Known { ppm, sd }
    }
}

/// How the amount of host in the mixture is found.
#[derive(Clone, Debug, PartialEq)]
pub enum HostAmount {
    /// A host reference channel with its content in the inclusion (0 for an
    /// element only in the host; a known value gives two internal standards).
    Reference { channel: usize, in_inclusion: Known },
    /// The mass fraction of the inclusion in the mixture is known.
    KnownX { x: f64, sd: f64 },
}

/// How contents of the inclusion are scaled.
#[derive(Clone, Debug, PartialEq)]
pub enum Scale {
    /// An internal standard of the inclusion.
    InternalStandard { channel: usize, in_inclusion: Known },
    /// The oxides of all channels (except those left out) add up to this total
    /// in wt% (100 − H₂O).
    OxideSum { total_wt: f64, sd_wt: f64, left_out: Vec<String> },
}

/// Host interval summed, or the sweep fit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    HostInterval,
    SweepFit,
}

#[derive(Clone, Debug)]
pub struct InclusionInput {
    pub channels: Vec<ChannelSignal>,
    /// Dwell time of one channel in seconds.
    pub dwell_s: f64,
    pub host_amount: HostAmount,
    pub scale: Scale,
    /// A known content of the host (its internal standard), for the host
    /// composition and the mass fraction x. Needed for a known x and the sweep fit.
    pub host_standard: Option<(usize, Known)>,
    /// Relative variation (1σ) of the host composition around the inclusion
    /// (zoning), carried into uncertainties and detection limits.
    pub host_rel_sd: f64,
    pub method: Method,
    /// The second host interval lies after the inclusion (washout risk).
    pub host_after_inclusion: bool,
    /// Monte Carlo runs for the uncertainty (0: none).
    pub mc_runs: usize,
    /// A melt inclusion: look for trapped accessory crystals.
    pub melt: bool,
}

/// Result for one element.
#[derive(Clone, Debug, Default)]
pub struct InclusionValue {
    pub channel: usize,
    pub element: String,
    /// Content of the inclusion (µg/g); below the detection limit it stays as
    /// calculated and is flagged.
    pub ppm: f64,
    /// Two standard deviations (counting, host variation, assumed values):
    /// the analytical uncertainty.
    pub unc2s: f64,
    /// The same with the calibration scatter (excess) of all channels used.
    pub unc2s_excess: f64,
    /// Detection limit (µg/g), including the subtracted host.
    pub lod: f64,
    pub below_lod: bool,
    /// Host part / inclusion part (its size) of the mixed signal: above about
    /// 10 the inclusion value depends strongly on the host subtraction.
    pub host_share: f64,
    /// Content of the host (µg/g), when the host standard is known.
    pub host_ppm: Option<f64>,
    /// The host's part of the mixed signal (background-subtracted CPS), for drawing.
    pub host_part_cps: f64,
    /// Content of the whole mixed interval (host + inclusion, µg/g):
    /// x·c + (1 − x)·host, NaN without x or the host's own content. The points
    /// of the mixing line across an assemblage.
    pub mix_ppm: f64,
    /// Relative change of the result when the assumed values are 5 % higher:
    /// (scale, host reference content).
    pub what_if_5pct: (f64, f64),
}

#[derive(Clone, Debug, Default)]
pub struct InclusionResult {
    /// Host amount in the mixture relative to the host interval.
    pub r_host: f64,
    /// Two standard deviations of the host amount (Monte Carlo; NaN without it).
    pub r_host_2s: f64,
    /// Mass fraction of the inclusion in the mixed interval.
    pub x: Option<f64>,
    pub values: Vec<InclusionValue>,
    pub warnings: Vec<String>,
}

/// Mean of the values, NaN when there are none.
fn mean(v: &[f64]) -> f64 {
    if v.is_empty() {
        f64::NAN
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    }
}

/// Mean summed signals per channel (CPS) of host and mixture.
#[derive(Clone, Debug)]
struct Means {
    host: Vec<f64>,
    mix: Vec<f64>,
}

fn host_sweeps(c: &ChannelSignal) -> Vec<f64> {
    c.host.iter().chain(&c.host2).copied().collect()
}

fn means(input: &InclusionInput) -> Means {
    Means {
        host: input.channels.iter().map(|c| mean(&host_sweeps(c))).collect(),
        mix: input.channels.iter().map(|c| mean(&c.mix)).collect(),
    }
}

/// The assumed values, so they can be varied.
#[derive(Clone, Debug)]
struct Assumed {
    reference: f64,
    x: f64,
    scale: f64,
    host_standard: f64,
}

fn assumed(input: &InclusionInput) -> Assumed {
    Assumed {
        reference: match &input.host_amount {
            HostAmount::Reference { in_inclusion, .. } => in_inclusion.ppm,
            HostAmount::KnownX { .. } => 0.0,
        },
        x: match &input.host_amount {
            HostAmount::KnownX { x, .. } => *x,
            _ => f64::NAN,
        },
        scale: match &input.scale {
            Scale::InternalStandard { in_inclusion, .. } => in_inclusion.ppm,
            Scale::OxideSum { total_wt, .. } => total_wt * 1e4,
        },
        host_standard: input.host_standard.map_or(f64::NAN, |(_, k)| k.ppm),
    }
}

/// Weights of the scale: f = T / (A − R·B) with A = Σ w_j·Qn_j, B = Σ w_j·Hn_j.
fn scale_weights(input: &InclusionInput) -> Vec<f64> {
    let n = input.channels.len();
    match &input.scale {
        Scale::InternalStandard { channel, .. } => (0..n).map(|i| if i == *channel { 1.0 } else { 0.0 }).collect(),
        Scale::OxideSum { left_out, .. } => {
            let mut seen: Vec<&str> = Vec::new();
            input
                .channels
                .iter()
                .map(|c| {
                    let e = c.element.as_str();
                    if seen.contains(&e) || left_out.iter().any(|x| x == e) {
                        return 0.0;
                    }
                    seen.push(e);
                    oxides::default_oxide(e).and_then(oxides::element_fraction).map_or(0.0, |f| 1.0 / f)
                })
                .collect()
        }
    }
}

/// What the host subtraction gives.
#[derive(Clone, Debug)]
struct Solved {
    /// Host amount in the mixture relative to the host interval.
    r: f64,
    /// Contents of the inclusion (µg/g).
    c: Vec<f64>,
    x: Option<f64>,
    host_ppm: Vec<Option<f64>>,
    /// µg/g of the inclusion per unit of signal/sensitivity left after the
    /// host subtraction (for detection limits).
    f: f64,
}

/// Contents of the inclusion and of the host from the means, for given assumed values.
fn solve(input: &InclusionInput, m: &Means, a: &Assumed, w: &[f64]) -> Result<Solved, String> {
    let k: Vec<f64> = input.channels.iter().map(|c| c.sensitivity).collect();
    let qn: Vec<f64> = m.mix.iter().zip(&k).map(|(q, s)| q / s).collect();
    let hn: Vec<f64> = m.host.iter().zip(&k).map(|(h, s)| h / s).collect();
    let fh = input
        .host_standard
        .map(|(c, _)| a.host_standard / hn[c])
        .filter(|v| v.is_finite() && *v > 0.0);
    let host_ppm: Vec<Option<f64>> = hn.iter().map(|h| fh.map(|f| f * h)).collect();
    match &input.host_amount {
        HostAmount::KnownX { .. } => {
            let x = a.x;
            if !(x > 0.0 && x <= 1.0) {
                return Err("the mass fraction x must lie between 0 and 1".into());
            }
            let Scale::InternalStandard { channel: is, .. } = input.scale else {
                return Err("a known x needs an internal standard of the inclusion".into());
            };
            let Some(fh) = fh else { return Err("a known x needs the content of the host standard".into()) };
            let c_mix_is = (1.0 - x) * fh * hn[is] + x * a.scale;
            if !(qn[is] > 0.0) {
                return Err("no signal of the internal standard in the mixed interval".into());
            }
            let c: Vec<f64> = (0..qn.len())
                .map(|e| {
                    let c_mix = qn[e] / qn[is] * c_mix_is;
                    (c_mix - (1.0 - x) * fh * hn[e]) / x
                })
                .collect();
            // R in host-interval units: host mass (1 − x) against the inclusion
            let r = (1.0 - x) * qn[is] / ((1.0 - x) * hn[is] + x * a.scale / fh);
            let f = c_mix_is / (qn[is] * x);
            Ok(Solved { r, c, x: Some(x), host_ppm, f })
        }
        HostAmount::Reference { channel: t, .. } => {
            let t = *t;
            let aa: f64 = w.iter().zip(&qn).map(|(w, q)| w * q).sum();
            let bb: f64 = w.iter().zip(&hn).map(|(w, h)| w * h).sum();
            let tt = a.scale;
            let ct = a.reference;
            let den = hn[t] - ct * bb / tt;
            if !(hn[t] > 0.0) {
                return Err("the host reference has no signal in the host interval".into());
            }
            let r = (qn[t] - ct * aa / tt) / den;
            if !r.is_finite() {
                return Err("the host amount can't be found (host and inclusion alike in the chosen elements)".into());
            }
            let p_scale = aa - r * bb;
            if !(p_scale > 0.0) {
                return Err("after subtracting the host, nothing of the internal standard (or the oxides) is left".into());
            }
            let f = tt / p_scale;
            let c: Vec<f64> = qn.iter().zip(&hn).map(|(q, h)| f * (q - r * h)).collect();
            let x = fh.map(|fh| fh / (fh + r * f));
            Ok(Solved { r, c, x, host_ppm, f })
        }
    }
}

/// The sweep fit: per sweep, host and inclusion amounts from the host reference
/// and the internal standard (contents of both known in host and inclusion),
/// then host and inclusion contents of every element by least squares.
fn sweep_fit(input: &InclusionInput, m: &Means, a: &Assumed, mix: &[Vec<f64>]) -> Result<Vec<f64>, String> {
    let HostAmount::Reference { channel: t, .. } = input.host_amount else {
        return Err("the sweep fit needs a host reference element".into());
    };
    let Scale::InternalStandard { channel: is, .. } = input.scale else {
        return Err("the sweep fit needs an internal standard of the inclusion".into());
    };
    let Some((hs, _)) = input.host_standard else {
        return Err("the sweep fit needs the content of the host standard".into());
    };
    let k: Vec<f64> = input.channels.iter().map(|c| c.sensitivity).collect();
    let hn = |e: usize| m.host[e] / k[e];
    let fh = a.host_standard / hn(hs);
    // contents of the two key elements in host (from the host interval) and inclusion
    let (th, ti) = (fh * hn(t), a.reference);
    let (ih, ii) = (fh * hn(is), a.scale);
    let det = th * ii - ti * ih;
    if det.abs() < 1e-12 * (th * ii).abs().max(1e-300) {
        return Err("host and inclusion are alike in the two key elements".into());
    }
    let n = mix[0].len();
    let mut hk = Vec::with_capacity(n);
    let mut mk = Vec::with_capacity(n);
    for s in 0..n {
        let qt = mix[t][s] / k[t];
        let qi = mix[is][s] / k[is];
        hk.push((qt * ii - ti * qi) / det);
        mk.push((th * qi - ih * qt) / det);
    }
    // Sweeps split by time into the core of the inclusion and its flanks; the
    // sums of each part are nearly free of counting noise, so solving the two
    // parts together does not damp the result (as a sweep-by-sweep least-squares
    // fit with noisy host and inclusion amounts would).
    let total_m: f64 = mk.iter().map(|m| m.max(0.0)).sum();
    if !(total_m > 0.0) {
        return Err("no inclusion signal for the sweep fit".into());
    }
    let centre = mk.iter().enumerate().map(|(i, m)| i as f64 * m.max(0.0)).sum::<f64>() / total_m;
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| (*a as f64 - centre).abs().total_cmp(&(*b as f64 - centre).abs()));
    let (core, flank) = order.split_at(n / 2);
    let sum = |idx: &[usize], v: &dyn Fn(usize) -> f64| idx.iter().map(|i| v(*i)).sum::<f64>();
    let (h1, m1) = (sum(core, &|i| hk[i]), sum(core, &|i| mk[i]));
    let (h2, m2) = (sum(flank, &|i| hk[i]), sum(flank, &|i| mk[i]));
    let d = h1 * m2 - m1 * h2;
    if !(d.abs() > 1e-9 * (h1 * m2).abs().max(1e-300)) {
        return Err("the inclusion signal does not vary enough for the sweep fit".into());
    }
    Ok((0..mix.len())
        .map(|e| {
            let q1 = sum(core, &|i| mix[e][i] / k[e]);
            let q2 = sum(flank, &|i| mix[e][i] / k[e]);
            (h1 * q2 - h2 * q1) / d
        })
        .collect())
}

/// Contents by the chosen method, for given means and per-sweep mixed signals.
fn contents(input: &InclusionInput, m: &Means, a: &Assumed, w: &[f64], mix: &[Vec<f64>]) -> Result<Solved, String> {
    let mut s = solve(input, m, a, w)?;
    if input.method == Method::SweepFit {
        s.c = sweep_fit(input, m, a, mix)?;
    }
    Ok(s)
}

/// A small deterministic random generator (SplitMix64 and Box–Muller), so the
/// same data always give the same uncertainties.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Rng(seed)
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub(crate) fn uniform(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    pub(crate) fn normal(&mut self) -> f64 {
        let (u, v) = (self.uniform(), self.uniform());
        (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
    }
}

/// Standard error of a mean of CPS from counting statistics.
/// The dwell time of a channel: its own, else the input's.
fn dwell_of(input: &InclusionInput, c: &ChannelSignal) -> f64 {
    if c.dwell_s > 0.0 {
        c.dwell_s
    } else {
        input.dwell_s
    }
}

fn counting_se(values: &[f64], background: f64, dwell: f64) -> f64 {
    if values.is_empty() || dwell <= 0.0 {
        return 0.0;
    }
    let var: f64 = values.iter().map(|v| (v + background).max(0.0) / dwell).sum();
    var.sqrt() / values.len() as f64
}

/// Relative variation of the host per channel: the larger of the typed value
/// and half the relative difference of two host intervals (normalised to the
/// host reference, so a change in ablation rate doesn't count).
fn host_variation(input: &InclusionInput) -> Vec<f64> {
    let t = match input.host_amount {
        HostAmount::Reference { channel, .. } => Some(channel),
        HostAmount::KnownX { .. } => input.host_standard.map(|h| h.0),
    };
    input
        .channels
        .iter()
        .map(|c| {
            let mut v = input.host_rel_sd;
            if let (Some(t), false, false) = (t, c.host.is_empty(), c.host2.is_empty()) {
                let tc = &input.channels[t];
                let r1 = mean(&c.host) / mean(&tc.host);
                let r2 = mean(&c.host2) / mean(&tc.host2);
                let d = (r1 - r2).abs() / (r1 + r2).abs();
                if d.is_finite() {
                    v = v.max(d);
                }
            }
            v
        })
        .collect()
}

/// Contents of every Monte Carlo run, per channel: counting statistics, host
/// variation and the assumed values, and with `with_sensitivity` also the
/// calibration scatter of the sensitivities.
/// Contents of every run per channel, and the host amount R of every run.
fn monte_carlo(input: &InclusionInput, m: &Means, a: &Assumed, w: &[f64], mix: &[Vec<f64>], var: &[f64], with_sensitivity: bool) -> (Vec<Vec<f64>>, Vec<f64>) {
    let n = input.channels.len();
    let mut runs: Vec<Vec<f64>> = vec![Vec::with_capacity(input.mc_runs); n];
    let mut r_runs: Vec<f64> = Vec::with_capacity(input.mc_runs);
    if input.mc_runs > 0 {
        let mut rng = Rng::new(if with_sensitivity { 0x5EED_1C1D } else { 0x5EED_1C1C });
        let se_mix: Vec<f64> = input.channels.iter().map(|c| counting_se(&c.mix, c.background_cps, dwell_of(input, c))).collect();
        let se_host: Vec<f64> = input.channels.iter().map(|c| counting_se(&host_sweeps(c), c.background_cps, dwell_of(input, c))).collect();
        let (sd_ref, sd_x, sd_scale, sd_hs) = (
            match &input.host_amount {
                HostAmount::Reference { in_inclusion, .. } => in_inclusion.sd,
                _ => 0.0,
            },
            match &input.host_amount {
                HostAmount::KnownX { sd, .. } => *sd,
                _ => 0.0,
            },
            match &input.scale {
                Scale::InternalStandard { in_inclusion, .. } => in_inclusion.sd,
                Scale::OxideSum { sd_wt, .. } => sd_wt * 1e4,
            },
            input.host_standard.map_or(0.0, |(_, k)| k.sd),
        );
        let sweep_se: Vec<Vec<f64>> = input
            .channels
            .iter()
            .map(|c| {
                let dw = dwell_of(input, c);
                c.mix.iter().map(|v| if dw > 0.0 { ((v + c.background_cps).max(0.0) / dw).sqrt() } else { 0.0 }).collect()
            })
            .collect();
        for _ in 0..input.mc_runs {
            let mut mm = m.clone();
            let mut mix_r: Vec<Vec<f64>> = mix.to_vec();
            for e in 0..n {
                let z = 1.0 + var[e] * rng.normal();
                mm.host[e] = (m.host[e] + se_host[e] * rng.normal()) * z;
                if input.method == Method::SweepFit {
                    for (s, v) in mix_r[e].iter_mut().enumerate() {
                        *v += sweep_se[e][s] * rng.normal();
                    }
                    mm.mix[e] = mean(&mix_r[e]);
                } else {
                    mm.mix[e] = m.mix[e] + se_mix[e] * rng.normal();
                }
            }
            let aa = Assumed {
                reference: a.reference + sd_ref * rng.normal(),
                x: a.x + sd_x * rng.normal(),
                scale: a.scale + sd_scale * rng.normal(),
                host_standard: a.host_standard + sd_hs * rng.normal(),
            };
            let shaken;
            let used = if with_sensitivity {
                let mut c = input.clone();
                for ch in c.channels.iter_mut() {
                    ch.sensitivity *= 1.0 + ch.sensitivity_rel_sd * rng.normal();
                }
                shaken = c;
                &shaken
            } else {
                input
            };
            if let Ok(sv) = contents(used, &mm, &aa, w, &mix_r) {
                if sv.r.is_finite() {
                    r_runs.push(sv.r);
                }
                for (e, v) in sv.c.iter().enumerate() {
                    if v.is_finite() {
                        runs[e].push(*v);
                    }
                }
            }
        }
    }
    (runs, r_runs)
}

/// Accessory minerals and the elements that jump together when a crystal of
/// them is trapped in a melt inclusion.
const ACCESSORIES: [(&str, &[&str]); 4] = [
    ("monazite", &["P", "La", "Ce", "Th"]),
    ("zircon", &["Zr", "Hf"]),
    ("xenotime", &["Y", "Yb", "P"]),
    ("apatite", &["P", "Ca"]),
];

/// Sweeps of the core of the inclusion where every element of an accessory
/// mineral jumps at once in the host-subtracted signal (relative to the scale
/// channel, more than 6 robust SD above the median and twice it): a trapped
/// crystal, whose contents are not the melt's.
fn accessory_crystals(input: &InclusionInput, m: &Means) -> Vec<String> {
    let Scale::InternalStandard { channel: is, .. } = input.scale else { return Vec::new() };
    let HostAmount::Reference { channel: t, .. } = input.host_amount else { return Vec::new() };
    let n = input.channels[is].mix.len();
    if !(m.host[t] > 0.0) {
        return Vec::new();
    }
    // host amount per sweep from the host reference, then the inclusion part of each element
    let h: Vec<f64> = input.channels[t].mix.iter().map(|v| (v / m.host[t]).max(0.0)).collect();
    let part = |c: usize| -> Vec<f64> { input.channels[c].mix.iter().zip(&h).map(|(v, hk)| v - hk * m.host[c]).collect() };
    let base = part(is);
    let top = base.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let core: Vec<usize> = (0..n).filter(|k| base[*k] > 0.3 * top).collect();
    if core.len() < 6 {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (mineral, elements) in ACCESSORIES {
        let idx: Vec<usize> = elements.iter().filter_map(|e| input.channels.iter().position(|c| c.element == *e)).collect();
        if idx.len() < 2 {
            continue;
        }
        let spikes: Vec<Vec<bool>> = idx
            .iter()
            .map(|&c| {
                let p = part(c);
                let r: Vec<f64> = core.iter().map(|k| p[*k] / base[*k]).collect();
                let mut sorted: Vec<f64> = r.iter().copied().filter(|x| x.is_finite()).collect();
                sorted.sort_by(f64::total_cmp);
                if sorted.is_empty() {
                    return vec![false; r.len()];
                }
                let med = sorted[sorted.len() / 2];
                let mut dev: Vec<f64> = sorted.iter().map(|x| (x - med).abs()).collect();
                dev.sort_by(f64::total_cmp);
                let mad = (1.4826 * dev[dev.len() / 2]).max(1e-12 * med.abs());
                r.iter().map(|x| x.is_finite() && *x > med + 6.0 * mad && *x > 2.0 * med.max(0.0) && *x > 0.0).collect()
            })
            .collect();
        if (0..core.len()).any(|k| spikes.iter().all(|s| s[k])) {
            found.push(format!("{mineral} ({})", elements.join(", ")));
        }
    }
    found
}

/// Host subtraction and quantification of one inclusion.
pub fn quantify(input: &InclusionInput) -> Result<InclusionResult, String> {
    let n = input.channels.len();
    if n == 0 {
        return Err("no channels".into());
    }
    if input.channels.iter().any(|c| c.mix.is_empty()) {
        return Err("the mixed interval is empty".into());
    }
    if input.channels.iter().any(|c| c.host.is_empty() && c.host2.is_empty()) {
        return Err("the host interval is empty".into());
    }
    let w = scale_weights(input);
    if w.iter().all(|x| *x == 0.0) {
        return Err("no channel can be used for the sum of oxides".into());
    }
    let m = means(input);
    let a = assumed(input);
    let mix: Vec<Vec<f64>> = input.channels.iter().map(|c| c.mix.clone()).collect();
    let Solved { r, c, x, host_ppm, f } = contents(input, &m, &a, &w, &mix)?;
    let mut warnings = Vec::new();
    let var = host_variation(input);
    let k: Vec<f64> = input.channels.iter().map(|c| c.sensitivity).collect();

    // Warnings on the setup.
    if let Some(x) = x {
        if !(x > 0.0) || x > 1.0 {
            warnings.push(format!("The mass fraction of the inclusion is {x:.4}, outside 0–1: check the host reference and the assumed values."));
        } else if x < 0.005 {
            warnings.push(format!("The inclusion is only {:.2} % of the ablated mixture: only elements strongly enriched in it are meaningful.", 100.0 * x));
        }
    }
    if !(r > 0.0) {
        warnings.push("The host amount in the mixture is zero or negative: the host reference is probably in the inclusion as well.".into());
    }
    if let HostAmount::Reference { channel: t, .. } = input.host_amount {
        if a.reference > 0.0 {
            let bb: f64 = w.iter().zip(&m.host).zip(&k).map(|((w, h), s)| w * h / s).sum();
            let hn_t = m.host[t] / k[t];
            if (a.reference * bb / a.scale).abs() > 0.5 * hn_t.abs() {
                warnings.push(format!(
                    "Host and inclusion are similar in {} relative to the scale: the result depends strongly on the assumed values (see the 5 % check).",
                    input.channels[t].element
                ));
            }
        }
    }
    if input.melt {
        let crystals = accessory_crystals(input, &m);
        if !crystals.is_empty() {
            warnings.push(format!(
                "Spikes of {} together: probably a trapped crystal, whose contents raise those elements of the melt. Cut it out if it was trapped, keep it if it grew from the melt.",
                crystals.join("; ")
            ));
        }
    }
    if input.host_after_inclusion {
        warnings.push("A host interval after the inclusion can contain its washout (e.g. Na) and overestimate the host: prefer the host before it.".into());
    }
    if let Some(v) = var.iter().cloned().reduce(f64::max).filter(|v| *v > 0.1) {
        if input.channels.iter().any(|c| !c.host2.is_empty()) {
            warnings.push(format!("The two host intervals differ by up to {:.0} % (zoning): carried into the uncertainties.", 100.0 * v));
        }
    }

    // Monte Carlo: analytical, and with the calibration scatter (excess).
    let (runs, r_runs) = monte_carlo(input, &m, &a, &w, &mix, &var, false);
    let runs_excess = if input.channels.iter().any(|c| c.sensitivity_rel_sd > 0.0) {
        monte_carlo(input, &m, &a, &w, &mix, &var, true).0
    } else {
        runs.clone()
    };
    let sd = |v: &[f64]| -> f64 {
        if v.len() < 2 {
            return f64::NAN;
        }
        let mu = mean(v);
        (v.iter().map(|x| (x - mu).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt()
    };

    // What if the assumed values are 5 % higher.
    let shifted = |f: &dyn Fn(&mut Assumed)| -> Option<Vec<f64>> {
        let mut b = a.clone();
        f(&mut b);
        contents(input, &m, &b, &w, &mix).ok().map(|x| x.c)
    };
    let c_scale = shifted(&|b: &mut Assumed| b.scale *= 1.05);
    let c_ref = if a.reference > 0.0 { shifted(&|b: &mut Assumed| b.reference *= 1.05) } else { None };

    // Detection limit: the host part in the mixture counts as background.
    let values = (0..n)
        .map(|e| {
            let ch = &input.channels[e];
            let n_m = ch.mix.len() as f64;
            let n_h = host_sweeps(ch).len() as f64;
            let dw = dwell_of(input, ch);
            let host_in_mix = (r * m.host[e]).max(0.0);
            let bg = ch.background_cps.max(0.0);
            let var_null = if dw > 0.0 {
                (bg + host_in_mix) / (dw * n_m) + r * r * (bg + m.host[e].max(0.0)) / (dw * n_h.max(1.0))
            } else {
                0.0
            } + (var[e] * host_in_mix).powi(2);
            let lod_cps = 3.29 * var_null.sqrt() + if dw > 0.0 { 2.71 / (n_m * dw) } else { 0.0 };
            let lod = if f.is_finite() && k[e] > 0.0 { f * lod_cps / k[e] } else { f64::NAN };
            let p = m.mix[e] - r * m.host[e];
            // the mixture's content: x·f·Qn, equal to x·c + (1 − x)·host of the host-interval solution
            // (only the measured signal, so it holds with the sweep fit as well)
            let mix_ppm = match (x, host_ppm[e]) {
                (Some(x), Some(_)) if f.is_finite() && k[e] > 0.0 => x * f * m.mix[e] / k[e],
                _ => f64::NAN,
            };
            let rel =|o: &Option<Vec<f64>>| o.as_ref().map_or(f64::NAN, |v| if c[e] != 0.0 { v[e] / c[e] - 1.0 } else { f64::NAN });
            InclusionValue {
                channel: e,
                element: ch.element.clone(),
                ppm: c[e],
                unc2s: 2.0 * sd(&runs[e]),
                unc2s_excess: 2.0 * sd(&runs_excess[e]),
                lod,
                below_lod: !(c[e] >= lod),
                host_share: if p != 0.0 { r * m.host[e] / p.abs() } else { f64::INFINITY },
                host_ppm: host_ppm[e],
                host_part_cps: r * m.host[e],
                mix_ppm,
                what_if_5pct: (rel(&c_scale), rel(&c_ref)),
            }
        })
        .collect::<Vec<_>>();
    let negative: Vec<&str> = values
        .iter()
        .filter(|v| v.ppm < 0.0 && v.lod.is_finite() && -v.ppm > v.lod)
        .map(|v| v.element.as_str())
        .collect();
    if !negative.is_empty() {
        warnings.push(format!(
            "Clearly negative after subtracting the host: {}. The host reference may be in the inclusion, or the host around it differs from the host interval.",
            negative.join(", ")
        ));
    }
    Ok(InclusionResult { r_host: r, r_host_2s: 2.0 * sd(&r_runs), x, values, warnings })
}

/// The host-amount scan: contents of the inclusion (µg/g, one list per given
/// host amount R, channels in input order) when R is set by hand instead of
/// being found, with the same scale (internal standard or sum of oxides) as
/// the result: c = T·(Qn − R·Hn) / Σw(Qn − R·Hn), Qn and Hn the mixed and host
/// signals over their sensitivities (the host-interval means; with the sweep
/// fit the found amount gives about, not exactly, its result). Shows which
/// elements stay stable and which swing with the host subtraction. A host
/// amount that leaves nothing of the scale gives NaN.
pub fn contents_at_host_amounts(input: &InclusionInput, amounts: &[f64]) -> Vec<Vec<f64>> {
    let n = input.channels.len();
    let m = means(input);
    let a = assumed(input);
    let w = scale_weights(input);
    let k: Vec<f64> = input.channels.iter().map(|c| c.sensitivity).collect();
    let qn: Vec<f64> = m.mix.iter().zip(&k).map(|(q, s)| q / s).collect();
    let hn: Vec<f64> = m.host.iter().zip(&k).map(|(h, s)| h / s).collect();
    // with a known x the scale is the internal standard's content in the inclusion
    let aa: f64 = w.iter().zip(&qn).map(|(w, q)| w * q).sum();
    let bb: f64 = w.iter().zip(&hn).map(|(w, h)| w * h).sum();
    amounts
        .iter()
        .map(|r| {
            let p = aa - r * bb;
            if !(p > 0.0) || !r.is_finite() {
                return vec![f64::NAN; n];
            }
            let f = a.scale / p;
            qn.iter().zip(&hn).map(|(q, h)| f * (q - r * h)).collect()
        })
        .collect()
}

/// Starting contents of a granitic melt (µg/g), to be replaced by the EPMA
/// analysis of the inclusion or the values assigned to it.
pub const GRANITIC_MELT: [(&str, f64); 6] = [("Si", 340000.0), ("Al", 77000.0), ("K", 40000.0), ("Na", 26000.0), ("Ce", 55.0), ("Zr", 60.0)];

fn melt(e: &str) -> f64 {
    GRANITIC_MELT.iter().find(|x| x.0 == e).map_or(0.0, |x| x.1)
}

/// The session channel of an element (the first one measured).
pub fn channel_for(session: &Session, element: &str) -> Option<String> {
    session.inputs.channels.iter().find(|c| c.isotope.as_ref().is_some_and(|i| i.element == element)).map(|c| c.name.clone())
}

/// Host minerals with a preset.
pub const PRESET_HOSTS: [&str; 6] = ["Garnet", "Monazite", "Quartz", "Zircon", "Plagioclase", "Apatite"];

/// A preset host subtraction for a host mineral and kind of inclusion: the
/// host reference, the scale and the host's own standard, with starting values
/// to be replaced by the real ones (EPMA). None when the channels are missing.
pub fn preset(session: &Session, host_mineral: &str, kind: InclusionKind) -> Option<InclusionSetup> {
    let ch = |e: &str| channel_for(session, e);
    let cc = |e: &str, ppm: f64, rel: f64| -> Option<ChannelContent> { Some(ChannelContent { channel: ch(e)?, ppm, sd: rel * ppm }) };
    let mut s = InclusionSetup { kind, host_mineral: host_mineral.to_string(), ..Default::default() };
    let melt_is = || cc("K", melt("K"), 0.05);
    let host = host_mineral.to_lowercase();
    match (host.as_str(), kind.is_melt()) {
        ("garnet", true) => {
            // garnet Al hardly varies: with the melt's Al it gives the host amount, also in zoned garnet
            s.host_amount = HostAmountSetup::Reference(cc("Al", melt("Al"), 0.03)?);
            s.scale = InclusionScale::InternalStandard(melt_is()?);
            s.host_standard = cc("Si", 173000.0, 0.01);
        }
        ("monazite", true) => {
            s.host_amount = HostAmountSetup::Reference(cc("Ce", melt("Ce"), 0.5)?);
            let left_out = ["P", "Ca", "La", "Ce", "Nd", "Y", "Th", "U"].iter().map(|x| x.to_string()).collect();
            s.scale = InclusionScale::OxideSum { total_wt: 94.0, sd_wt: 2.0, left_out };
            s.host_standard = cc("Ce", 240000.0, 0.03);
        }
        ("quartz", true) => {
            s.host_amount = HostAmountSetup::Reference(cc("Si", melt("Si"), 0.02)?);
            s.scale = InclusionScale::InternalStandard(melt_is()?);
            s.host_standard = cc("Si", 467000.0, 0.0);
        }
        ("zircon", true) => {
            s.host_amount = HostAmountSetup::Reference(cc("Zr", melt("Zr"), 0.5)?);
            s.scale = InclusionScale::InternalStandard(melt_is()?);
            s.host_standard = cc("Zr", 480000.0, 0.02);
        }
        ("plagioclase", true) => {
            // K is low in plagioclase and high in the melt; Al with its melt content gives the host amount
            s.host_amount = HostAmountSetup::Reference(cc("Al", melt("Al"), 0.03)?);
            s.scale = InclusionScale::InternalStandard(melt_is()?);
            s.host_standard = cc("Si", 300000.0, 0.03);
        }
        ("apatite", true) => {
            s.host_amount = HostAmountSetup::Reference(cc("Ca", 4000.0, 0.3)?);
            s.scale = InclusionScale::InternalStandard(melt_is()?);
            s.host_standard = cc("Ca", 395000.0, 0.01);
        }
        // a mineral inclusion: scaled by its own main element, host reference left to choose
        (_, false) => {
            s.scale = InclusionScale::InternalStandard(cc("Zr", 480000.0, 0.02).or_else(|| cc("Si", 152000.0, 0.02))?);
            // Zr as internal standard: a zircon (change it in the panel for another mineral)
            if matches!(&s.scale, InclusionScale::InternalStandard(c) if c.channel.starts_with("Zr")) {
                s.mineral = "Zircon".to_string();
            }
            let reference = match host.as_str() {
                "garnet" => cc("Al", 0.0, 0.0),
                "monazite" => cc("Ce", 0.0, 0.0),
                "quartz" => cc("Si", 152000.0, 0.02),
                _ => None,
            };
            s.host_amount = HostAmountSetup::Reference(reference.unwrap_or_default());
            s.host_standard = match host.as_str() {
                "garnet" => cc("Si", 173000.0, 0.01),
                "monazite" => cc("Ce", 240000.0, 0.03),
                _ => None,
            };
        }
        _ => {
            s.scale = InclusionScale::InternalStandard(melt_is().unwrap_or_default());
        }
    }
    Some(s)
}

/// Monte Carlo runs for inclusions in a reduction.
pub const MC_RUNS: usize = 2000;

/// The input for one inclusion selection of a session, from its setup and the
/// session's trace-element calibration, with the session channel number of
/// each of its channels.
pub fn input_for(session: &Session, red: &Reduction, s: &Selection, setup: &InclusionSetup) -> Result<(InclusionInput, Vec<usize>), String> {
    let model = red.te.as_ref().ok_or("trace elements are not calibrated")?;
    if setup.host.is_empty() {
        return Err("no host interval is set".into());
    }
    let inputs = &session.inputs;
    let mid = 0.5 * (s.start + s.end);
    let mix_range = inputs.range(s.start, s.end);
    let host_ranges: Vec<std::ops::Range<usize>> = setup.host.iter().take(2).map(|(a, b)| inputs.range(*a, *b)).collect();
    if host_ranges.iter().all(|r| r.is_empty()) {
        return Err("the host interval holds no sweeps".into());
    }
    // the calibrated channels, in channel order
    let mut index = Vec::new();
    let mut channels = Vec::new();
    for (c, cal) in model.calibrations.iter().enumerate() {
        let Some(cal) = cal else { continue };
        let Some(iso) = inputs.channels[c].isotope.as_ref() else { continue };
        let sens = cal.curve.eval(mid);
        if !(sens.is_finite() && sens > 0.0) {
            continue;
        }
        let host = super::subtracted(session, red, c, host_ranges[0].clone());
        let host2 = host_ranges.get(1).map(|r| super::subtracted(session, red, c, r.clone())).unwrap_or_default();
        let background = red.baseline.get(c).and_then(|b| b.as_ref()).map_or(0.0, |b| b.eval(mid));
        index.push(c);
        channels.push(ChannelSignal {
            element: iso.element.clone(),
            host,
            host2,
            mix: super::subtracted(session, red, c, mix_range.clone()),
            sensitivity: sens,
            background_cps: background,
            sensitivity_rel_sd: cal.excess,
            dwell_s: model.dwell(c),
        });
    }
    let find = |name: &str| -> Result<usize, String> {
        let c = inputs.channel_index(name).ok_or_else(|| format!("channel {name} is not in the data"))?;
        index.iter().position(|i| *i == c).ok_or_else(|| format!("channel {name} is not calibrated"))
    };
    let host_amount = match &setup.host_amount {
        HostAmountSetup::Reference(cc) => HostAmount::Reference { channel: find(&cc.channel)?, in_inclusion: Known::new(cc.ppm, cc.sd) },
        HostAmountSetup::KnownX { x, sd } => HostAmount::KnownX { x: *x, sd: *sd },
    };
    let scale = match &setup.scale {
        InclusionScale::InternalStandard(cc) => {
            if !(cc.ppm > 0.0) {
                return Err(format!("the content of {} in the inclusion is not set", cc.channel));
            }
            Scale::InternalStandard { channel: find(&cc.channel)?, in_inclusion: Known::new(cc.ppm, cc.sd) }
        }
        InclusionScale::OxideSum { total_wt, sd_wt, left_out } => Scale::OxideSum { total_wt: *total_wt, sd_wt: *sd_wt, left_out: left_out.clone() },
    };
    let host_standard = match &setup.host_standard {
        Some(cc) if cc.ppm > 0.0 => Some((find(&cc.channel)?, Known::new(cc.ppm, cc.sd))),
        _ => None,
    };
    // a host interval after the inclusion in the same spot (one from another spot is not affected by its washout)
    let spot_end = setup.host_selection.and_then(|id| session.selections.iter().find(|x| x.id == id)).map_or(s.end + 30.0, |h| h.end);
    let host_after_inclusion = setup.host.iter().any(|(a, b)| *a >= s.end && *b <= spot_end + 1e-9);
    let input = InclusionInput {
        channels,
        dwell_s: model.dwell_s,
        host_amount,
        scale,
        host_standard,
        host_rel_sd: setup.host_rel_sd,
        method: match setup.method {
            InclusionMethod::HostInterval => Method::HostInterval,
            InclusionMethod::SweepFit => Method::SweepFit,
        },
        host_after_inclusion,
        mc_runs: MC_RUNS,
        melt: setup.kind.is_melt(),
    };
    Ok((input, index))
}

/// Quantifies every inclusion selection of a session; results go to the
/// selection's `inclusion` and channel numbers are those of the session.
pub fn run(session: &Session, out: &mut Reduction) {
    for (i, s) in session.selections.iter().enumerate() {
        let Some(setup) = s.inclusion.as_ref() else { continue };
        if s.excluded {
            continue;
        }
        let result = input_for(session, out, s, setup).and_then(|(input, index)| {
            quantify(&input).map(|mut r| {
                for v in r.values.iter_mut() {
                    v.channel = index.get(v.channel).copied().unwrap_or(v.channel);
                }
                r
            })
        });
        out.selections[i].inclusion = Some(result);
    }
}

/// Mean of the inclusions of one assemblage, per element: (mean, standard
/// deviation between the inclusions, number used). Only inclusions above their
/// detection limit count; the scatter between inclusions (not their single
/// uncertainties) is the uncertainty of the assemblage.
pub fn assemblage_mean(results: &[&InclusionResult], channel: usize) -> Option<(f64, f64, usize)> {
    let v: Vec<f64> = results
        .iter()
        .filter_map(|r| r.values.iter().find(|v| v.channel == channel))
        .filter(|v| !v.below_lod && v.ppm.is_finite())
        .map(|v| v.ppm)
        .collect();
    if v.is_empty() {
        return None;
    }
    let n = v.len();
    let m = v.iter().sum::<f64>() / n as f64;
    let sd = if n > 1 { (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt() } else { f64::NAN };
    Some((m, sd, n))
}

/// Mixing line across several inclusions of one assemblage: contents of the
/// mixtures against their mass fraction x, fitted by a straight line and read
/// at x = 1 (inclusion) and x = 0 (host). Returns (inclusion, host, 2 SE of
/// the inclusion value), or None with fewer than three points or no spread in x.
pub fn mixing_line(points: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
    let n = points.len();
    if n < 3 {
        return None;
    }
    let nf = n as f64;
    let mx = points.iter().map(|p| p.0).sum::<f64>() / nf;
    let my = points.iter().map(|p| p.1).sum::<f64>() / nf;
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    if !(sxx > 0.0) {
        return None;
    }
    let b = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / sxx;
    let a0 = my - b * mx;
    let s2 = points.iter().map(|p| (p.1 - a0 - b * p.0).powi(2)).sum::<f64>() / (nf - 2.0);
    let se1 = (s2 * (1.0 / nf + (1.0 - mx).powi(2) / sxx)).sqrt();
    Some((a0 + b, a0, 2.0 * se1))
}

/// The mixing line of one element across the inclusions of an assemblage.
#[derive(Clone, Debug, Default)]
pub struct AssemblageLine {
    /// (x, content of the mixture in µg/g), one point per inclusion.
    pub points: Vec<(f64, f64)>,
    /// The line read at x = 1: the inclusion (µg/g).
    pub inclusion: f64,
    /// Its 2 SE from the scatter of the points about the line.
    pub inclusion_2se: f64,
    /// The line read at x = 0: the host (µg/g).
    pub host_at_zero: f64,
    /// Mean of the host contents measured in the host intervals (µg/g).
    pub host_measured: f64,
}

/// The mixing line of one channel across the inclusions of an assemblage:
/// every inclusion's mixed interval (host + inclusion as ablated together)
/// against its inclusion share x, fitted by a straight line. All inclusions of
/// one assemblage trapped the same melt or mineral, so their mixtures lie on
/// one line from the host (x = 0) to the inclusion (x = 1) when x and the host
/// subtraction are right (mass balance of a two-component mixture). Points off the line
/// show an inclusion that differs (heterogeneous trapping, a trapped crystal)
/// or a wrong x. Needs three inclusions with x and the host's own content.
pub fn assemblage_line(results: &[&InclusionResult], channel: usize) -> Option<AssemblageLine> {
    let mut points = Vec::new();
    let mut hosts = Vec::new();
    for r in results {
        let Some(x) = r.x.filter(|x| *x > 0.0 && *x <= 1.0) else { continue };
        let Some(v) = r.values.iter().find(|v| v.channel == channel) else { continue };
        if v.mix_ppm.is_finite() {
            points.push((x, v.mix_ppm));
            if let Some(h) = v.host_ppm.filter(|h| h.is_finite()) {
                hosts.push(h);
            }
        }
    }
    let (inclusion, host_at_zero, inclusion_2se) = mixing_line(&points)?;
    Some(AssemblageLine { points, inclusion, inclusion_2se, host_at_zero, host_measured: mean(&hosts) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A simulated inclusion: host and inclusion contents (µg/g), sensitivities
    /// (CPS per µg/g), mass fraction of the inclusion per sweep, optional noise.
    struct Sim {
        elements: Vec<&'static str>,
        host: Vec<f64>,
        incl: Vec<f64>,
        sens: Vec<f64>,
        /// local host around the inclusion relative to the host interval
        zoning: Vec<f64>,
    }

    fn profile(n: usize, peak: f64) -> Vec<f64> {
        (0..n).map(|k| peak * (-0.5 * (((k as f64 + 0.5) / n as f64 - 0.5) / 0.18).powi(2)).exp()).collect()
    }

    impl Sim {
        fn signals(&self, xs: &[f64], noise: Option<(&mut Rng, f64)>) -> Vec<ChannelSignal> {
            let mut noise = noise;
            let bg = 50.0;
            let mut out = Vec::new();
            for e in 0..self.elements.len() {
                let mut meas = |v: f64| -> f64 {
                    match noise.as_mut() {
                        Some((rng, dwell)) => {
                            let gross = (v + bg) * *dwell;
                            let c = gross + gross.max(0.0).sqrt() * rng.normal();
                            c / *dwell - bg
                        }
                        None => v,
                    }
                };
                let host: Vec<f64> = (0..30).map(|_| meas(self.sens[e] * self.host[e])).collect();
                let mix: Vec<f64> = xs
                    .iter()
                    .map(|x| meas(self.sens[e] * ((1.0 - x) * self.host[e] * self.zoning[e] + x * self.incl[e])))
                    .collect();
                out.push(ChannelSignal {
                    element: self.elements[e].into(),
                    host,
                    host2: Vec::new(),
                    mix,
                    sensitivity: self.sens[e] / self.sens[1],
                    background_cps: bg,
                    sensitivity_rel_sd: 0.0,
                    dwell_s: 0.0,
                });
            }
            out
        }
        fn idx(&self, e: &str) -> usize {
            self.elements.iter().position(|x| *x == e).unwrap()
        }
    }

    fn input(channels: Vec<ChannelSignal>, host_amount: HostAmount, scale: Scale, host_standard: Option<(usize, Known)>) -> InclusionInput {
        InclusionInput {
            channels,
            dwell_s: 0.01,
            host_amount,
            scale,
            host_standard,
            host_rel_sd: 0.0,
            method: Method::HostInterval,
            host_after_inclusion: false,
            mc_runs: 0,
            melt: false,
        }
    }

    /// A fluid inclusion in quartz (Si only in the host) and a granitic melt in
    /// garnet, as in the plan's simulations.
    fn fluid() -> Sim {
        Sim {
            elements: vec!["Si", "Na", "K", "Rb", "Cu", "Pb"],
            host: vec![467_000.0, 30.0, 5.0, 0.01, 0.1, 0.05],
            incl: vec![0.0, 60_000.0, 20_000.0, 300.0, 1500.0, 400.0],
            sens: vec![9.0, 700.0, 600.0, 900.0, 500.0, 500.0],
            zoning: vec![1.0; 6],
        }
    }

    fn melt_in_garnet() -> Sim {
        Sim {
            elements: vec!["Si", "Al", "Na", "K", "Fe", "Mn", "Y", "Rb", "La", "Th", "Yb"],
            host: vec![173_000.0, 111_000.0, 60.0, 0.0, 264_000.0, 11_600.0, 300.0, 0.0, 0.02, 0.02, 30.0],
            incl: vec![340_000.0, 77_000.0, 26_000.0, 39_800.0, 12_400.0, 160.0, 18.0, 233.0, 25.0, 15.0, 1.6],
            sens: vec![9.0, 400.0, 700.0, 600.0, 8.0, 800.0, 900.0, 900.0, 600.0, 600.0, 600.0],
            zoning: vec![1.0; 11],
        }
    }

    fn assert_close(a: f64, b: f64, rel: f64, what: &str) {
        assert!((a - b).abs() <= rel * b.abs().max(1e-9), "{what}: {a} against {b}");
    }

    #[test]
    fn matrix_only_tracer_recovers_a_fluid_exactly() {
        let s = fluid();
        let xs = profile(17, 0.2);
        let true_x = xs.iter().sum::<f64>() / xs.len() as f64;
        let inp = input(
            s.signals(&xs, None),
            HostAmount::Reference { channel: s.idx("Si"), in_inclusion: Known::new(0.0, 0.0) },
            Scale::InternalStandard { channel: s.idx("Na"), in_inclusion: Known::new(60_000.0, 0.0) },
            Some((s.idx("Si"), Known::new(467_000.0, 0.0))),
        );
        let r = quantify(&inp).unwrap();
        for (e, el) in s.elements.iter().enumerate().skip(1) {
            assert_close(r.values[e].ppm, s.incl[e], 1e-9, el);
            assert_close(r.values[e].host_ppm.unwrap(), s.host[e], 1e-9, el);
        }
        assert_close(r.x.unwrap(), true_x, 1e-9, "x");
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    }

    #[test]
    fn detection_limit_by_hand() {
        // fluid in quartz, no noise: LOD of Pb from the counting formula
        let s = fluid();
        let xs = profile(17, 0.2);
        let inp = input(
            s.signals(&xs, None),
            HostAmount::Reference { channel: 0, in_inclusion: Known::new(0.0, 0.0) },
            Scale::InternalStandard { channel: 1, in_inclusion: Known::new(60_000.0, 0.0) },
            None,
        );
        let r = quantify(&inp).unwrap();
        let pb = s.idx("Pb");
        let xbar = xs.iter().sum::<f64>() / xs.len() as f64;
        let host_cps = s.sens[pb] * s.host[pb];
        let (bg, dw, nm, nh) = (50.0, 0.01, xs.len() as f64, 30.0);
        let rr = 1.0 - xbar;
        let var = (bg + rr * host_cps) / (dw * nm) + rr * rr * (bg + host_cps) / (dw * nh);
        let lod_cps = 3.29 * var.sqrt() + 2.71 / (nm * dw);
        // inclusion: Na cps per µg/g of Na at mean x is sens·x̄, so 1 cps of Pb is 1/(sens_Pb·x̄) µg/g
        let expected = lod_cps / (s.sens[pb] * xbar);
        assert_close(r.values[pb].lod, expected, 1e-9, "LOD Pb");
        assert!(!r.values[pb].below_lod);
    }

    #[test]
    fn two_internal_standards_and_known_x_recover_a_melt() {
        let s = melt_in_garnet();
        let xs = profile(17, 0.25);
        let true_x = xs.iter().sum::<f64>() / xs.len() as f64;
        let sig = s.signals(&xs, None);
        // Al known in the melt, K as internal standard (the garnet recipe)
        let two = input(
            sig.clone(),
            HostAmount::Reference { channel: s.idx("Al"), in_inclusion: Known::new(77_000.0, 0.0) },
            Scale::InternalStandard { channel: s.idx("K"), in_inclusion: Known::new(39_800.0, 0.0) },
            Some((s.idx("Si"), Known::new(173_000.0, 0.0))),
        );
        let r = quantify(&two).unwrap();
        for (e, el) in s.elements.iter().enumerate() {
            assert_close(r.values[e].ppm, s.incl[e], 1e-9, el);
        }
        assert_close(r.x.unwrap(), true_x, 1e-9, "x");
        // known x, internal standard Si (in host and melt)
        let kx = input(
            sig,
            HostAmount::KnownX { x: true_x, sd: 0.0 },
            Scale::InternalStandard { channel: s.idx("Si"), in_inclusion: Known::new(340_000.0, 0.0) },
            Some((s.idx("Si"), Known::new(173_000.0, 0.0))),
        );
        let r = quantify(&kx).unwrap();
        for (e, el) in s.elements.iter().enumerate() {
            assert_close(r.values[e].ppm, s.incl[e], 1e-9, el);
        }
    }

    #[test]
    fn sum_of_oxides_without_the_host_elements() {
        // melt in monazite: P, Ce, La, Th, Y are the host's and left out of the sum
        let s = Sim {
            elements: vec!["Ce", "P", "Si", "Al", "Na", "K", "Ca", "Rb", "La", "Th"],
            host: vec![240_000.0, 127_000.0, 4670.0, 0.0, 0.0, 0.0, 7150.0, 0.0, 120_000.0, 60_000.0],
            incl: vec![55.0, 350.0, 340_000.0, 77_000.0, 26_000.0, 39_800.0, 4360.0, 233.0, 25.0, 15.0],
            sens: vec![110.0, 25.0, 9.0, 400.0, 700.0, 600.0, 0.6, 900.0, 600.0, 600.0],
            zoning: vec![1.0; 10],
        };
        let incl_total: f64 = ["Si", "Al", "Na", "K", "Ca"]
            .iter()
            .map(|e| s.incl[s.idx(e)] / oxides::element_fraction(oxides::default_oxide(e).unwrap()).unwrap())
            .sum::<f64>()
            / 1e4;
        let inp = input(
            s.signals(&profile(17, 0.3), None),
            HostAmount::Reference { channel: s.idx("Ce"), in_inclusion: Known::new(55.0, 0.0) },
            Scale::OxideSum { total_wt: incl_total, sd_wt: 0.0, left_out: vec!["Ce".into(), "P".into(), "La".into(), "Th".into()] },
            None,
        );
        let r = quantify(&inp).unwrap();
        for e in ["Si", "Al", "Na", "K", "Ca", "Rb"] {
            assert_close(r.values[s.idx(e)].ppm, s.incl[s.idx(e)], 1e-9, e);
        }
        assert!(r.x.is_none());
    }

    #[test]
    fn sweep_fit_finds_the_local_host_of_a_zoned_garnet() {
        let mut s = melt_in_garnet();
        // the garnet around the inclusion has 20 % more Y and Yb than the host interval
        let (y, yb) = (s.idx("Y"), s.idx("Yb"));
        s.zoning[y] = 1.2;
        s.zoning[yb] = 1.2;
        let xs = profile(20, 0.6);
        let mut inp = input(
            s.signals(&xs, None),
            HostAmount::Reference { channel: s.idx("Al"), in_inclusion: Known::new(77_000.0, 0.0) },
            Scale::InternalStandard { channel: s.idx("K"), in_inclusion: Known::new(39_800.0, 0.0) },
            Some((s.idx("Si"), Known::new(173_000.0, 0.0))),
        );
        let interval = quantify(&inp).unwrap();
        // host interval: Y of the melt badly wrong, La untouched
        assert!(interval.values[s.idx("Y")].ppm > 3.0 * 18.0);
        assert_close(interval.values[s.idx("La")].ppm, 25.0, 1e-6, "La");
        inp.method = Method::SweepFit;
        let fit = quantify(&inp).unwrap();
        for e in ["Y", "Yb", "La", "Th", "Rb", "Na"] {
            assert_close(fit.values[s.idx(e)].ppm, s.incl[s.idx(e)], 1e-6, e);
        }
    }

    #[test]
    fn host_dominated_elements_fall_below_the_detection_limit() {
        // melt REE in monazite: La can't be had, Rb can
        let s = Sim {
            elements: vec!["Ce", "Si", "K", "Rb", "La"],
            host: vec![240_000.0, 4670.0, 0.0, 0.0, 120_000.0],
            incl: vec![55.0, 340_000.0, 39_800.0, 233.0, 25.0],
            sens: vec![110.0, 9.0, 600.0, 900.0, 600.0],
            zoning: vec![1.0; 5],
        };
        let mut rng = Rng::new(3);
        let mut inp = input(
            s.signals(&profile(17, 0.3), Some((&mut rng, 0.01))),
            HostAmount::Reference { channel: 0, in_inclusion: Known::new(55.0, 10.0) },
            Scale::InternalStandard { channel: 2, in_inclusion: Known::new(39_800.0, 2000.0) },
            None,
        );
        inp.host_rel_sd = 0.02;
        inp.mc_runs = 500;
        let r = quantify(&inp).unwrap();
        assert!(r.values[4].below_lod, "La {:?}", r.values[4]);
        assert!(r.values[4].host_share > 500.0, "share {}", r.values[4].host_share);
        assert!(r.values[3].host_share < 0.01);
        assert!(!r.values[3].below_lod, "Rb {:?}", r.values[3]);
        assert!((r.values[3].ppm / 233.0 - 1.0).abs() < 0.1);
    }

    #[test]
    fn monte_carlo_uncertainty_matches_repeated_measurements() {
        let s = fluid();
        let xs = profile(17, 0.05);
        let setup = |sig: Vec<ChannelSignal>, runs: usize| {
            let mut i = input(
                sig,
                HostAmount::Reference { channel: 0, in_inclusion: Known::new(0.0, 0.0) },
                Scale::InternalStandard { channel: 1, in_inclusion: Known::new(60_000.0, 0.0) },
                None,
            );
            i.mc_runs = runs;
            i
        };
        let mut rng = Rng::new(11);
        let mut found = Vec::new();
        for _ in 0..300 {
            let r = quantify(&setup(s.signals(&xs, Some((&mut rng, 0.01))), 0)).unwrap();
            found.push(r.values[3].ppm);
        }
        let mu = mean(&found);
        let real_sd = (found.iter().map(|v| (v - mu).powi(2)).sum::<f64>() / (found.len() - 1) as f64).sqrt();
        assert!((mu / 300.0 - 1.0).abs() < 0.05, "Rb mean {mu}");
        let one = quantify(&setup(s.signals(&xs, Some((&mut rng, 0.01))), 2000)).unwrap();
        let mc_sd = one.values[3].unc2s / 2.0;
        assert!((mc_sd / real_sd - 1.0).abs() < 0.25, "Monte Carlo {mc_sd} against repeated {real_sd}");
    }

    #[test]
    fn warnings_for_a_poor_setup() {
        let s = melt_in_garnet();
        let sig = s.signals(&profile(17, 0.25), None);
        // Fe as reference with its melt content: host and melt far less different in Fe/K? no; use Si (similar in both)
        let inp = input(
            sig.clone(),
            HostAmount::Reference { channel: s.idx("Si"), in_inclusion: Known::new(340_000.0, 0.0) },
            Scale::InternalStandard { channel: s.idx("Al"), in_inclusion: Known::new(77_000.0, 0.0) },
            None,
        );
        let r = quantify(&inp).unwrap();
        assert!(r.warnings.iter().any(|w| w.contains("similar in Si")), "{:?}", r.warnings);
        // a "tracer" that is in the inclusion too (Al taken as absent) gives negative Al
        let bad = input(
            sig,
            HostAmount::Reference { channel: s.idx("Al"), in_inclusion: Known::new(0.0, 0.0) },
            Scale::InternalStandard { channel: s.idx("K"), in_inclusion: Known::new(39_800.0, 0.0) },
            Some((s.idx("Si"), Known::new(173_000.0, 0.0))),
        );
        let r = quantify(&bad).unwrap();
        assert!(r.values[s.idx("Al")].ppm.abs() < 1e-6);
        assert!(r.values[s.idx("Si")].ppm < s.incl[s.idx("Si")] * 0.9);
        // an empty interval is an error, not a number
        let mut empty = inp.clone();
        empty.channels[0].mix.clear();
        assert!(quantify(&empty).is_err());
    }

    #[test]
    fn host_amount_scan_meets_the_result_and_swings_host_rich_elements() {
        let s = melt_in_garnet();
        let xs = profile(17, 0.25);
        let mut rng = Rng::new(7);
        let sig = s.signals(&xs, Some((&mut rng, 0.01)));
        for (amount, scale) in [
            (HostAmount::Reference { channel: s.idx("Al"), in_inclusion: Known::new(77_000.0, 3000.0) }, Scale::InternalStandard { channel: s.idx("K"), in_inclusion: Known::new(39_800.0, 2000.0) }),
            (HostAmount::KnownX { x: 0.1, sd: 0.01 }, Scale::InternalStandard { channel: s.idx("Si"), in_inclusion: Known::new(340_000.0, 0.0) }),
        ] {
            let mut inp = input(sig.clone(), amount, scale, Some((s.idx("Si"), Known::new(173_000.0, 0.0))));
            inp.mc_runs = 200;
            let r = quantify(&inp).unwrap();
            assert!(r.r_host_2s > 0.0 && r.r_host_2s < r.r_host, "R {} ± {}", r.r_host, r.r_host_2s);
            let scan = contents_at_host_amounts(&inp, &[r.r_host, 1.1 * r.r_host, f64::INFINITY]);
            for v in &r.values {
                assert_close(scan[0][v.channel], v.ppm, 1e-9, &v.element);
            }
            // Yb (garnet-rich) swings much more than Rb (melt only)
            let change = |e: &str| (scan[1][s.idx(e)] / scan[0][s.idx(e)] - 1.0).abs();
            assert!(change("Yb") > 5.0 * change("Rb"), "Yb {} Rb {}", change("Yb"), change("Rb"));
            assert!(scan[2].iter().all(|v| v.is_nan()));
        }
    }

    #[test]
    fn the_mixing_line_reads_inclusion_and_host() {
        let pts: Vec<(f64, f64)> = [0.05, 0.1, 0.2, 0.35, 0.5].iter().map(|x| (*x, (1.0 - x) * 0.02 + x * 25.0)).collect();
        let (incl, host, se) = mixing_line(&pts).unwrap();
        assert_close(incl, 25.0, 1e-9, "inclusion");
        assert!((host - 0.02).abs() < 1e-9);
        assert!(se < 1e-6);
        assert!(mixing_line(&pts[..2]).is_none());
    }
}
