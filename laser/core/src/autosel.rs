// SPDX-License-Identifier: GPL-3.0-or-later
//! Automatic selections, from the laser log or from the signal itself.

use crate::model::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug)]
pub struct AutoOptions {
    /// Seconds dropped after the laser fires: wash-in.
    pub crop_start_s: f64,
    /// Seconds dropped before the laser stops.
    pub crop_end_s: f64,
    /// Seconds dropped before a baseline starts: washout after a firing, or
    /// the settling at the start of a data file (each spot often is its own file).
    pub baseline_crop_start_s: f64,
    /// Seconds dropped between the end of a baseline and the next firing.
    pub baseline_crop_end_s: f64,
    /// Shortest sample selection kept, in seconds.
    pub min_seconds: f64,
    /// Shortest baseline kept, in seconds.
    pub min_baseline_s: f64,
}

impl Default for AutoOptions {
    fn default() -> Self {
        AutoOptions {
            crop_start_s: 3.0,
            crop_end_s: 1.0,
            baseline_crop_start_s: 2.0,
            baseline_crop_end_s: 2.0,
            min_seconds: 5.0,
            min_baseline_s: 3.0,
        }
    }
}

fn is_separator(c: char) -> bool {
    matches!(c, '_' | '-' | ' ' | '.')
}

/// Drop a run number from the front: "003_44069" and "001NIST610".
fn strip_run_prefix(label: &str) -> &str {
    let digits = label.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits >= 2 && digits < label.len() {
        let rest = &label[digits..];
        let next = rest.chars().next().unwrap_or('x');
        if is_separator(next) {
            let tail = rest.trim_start_matches(is_separator);
            // "003_44069": the run number is the shorter of two numbers.
            // "44069_1": here the material comes first, so keep the whole label.
            let numeric_tail = !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit());
            if numeric_tail && tail.len() <= digits {
                return label;
            }
            return tail;
        }
        if next.is_alphabetic() {
            return rest;
        }
    }
    label
}

/// The same, and a run number before a number that is a known reference
/// material goes too: "001_610" is NIST 610 (spot 1), not run 1 of "610".
fn strip_run_prefix_known<'a>(label: &'a str, known: &dyn Fn(&str) -> bool) -> &'a str {
    let digits = label.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits >= 1 && digits < label.len() {
        let rest = &label[digits..];
        if rest.chars().next().is_some_and(is_separator) {
            let tail = rest.trim_start_matches(is_separator);
            if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) && known(tail) {
                return tail;
            }
        }
    }
    strip_run_prefix(label)
}

fn split_tail_number(label: &str) -> Option<(&str, &str)> {
    let digits = label.chars().rev().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits == label.len() {
        return None;
    }
    let cut = label.len() - digits;
    Some((&label[..cut], &label[cut..]))
}

/// Work out sample groups from labels. A trailing run number is dropped only
/// where the labels show a series: "M44_1..M44_20" becomes M44 and
/// "m01..m86" becomes m, while "KM03-72" and "KM03-73" stay apart and
/// "NIST610" or "SYN27" keep their numbers.
pub fn group_names(labels: &[String]) -> Vec<String> {
    group_names_known(labels, &|_| false)
}

/// The same, and a series whose name is a known reference material (e.g.
/// "612_1", "612_2" for NIST 612) is grouped however few spots it has.
pub fn group_names_known(labels: &[String], known: &dyn Fn(&str) -> bool) -> Vec<String> {
    let stripped: Vec<&str> = labels.iter().map(|l| strip_run_prefix_known(l, known)).collect();
    let mut series: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for s in &stripped {
        if let Some((stem, number)) = split_tail_number(s) {
            let clean = stem.trim_end_matches(is_separator);
            series.entry(clean.to_string()).or_default().insert(number.to_string());
        }
    }
    stripped
        .iter()
        .map(|s| {
            if let Some((stem, _)) = split_tail_number(s) {
                let stem_clean = stem.trim_end_matches(is_separator);
                let distinct = series.get(stem_clean).map_or(0, BTreeSet::len);
                if !stem_clean.is_empty() {
                    let has_separator = stem.len() != stem_clean.len();
                    if (has_separator && distinct >= 3) || (!has_separator && distinct >= 5) || (has_separator && known(stem_clean)) {
                        return stem_clean.to_string();
                    }
                }
            }
            s.to_string()
        })
        .collect()
}

/// Name of the group that takes every spot whose name is not shared.
pub const GENERAL_GROUP: &str = "Samples";

/// Sample groups for new selections. Reference materials keep their own
/// group ("001_610" → "610"); a name more than one spot shares stays a group;
/// spots whose names are the same apart from the last number join ("KM03-72"
/// and "KM03-73" → "KM03", "Grt1" and "Grt2" → "Grt"); every other spot goes
/// into one general group instead of a group of its own.
pub fn sample_groups(labels: &[String], known: &dyn Fn(&str) -> bool) -> Vec<String> {
    let names = group_names_known(labels, known);
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for n in &names {
        *count.entry(n.as_str()).or_default() += 1;
    }
    let is_material = |i: usize| known(&names[i]) || known(strip_run_prefix_known(&labels[i], known));
    let single = |i: usize| !is_material(i) && count.get(names[i].as_str()).copied().unwrap_or(0) < 2;
    let stem_of = |i: usize| -> Option<String> {
        let s = strip_run_prefix_known(&labels[i], known);
        let (stem, _) = split_tail_number(s)?;
        let stem = stem.trim_end_matches(is_separator);
        (!stem.is_empty()).then(|| stem.to_string())
    };
    let mut stems: BTreeMap<String, usize> = BTreeMap::new();
    for i in (0..labels.len()).filter(|&i| single(i)) {
        if let Some(s) = stem_of(i) {
            *stems.entry(s).or_default() += 1;
        }
    }
    (0..labels.len())
        .map(|i| {
            if !single(i) {
                return names[i].clone();
            }
            match stem_of(i) {
                Some(s) if stems.get(&s).copied().unwrap_or(0) >= 2 => s,
                _ => GENERAL_GROUP.to_string(),
            }
        })
        .collect()
}

/// Median of the quiet sweeps of a stretch (below the firing threshold), the
/// background a firing stands on.
fn quiet_level(smooth: &[f64], range: std::ops::Range<usize>, threshold: f64) -> f64 {
    let mut quiet: Vec<f64> = smooth[range.clone()].iter().copied().filter(|v| v.is_finite() && *v <= threshold).collect();
    if quiet.is_empty() {
        return smooth[range].iter().copied().filter(|v| v.is_finite()).fold(f64::INFINITY, f64::min).max(0.0);
    }
    quiet.sort_by(f64::total_cmp);
    quiet[quiet.len() / 2]
}

/// The level above which a sweep still belongs to a firing: a third of the way
/// from the background up to the firing's median. Low signals (a sample next
/// to bright glasses) are measured against their own height, not the session's.
fn firing_level(smooth: &[f64], run: std::ops::Range<usize>, background: f64) -> f64 {
    let mut v: Vec<f64> = smooth[run].iter().copied().filter(|v| v.is_finite()).collect();
    if v.is_empty() {
        return f64::INFINITY;
    }
    v.sort_by(f64::total_cmp);
    let plateau = v[v.len() / 2];
    if plateau <= background {
        return f64::INFINITY;
    }
    background + (plateau - background) / 3.0
}

/// A firing's sweeps widened to where its signal really starts and ends
/// (never shortened, never beyond `floor..limit`).
fn widen(smooth: &[f64], run: std::ops::Range<usize>, floor: usize, limit: usize, level: f64) -> std::ops::Range<usize> {
    let (mut a, mut b) = (run.start, run.end);
    while a > floor && smooth[a - 1] > level {
        a -= 1;
    }
    while b < limit && smooth[b] > level {
        b += 1;
    }
    a..b
}

/// Selections from the laser log: one per firing, and baselines in the quiet
/// stretches between firings where sweeps were recorded.
pub fn from_log(session: &mut Session, opts: &AutoOptions) -> usize {
    let inputs = session.inputs.clone();
    if inputs.laser.is_empty() {
        return 0;
    }
    session.selections.clear();
    session.groups.clear();
    let baseline = session.ensure_group("Baseline", GroupKind::Baseline);
    let to_index = |unix: f64, offset: f64| unix + offset - inputs.epoch_unix;
    let offset = session.clock_offset_s;
    let labels: Vec<String> = inputs.laser.iter().map(|s| s.label.clone()).collect();
    let rms = session.rms.clone();
    let names = sample_groups(&labels, &|n| crate::project::material_for_name(&rms, n).is_some());
    let segments = inputs.segments();
    let smooth = box5(&total_beam(&inputs));
    let threshold = otsu_threshold(&smooth);
    let dt = inputs.sweep_seconds().max(1e-6);
    let ons: Vec<f64> = inputs.laser.iter().map(|s| to_index(s.on, offset)).collect();
    let mut count = 0;
    let mut firings: Vec<(f64, f64)> = Vec::new();
    // A log can repeat one name for many firings. Number those, so every
    // selection can be told apart in results and exports.
    let mut totals: BTreeMap<&str, usize> = BTreeMap::new();
    for l in &labels {
        *totals.entry(l.as_str()).or_default() += 1;
    }
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for (spot, name) in inputs.laser.iter().zip(&names) {
        let number = seen.entry(spot.label.as_str()).or_default();
        *number += 1;
        let unique = if totals.get(spot.label.as_str()).copied().unwrap_or(0) > 1 {
            format!("{}_{number}", spot.label)
        } else {
            spot.label.clone()
        };
        let on = to_index(spot.on, offset);
        let mut off = to_index(spot.off, offset);
        // Where the signal clearly goes on after the logged stop (a log that
        // stops early), the selection follows it: up to 5 s, never into the next firing.
        let run = inputs.range(on, off);
        if let Some(seg) = segments.iter().find(|g| g.contains(&run.start)).filter(|_| run.len() >= 3) {
            let next_on = ons.iter().copied().filter(|t| *t > on + dt).fold(f64::INFINITY, f64::min);
            let limit = inputs.range(f64::NEG_INFINITY, (off + 5.0).min(next_on)).end.min(seg.end);
            let background = quiet_level(&smooth, seg.clone(), threshold);
            let level = firing_level(&smooth, run.clone(), background);
            let wide = widen(&smooth, run.clone(), run.start, limit.max(run.end), level);
            if wide.end > run.end {
                off = inputs.time[wide.end - 1] + 0.5 * dt;
            }
        }
        firings.push((on, off));
        let start = on + opts.crop_start_s;
        let end = off - opts.crop_end_s;
        let range = inputs.range(start, end);
        if range.is_empty() || (range.len() as f64) * inputs.sweep_seconds() < opts.min_seconds {
            continue;
        }
        let group = session.ensure_group(if name.is_empty() { "Unnamed" } else { name }, GroupKind::Sample);
        let id = session.next_id();
        session.selections.push(Selection {
            id,
            group,
            label: unique,
            start,
            end,
            comment: String::new(),
            excluded: false,
            source: SelectionSource::LaserLog,
            laser_on: Some(on),
            is_ppm: None,
            cutouts: Vec::new(),
            is_unc_pct: None,
            x: spot.x.is_finite().then_some(spot.x),
            y: spot.y.is_finite().then_some(spot.y),
            spot_size: spot.spot_size.is_finite().then_some(spot.spot_size),
            inclusion: None,
        });
        count += 1;
    }
    for segment in segments {
        let seg_start = inputs.time[segment.start];
        let seg_end = inputs.time[segment.end - 1];
        // Quiet stretches inside this run of sweeps.
        let mut cursor = seg_start;
        let mut quiet = Vec::new();
        for (on, off) in &firings {
            if *off < seg_start || *on > seg_end {
                continue;
            }
            if *on > cursor {
                quiet.push((cursor, *on));
            }
            cursor = cursor.max(*off);
        }
        if cursor < seg_end {
            quiet.push((cursor, seg_end));
        }
        for (a, b) in quiet {
            let start = a + opts.baseline_crop_start_s;
            let end = b - opts.baseline_crop_end_s;
            if end - start >= opts.min_baseline_s {
                let id = session.next_id();
                session.selections.push(new_baseline(id, baseline, start, end, SelectionSource::LaserLog));
                count += 1;
            }
        }
    }
    session.sort_selections();
    count
}

fn new_baseline(id: u64, group: u64, start: f64, end: f64, source: SelectionSource) -> Selection {
    Selection {
        id,
        group,
        label: format!("Baseline {id}"),
        start,
        end,
        comment: String::new(),
        excluded: false,
        source,
        laser_on: None,
        is_ppm: None,
        cutouts: Vec::new(),
        is_unc_pct: None,
        x: None,
        y: None,
        spot_size: None,
        inclusion: None,
    }
}

/// Sum of all channels but mercury, per sweep.
pub fn total_beam(inputs: &Inputs) -> Vec<f64> {
    let mut total = vec![0.0; inputs.time.len()];
    for c in &inputs.channels {
        if c.isotope.as_ref().is_some_and(|i| i.element == "Hg") {
            continue;
        }
        for (t, v) in total.iter_mut().zip(&c.values) {
            if v.is_finite() {
                *t += v;
            }
        }
    }
    total
}

/// Five-point box smoothing.
pub fn box5(values: &[f64]) -> Vec<f64> {
    let n = values.len();
    (0..n)
        .map(|i| {
            let a = i.saturating_sub(2);
            let b = (i + 3).min(n);
            values[a..b].iter().sum::<f64>() / (b - a) as f64
        })
        .collect()
}

/// Otsu's threshold on log10 values: the split between quiet and firing sweeps.
pub fn otsu_threshold(values: &[f64]) -> f64 {
    let logs: Vec<f64> = values
        .iter()
        .filter(|v| v.is_finite())
        .map(|v| (v.max(0.0) + 1.0).log10())
        .collect();
    if logs.is_empty() {
        return 0.0;
    }
    let lo = logs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if hi <= lo {
        return 10f64.powf(hi);
    }
    const BINS: usize = 128;
    let mut hist = [0usize; BINS];
    for v in &logs {
        let b = (((v - lo) / (hi - lo)) * (BINS as f64 - 1.0)) as usize;
        hist[b] += 1;
    }
    let total = logs.len() as f64;
    let sum_all: f64 = hist.iter().enumerate().map(|(i, h)| i as f64 * *h as f64).sum();
    let (mut w0, mut sum0, mut best, mut split) = (0.0, 0.0, -1.0, 0usize);
    for (i, h) in hist.iter().enumerate() {
        w0 += *h as f64;
        if w0 == 0.0 || w0 == total {
            continue;
        }
        sum0 += i as f64 * *h as f64;
        let w1 = total - w0;
        let m0 = sum0 / w0;
        let m1 = (sum_all - sum0) / w1;
        let between = w0 * w1 * (m0 - m1) * (m0 - m1);
        if between > best {
            best = between;
            split = i;
        }
    }
    10f64.powf(lo + (split as f64 + 0.5) / BINS as f64 * (hi - lo))
}

/// Selections from the signal: runs above a threshold found from the data,
/// named after the source file. Used when there is no laser log.
pub fn from_signal(session: &mut Session, opts: &AutoOptions) -> usize {
    let inputs = session.inputs.clone();
    if inputs.time.is_empty() {
        return 0;
    }
    session.selections.clear();
    session.groups.clear();
    let baseline = session.ensure_group("Baseline", GroupKind::Baseline);
    let smooth = box5(&total_beam(&inputs));
    let threshold = otsu_threshold(&smooth);
    let dt = inputs.sweep_seconds().max(1e-6);
    let min_sweeps = (opts.min_seconds / dt) as usize;
    let mut found: Vec<(usize, usize, usize)> = Vec::new();
    for segment in inputs.segments() {
        let mut i = segment.start;
        while i < segment.end {
            if smooth[i] > threshold {
                let start = i;
                while i < segment.end && smooth[i] > threshold {
                    i += 1;
                }
                if i - start >= min_sweeps {
                    found.push((segment.start, start, i));
                }
            } else {
                i += 1;
            }
        }
    }
    // The threshold is the session's: widen each run to its own level, so a low
    // signal next to bright glasses keeps its whole length, and join runs that meet.
    let mut widened: Vec<(usize, usize, usize)> = Vec::new();
    for (k, (seg_start, start, end)) in found.iter().enumerate() {
        let seg = inputs.segments().into_iter().find(|g| g.start == *seg_start).unwrap_or(*seg_start..*end);
        let floor = match widened.last() {
            Some((s0, _, e0)) if s0 == seg_start => *e0,
            _ => seg.start,
        };
        let limit = match found.get(k + 1) {
            Some((s1, a1, _)) if s1 == seg_start => *a1,
            _ => seg.end,
        };
        let background = quiet_level(&smooth, seg.clone(), threshold);
        // the level comes from the run itself, so widen until it settles
        let mut wide = *start..*end;
        for _ in 0..8 {
            let level = firing_level(&smooth, wide.clone(), background);
            let next = widen(&smooth, wide.clone(), floor, limit, level);
            if next == wide {
                break;
            }
            wide = next;
        }
        match widened.last_mut() {
            Some((s0, _, e0)) if s0 == seg_start && wide.start <= *e0 => *e0 = wide.end.max(*e0),
            _ => widened.push((*seg_start, wide.start, wide.end)),
        }
    }
    let found = widened;
    // Name each run after its source file; a file with several runs gets
    // numbered labels.
    let file_of = |sweep: usize| -> Option<&SourceFile> {
        session
            .files
            .iter()
            .find(|f| sweep >= f.first_sweep && sweep < f.first_sweep + f.n_sweeps)
    };
    let labels: Vec<String> = found
        .iter()
        .enumerate()
        .map(|(k, (_, start, _))| file_of(*start).map_or_else(|| format!("Spot {}", k + 1), |f| f.label.clone()))
        .collect();
    let rms = session.rms.clone();
    let names = sample_groups(&labels, &|n| crate::project::material_for_name(&rms, n).is_some());
    let mut count = 0;
    let mut last_end_time: Option<(usize, f64)> = None;
    for (k, (seg_start, start, end)) in found.iter().enumerate() {
        let rise = inputs.time[*start];
        let fall = inputs.time[*end - 1];
        let group = session.ensure_group(&names[k], GroupKind::Sample);
        let id = session.next_id();
        session.selections.push(Selection {
            id,
            group,
            label: labels[k].clone(),
            start: rise + opts.crop_start_s,
            end: fall - opts.crop_end_s,
            comment: String::new(),
            excluded: false,
            source: SelectionSource::Signal,
            laser_on: None,
            is_ppm: None,
            cutouts: Vec::new(),
            is_unc_pct: None,
            x: None,
            y: None,
            spot_size: None,
            inclusion: None,
        });
        count += 1;
        let a = match last_end_time {
            Some((seg, t)) if seg == *seg_start => t,
            _ => inputs.time[*seg_start],
        } + opts.baseline_crop_start_s;
        let b = rise - opts.baseline_crop_end_s;
        if b - a >= opts.min_baseline_s {
            let id = session.next_id();
            session.selections.push(new_baseline(id, baseline, a, b, SelectionSource::Signal));
            count += 1;
        }
        last_end_time = Some((*seg_start, fall));
    }
    session.sort_selections();
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn element_names_group_into_series() {
        let l = labels(&["M44_1", "M44_2", "M44_10", "MBA_1", "MBA_2", "MBA-7", "SYN27_1", "SYN27_2", "SYN27_3"]);
        let g = group_names(&l);
        assert_eq!(g[0], "M44");
        assert_eq!(g[2], "M44");
        assert_eq!(g[3], "MBA");
        assert_eq!(g[6], "SYN27");
    }

    #[test]
    fn log_comments_keep_material_names_and_series_collapse() {
        let mut l = labels(&["M44", "MBA", "SYN27"]);
        for i in 1..=12 {
            l.push(format!("m{i:02}"));
        }
        let g = group_names(&l);
        assert_eq!(g[0], "M44");
        assert_eq!(g[2], "SYN27");
        assert_eq!(g[3], "m");
        assert_eq!(g[14], "m");
    }

    #[test]
    fn agilent_run_prefixes_are_dropped() {
        let l = labels(&["001NIST610", "003_44069", "016KM03-72", "017KM03-73", "006Weinsberg", "44069_1", "44069_2", "44069_3"]);
        let g = group_names(&l);
        assert_eq!(g[5], "44069");
        assert_eq!(g[7], "44069");
        assert_eq!(g[0], "NIST610");
        assert_eq!(g[1], "44069");
        assert_eq!(g[2], "KM03-72");
        assert_eq!(g[3], "KM03-73");
        assert_eq!(g[4], "Weinsberg");
    }

    #[test]
    fn glass_spots_group_even_when_few() {
        let l = labels(&["001_612_1", "002_612_2", "003_BCR2", "004GA1_1_1", "005GA1_1_2", "024_612_1", "025_612_2"]);
        let g = group_names_known(&l, &|n| n == "612");
        assert_eq!(g[0], "612");
        assert_eq!(g[1], "612");
        assert_eq!(g[6], "612");
        assert_eq!(g[2], "BCR2");
        let plain = group_names(&l);
        assert_eq!(plain[0], "612_1", "unchanged without the reference list");
    }

    #[test]
    fn run_number_before_a_glass_number_goes() {
        let rms = crate::refmat::builtin(&Default::default());
        let known = |n: &str| rms.iter().any(|m| m.matches_label(n));
        let l = labels(&["001_610", "002_610", "003_612", "004_GA1", "005_610", "006-610", "007_44069", "12_15"]);
        let g = group_names_known(&l, &known);
        for i in [0, 1, 4, 5] {
            assert_eq!(g[i], "610", "{}", l[i]);
        }
        assert_eq!(g[2], "612");
        assert_eq!(g[3], "GA1");
        assert_eq!(g[6], "44069");
        assert_eq!(g[7], "12_15", "a number that is no material stays");
        assert!(rms.iter().find(|m| m.matches_label(&g[0])).is_some_and(|m| m.name == "NIST610"));
    }

    #[test]
    fn single_names_go_to_one_general_group() {
        let rms = crate::refmat::builtin(&Default::default());
        let known = |n: &str| crate::project::material_for_name(&rms, n).is_some();
        let l = labels(&[
            "001_610", "002_BCR2", "003_KM03-72", "004_KM03-73", "005_Weinsberg", "006_Grt1", "007_Grt2", "008_Zone", "009_X17",
            "010_GA1_1", "011_GA1_2", "012_GA1_3", "013_Rim", "014_Rim", "015_612_1",
        ]);
        let g = sample_groups(&l, &known);
        assert_eq!(g[0], "610");
        assert_eq!(g[1], "BCR2", "a material stays even alone");
        assert_eq!(g[2], "KM03");
        assert_eq!(g[3], "KM03");
        assert_eq!(g[4], GENERAL_GROUP);
        assert_eq!(g[5], "Grt");
        assert_eq!(g[6], "Grt");
        assert_eq!(g[7], GENERAL_GROUP);
        assert_eq!(g[8], GENERAL_GROUP, "a number alone makes no series");
        assert_eq!(&g[9..12], &["GA1", "GA1", "GA1"]);
        assert_eq!(g[12], "Rim", "a repeated name is a group");
        assert_eq!(g[13], "Rim");
        assert_eq!(g[14], "612");
    }

    /// 0.25 s sweeps; bright glass spots (1e6) and one faint, fading sample
    /// spot (from 3e4 down to 3e3 over 40 s) on a background of 100.
    fn faint_after_bright() -> (Session, (f64, f64)) {
        let time: Vec<f64> = (0..2400).map(|i| i as f64 * 0.25).collect();
        let mut values = vec![100.0; time.len()];
        let fire = |values: &mut Vec<f64>, a: f64, b: f64, f: &dyn Fn(f64) -> f64| {
            for (i, t) in time.iter().enumerate() {
                if *t >= a && *t < b {
                    values[i] = f((t - a) / (b - a));
                }
            }
        };
        for k in 0..4 {
            let a = 20.0 + k as f64 * 60.0;
            fire(&mut values, a, a + 40.0, &|_| 1e6);
        }
        let faint = (280.0, 320.0);
        fire(&mut values, faint.0, faint.1, &|x| 3e4 * 10f64.powf(-x));
        let inputs = Inputs {
            epoch_unix: 0.0,
            time,
            channels: vec![InputChannel { name: "Si29".into(), isotope: parse_isotope("Si29"), values }],
            laser: Vec::new(),
            warnings: Vec::new(),
        };
        (Session::new("t", SessionSource::Files { paths: Vec::new(), laser_log: None }, inputs, Vec::new()), faint)
    }

    #[test]
    fn the_new_usgs_glasses_are_told_apart() {
        let rms = crate::refmat::builtin(&Default::default());
        let of = |n: &str| crate::project::material_for_name(&rms, n).map(|m| m.name.clone());
        for (label, name) in [("GSD-1G", "GSD-1G"), ("GSD2G", "GSD-2G"), ("GSE-2G", "GSE-2G"), ("GSC2G", "GSC-2G"), ("SyMP-1G", "SyMP-1G"), ("GSD2", "GSD-2G"), ("GSE2", "GSE-2G")] {
            assert_eq!(of(label).as_deref(), Some(name), "{label}");
        }
        let gsd2 = rms.iter().find(|m| m.name == "GSD-2G").unwrap();
        assert!(gsd2.get("Si").is_some_and(|v| (v.value - 261_022.0).abs() < 50.0), "SiO2 55.84 wt% as Si");
        let l = labels(&["001_GSD2G_1", "002_GSD2G_2", "003_GSE2G"]);
        let g = sample_groups(&l, &|n| crate::project::material_for_name(&rms, n).is_some());
        assert_eq!(g, ["GSD2G", "GSD2G", "GSE2G"]);
    }

    #[test]
    fn a_faint_spot_keeps_its_whole_signal() {
        let (mut s, faint) = faint_after_bright();
        let opts = AutoOptions { crop_start_s: 0.0, crop_end_s: 0.0, ..Default::default() };
        from_signal(&mut s, &opts);
        let spots: Vec<&Selection> = s.selections.iter().filter(|x| s.group_of(x).is_some_and(|g| g.kind != GroupKind::Baseline)).collect();
        assert_eq!(spots.len(), 5);
        let last = spots.iter().max_by(|a, b| a.start.total_cmp(&b.start)).unwrap();
        assert!((last.start - faint.0).abs() < 1.0, "{}", last.start);
        assert!(last.end > faint.1 - 3.0, "the fading end is kept: {} of {}", last.end, faint.1);
    }

    #[test]
    fn a_log_that_stops_early_does_not_cut_the_signal() {
        let (s0, _) = faint_after_bright();
        let mut inputs = (*s0.inputs).clone();
        for k in 0..4 {
            let on = 20.0 + k as f64 * 60.0;
            // the log says each firing stopped 4 s before the signal did
            inputs.laser.push(LaserSpot { label: format!("610_{k}"), on, off: on + 36.0, x: 0.0, y: 0.0, spot_size: 50.0, rep_rate: 10.0, fluence: 3.0 });
        }
        let mut s = Session::new("t", SessionSource::Files { paths: Vec::new(), laser_log: None }, inputs, Vec::new());
        let opts = AutoOptions { crop_start_s: 0.0, crop_end_s: 0.0, ..Default::default() };
        from_log(&mut s, &opts);
        let spots: Vec<&Selection> = s.selections.iter().filter(|x| x.source == SelectionSource::LaserLog && s.group_of(x).is_some_and(|g| g.kind != GroupKind::Baseline)).collect();
        assert_eq!(spots.len(), 4);
        for (k, sel) in spots.iter().enumerate() {
            let end = 20.0 + k as f64 * 60.0 + 40.0;
            assert!((sel.end - end).abs() < 0.6, "spot {k} ends at {} (signal {end})", sel.end);
        }
    }

    #[test]
    fn a_code_of_the_lab_list_is_recognised_when_the_data_is_loaded() {
        let (s0, _) = faint_after_bright();
        let mut inputs = (*s0.inputs).clone();
        for k in 0..4 {
            let on = 20.0 + k as f64 * 60.0;
            inputs.laser.push(LaserSpot { label: format!("00{k}_GP15"), on, off: on + 40.0, x: 0.0, y: 0.0, spot_size: 50.0, rep_rate: 10.0, fluence: 3.0 });
        }
        // the lab list: SyMP-1G with the code GP15 added by hand
        let mut rms = crate::refmat::builtin(&Default::default());
        rms.iter_mut().find(|m| m.name == "SyMP-1G").unwrap().aliases.push("GP15".into());
        let mut s = Session::new("t", SessionSource::Files { paths: Vec::new(), laser_log: None }, inputs.clone(), rms);
        from_log(&mut s, &AutoOptions::default());
        let g = s.groups.iter().find(|g| g.kind != GroupKind::Baseline).unwrap();
        assert_eq!((g.name.as_str(), g.rm.as_deref(), g.kind), ("GP15", Some("SyMP-1G"), GroupKind::ReferenceMaterial));
        // with the built-in list alone the code means nothing
        let mut s = Session::new("t", SessionSource::Files { paths: Vec::new(), laser_log: None }, inputs, crate::refmat::builtin(&Default::default()));
        from_log(&mut s, &AutoOptions::default());
        assert!(s.groups.iter().all(|g| g.rm.is_none()));
    }

    #[test]
    fn threshold_separates_two_levels() {
        let mut v = vec![100.0; 100];
        v.extend(vec![100000.0; 100]);
        let t = otsu_threshold(&v);
        assert!(t > 100.0 && t < 100000.0, "{t}");
    }
}
