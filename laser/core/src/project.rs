// SPDX-License-Identifier: GPL-3.0-or-later
//! Opening data and saving sessions. A session file is readable JSON holding
//! decisions only. Raw files stay where they are, referenced by path and hash,
//! and are checked again when the session is opened.

use crate::autosel::{from_log, from_signal, AutoOptions};
use crate::geochron::DecayConstants;
use crate::io;
use crate::model::*;
use crate::refmat;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Build a new session from files or folders: read everything, line up the
/// clocks and make selections.
pub fn session_from_paths(paths: &[PathBuf], log_override: Option<&Path>) -> Result<Session, String> {
    session_from_paths_with(paths, log_override, &[])
}

/// [`session_from_paths`] with a reference-material list of the lab (its codes and
/// names are recognised in the spot names right away); empty: the built-in list.
pub fn session_from_paths_with(paths: &[PathBuf], log_override: Option<&Path>, lab_rms: &[refmat::ReferenceMaterial]) -> Result<Session, String> {
    let gathered = io::gather(paths);
    let log_path = log_override.map(Path::to_path_buf).or(gathered.laser_log);
    let imported = io::import_files(&gathered.ms_files, log_path.as_deref())?;
    let name = paths
        .first()
        .and_then(|p| p.file_name())
        .map_or_else(|| "New session".to_string(), |n| n.to_string_lossy().to_string());
    let source = SessionSource::Files {
        paths: gathered.ms_files.iter().map(|p| p.display().to_string()).collect(),
        laser_log: log_path.as_ref().map(|p| p.display().to_string()),
    };
    let rms = if lab_rms.is_empty() { refmat::builtin(&DecayConstants::default()) } else { lab_rms.to_vec() };
    let mut session = Session::new(&name, source, imported.inputs, rms);
    session.files = imported.files;
    session.laser_log_file = imported.laser_log_file;
    if let Some(fit) = &imported.clock {
        session.clock_offset_s = fit.offset_s;
        session.clock_note = format!(
            "Found automatically: laser-on signal stands {:.2} decades above the rest; {:.0} % of firings fall on recorded sweeps.",
            fit.contrast,
            fit.coverage * 100.0
        );
    }
    session.settings.upb.beam = if session.inputs.laser.is_empty() {
        BeamMethod::SignalJump
    } else {
        BeamMethod::LaserLog
    };
    auto_select(&mut session, &AutoOptions::default());
    session.apply_defaults();
    Ok(session)
}

/// Make selections from the log when there is one, else from the signal.
pub fn auto_select(session: &mut Session, options: &AutoOptions) -> usize {
    if session.inputs.laser.is_empty() {
        from_signal(session, options)
    } else {
        from_log(session, options)
    }
}

/// Replace selections with a table of `kind,label,group,start,end`, for example
/// exported from another program, so both can be compared on the same windows.
/// Kind is "baseline" or anything else for an analysis. Start and end are clock
/// times like 2025-01-21 13:14:26.276 on the mass spectrometer's clock, or
/// seconds of index time. Returns the number of selections made.
pub fn apply_selection_table(session: &mut Session, text: &str) -> Result<usize, String> {
    let inputs = session.inputs.clone();
    let mut rows = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cells: Vec<&str> = line.split(',').map(str::trim).collect();
        if cells.len() < 5 {
            return Err(format!("Line {}: expected kind, label, group, start and end.", index + 1));
        }
        let read = |v: &str| v.parse::<f64>().ok().or_else(|| io::parse_iso(v).map(|t| t - inputs.epoch_unix));
        let (Some(start), Some(end)) = (read(cells[3]), read(cells[4])) else {
            if index == 0 {
                continue;
            }
            return Err(format!("Line {}: can't read the times \"{}\" and \"{}\".", index + 1, cells[3], cells[4]));
        };
        rows.push((cells[0].eq_ignore_ascii_case("baseline"), cells[1].to_string(), cells[2].to_string(), start, end));
    }
    if rows.is_empty() {
        return Err("The table has no selections.".to_string());
    }
    let windows = rows
        .into_iter()
        .map(|(baseline, label, group, start, end)| Window { baseline, label, group, start, end })
        .collect();
    Ok(apply_windows(session, windows))
}

/// One selection window, in index time.
pub struct Window {
    pub baseline: bool,
    pub label: String,
    pub group: String,
    pub start: f64,
    pub end: f64,
}

/// Replace all selections with these windows, matching each analysis to its laser firing.
pub fn apply_windows(session: &mut Session, windows: Vec<Window>) -> usize {
    let inputs = session.inputs.clone();
    let offset = session.clock_offset_s;
    let firing_on: Vec<f64> = inputs.laser.iter().map(|s| s.on + offset - inputs.epoch_unix).collect();
    session.selections.clear();
    let count = windows.len();
    for w in windows {
        let kind = if w.baseline { GroupKind::Baseline } else { GroupKind::Sample };
        let group = session.ensure_group(if w.baseline { "Baseline" } else { &w.group }, kind);
        let id = session.next_id();
        // The firing this analysis belongs to started shortly before or just after its start.
        let laser_on = if w.baseline {
            None
        } else {
            firing_on
                .iter()
                .copied()
                .min_by(|a, b| (a - w.start).abs().total_cmp(&(b - w.start).abs()))
                .filter(|on| (on - w.start).abs() < 30.0)
        };
        session.selections.push(Selection {
            id,
            group,
            label: w.label,
            start: w.start,
            end: w.end,
            comment: String::new(),
            excluded: false,
            source: SelectionSource::Manual,
            laser_on,
            is_ppm: None,
            cutouts: Vec::new(),
            is_unc_pct: None,
            x: None,
            y: None,
            spot_size: None,
            inclusion: None,
        });
    }
    session.sort_selections();
    count
}

/// Internal-standard values per selection from a table of label and ppm.
/// Returns how many selections got a value, and labels that matched nothing.
/// Internal-standard values per selection from a table of selection label and
/// value, matched by exact label; `to_ppm` turns the table's unit into element ppm.
pub fn apply_is_table(session: &mut Session, text: &str) -> Result<(usize, Vec<String>), String> {
    apply_is_table_in(session, text, 1.0)
}

/// What reading the reference materials' internal-standard values did.
#[derive(Clone, Debug, Default)]
pub struct ReadIs {
    /// The internal-standard element.
    pub element: String,
    /// Groups that now use the accepted value: (group, value in µg/g).
    pub set: Vec<(String, f64)>,
    /// Groups linked to a reference material by name: (group, material).
    pub linked: Vec<(String, String)>,
    /// Spots of those groups whose own typed value was removed.
    pub spots_cleared: usize,
    /// Reference-material groups whose material has no value for the element.
    pub without: Vec<String>,
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// The reference material a group name stands for: by name or alternative
/// name, or for a glass also without its trailing "G" ("BCR2" for BCR-2G).
pub fn material_for_name<'a>(rms: &'a [crate::refmat::ReferenceMaterial], name: &str) -> Option<&'a crate::refmat::ReferenceMaterial> {
    let wanted = squash(name);
    if wanted.is_empty() {
        return None;
    }
    rms.iter().find(|m| m.matches_label(name)).or_else(|| {
        rms.iter().find(|m| {
            m.matrix.eq_ignore_ascii_case("glass")
                && std::iter::once(&m.name).chain(m.aliases.iter()).any(|n| {
                    let n = squash(n);
                    n.len() > 2 && n.strip_suffix('g') == Some(wanted.as_str())
                })
        })
    })
}

/// What recognising reference materials in a laser session's group names did.
#[derive(Clone, Debug, Default)]
pub struct Recognised {
    /// Groups made reference materials: (group, material).
    pub linked: Vec<(String, String)>,
    /// Groups of one material joined: (group taken in, group it joined).
    pub joined: Vec<(String, String)>,
}

/// Recognises reference materials in a laser session's group names again,
/// with the current list: a group named like a material (also "001_610",
/// "612_3" or "BCR2") without a material gets it; groups of the same
/// material whose names differ only by run or spot numbers ("001_610",
/// "002_610") are joined into one, named like the material's label ("610").
/// Groups with a material chosen by hand keep it.
pub fn recognise_references(session: &mut Session) -> Recognised {
    let mut out = Recognised::default();
    let rms = session.rms.clone();
    let known = |n: &str| rms.iter().any(|m| m.matches_label(n));
    let canonical = |name: &str| crate::autosel::group_names_known(&[name.to_string()], &known).remove(0);
    for g in session.groups.iter_mut().filter(|g| g.kind != GroupKind::Baseline && g.rm.is_none()) {
        let c = canonical(&g.name);
        if let Some(m) = material_for_name(&rms, &c).or_else(|| material_for_name(&rms, &g.name)) {
            g.rm = Some(m.name.clone());
            g.kind = GroupKind::ReferenceMaterial;
            out.linked.push((g.name.clone(), m.name.clone()));
        }
    }
    // join groups of one material that only differ by numbers
    let groups: Vec<(u64, String, Option<String>, String)> = session
        .groups
        .iter()
        .filter(|g| g.kind == GroupKind::ReferenceMaterial)
        .map(|g| (g.id, g.name.clone(), g.rm.clone(), canonical(&g.name)))
        .collect();
    let mut seen: Vec<(Option<String>, String, u64)> = Vec::new();
    let mut joins: Vec<(u64, u64)> = Vec::new();
    // a group already called by the short name is the one the others join
    let mut order = groups.clone();
    order.sort_by_key(|g| g.1 != g.3);
    for (id, _, rm, c) in &order {
        match seen.iter().find(|s| s.0 == *rm && s.1 == *c) {
            Some(s) => joins.push((*id, s.2)),
            None => seen.push((rm.clone(), c.clone(), *id)),
        }
    }
    if joins.is_empty() {
        return out;
    }
    let name_of = |id: u64, s: &Session| s.group(id).map_or(String::new(), |g| g.name.clone());
    for (from, into) in &joins {
        out.joined.push((name_of(*from, session), String::new()));
        for s in session.selections.iter_mut().filter(|s| s.group == *from) {
            s.group = *into;
        }
        let te = &mut session.settings.te;
        if te.primary_group == Some(*from) {
            te.primary_group = Some(*into);
        }
        for g in te.channel_group.values_mut() {
            if *g == *from {
                *g = *into;
            }
        }
        if session.settings.upb.primary_group == Some(*from) {
            session.settings.upb.primary_group = Some(*into);
        }
    }
    let gone: Vec<u64> = joins.iter().map(|j| j.0).collect();
    session.groups.retain(|g| !gone.contains(&g.id));
    // the group the others joined gets the short name
    for (_, into) in &joins {
        if let Some(c) = groups.iter().find(|g| g.0 == *into).map(|g| g.3.clone()) {
            if let Some(g) = session.groups.iter_mut().find(|g| g.id == *into) {
                g.name = c;
            }
        }
    }
    for (k, (_, into)) in joins.iter().enumerate() {
        out.joined[k].1 = name_of(*into, session);
    }
    out
}

/// Internal-standard contents of the reference materials from their accepted
/// values: every group whose material has a value for the internal-standard
/// element uses it (a typed group value, a sum of oxides and the spots' own
/// values are removed). With `link`, groups without a material whose name
/// stands for one in the list are made reference materials first.
pub fn read_reference_is(session: &mut Session, link: bool) -> Result<ReadIs, String> {
    let element = session
        .settings
        .te
        .is_channel
        .as_ref()
        .and_then(|n| session.inputs.channel_index(n))
        .and_then(|i| session.inputs.channels[i].isotope.as_ref().map(|x| x.element.clone()))
        .ok_or_else(|| "Choose the internal-standard channel first.".to_string())?;
    let mut out = ReadIs { element: element.clone(), ..Default::default() };
    if link {
        let rms = session.rms.clone();
        for g in session.groups.iter_mut().filter(|g| g.kind != GroupKind::Baseline && g.rm.is_none()) {
            if let Some(m) = material_for_name(&rms, &g.name) {
                g.rm = Some(m.name.clone());
                g.kind = GroupKind::ReferenceMaterial;
                out.linked.push((g.name.clone(), m.name.clone()));
            }
        }
    }
    let mut ids = Vec::new();
    for g in session.groups.iter().filter(|g| g.kind != GroupKind::Baseline) {
        let Some(m) = session.rm_of(g.id) else { continue };
        match m.get(&element).map(|v| v.value).filter(|v| *v > 0.0) {
            Some(v) => {
                ids.push(g.id);
                out.set.push((g.name.clone(), v));
            }
            None if g.kind == GroupKind::ReferenceMaterial => out.without.push(g.name.clone()),
            None => {}
        }
    }
    for g in session.groups.iter_mut().filter(|g| ids.contains(&g.id)) {
        g.is_ppm = None;
        g.oxide_total = None;
    }
    for s in session.selections.iter_mut().filter(|s| ids.contains(&s.group) && s.inclusion.is_none()) {
        if s.is_ppm.take().is_some() {
            out.spots_cleared += 1;
        }
    }
    Ok(out)
}

/// Switches a group between one internal-standard value for all its spots and
/// a value of their own for each spot. To each spot: every spot without its
/// own value gets the value it has now (`inherited`, by selection id: the
/// group's typed or accepted value, or its sum of oxides), else 100 000.
/// Back to the group: every spot's own value is removed. Inclusion analyses
/// keep theirs. Returns how many spots changed.
pub fn set_each_spot_is(session: &mut Session, group: u64, each: bool, inherited: &std::collections::BTreeMap<u64, Option<f64>>) -> usize {
    let mut n = 0;
    for s in session.selections.iter_mut().filter(|s| s.group == group && s.inclusion.is_none()) {
        if each {
            if s.is_ppm.is_none() {
                s.is_ppm = Some(inherited.get(&s.id).copied().flatten().unwrap_or(100000.0));
                n += 1;
            }
        } else if s.is_ppm.take().is_some() {
            s.is_unc_pct = None;
            n += 1;
        }
    }
    n
}

pub fn apply_is_table_in(session: &mut Session, text: &str, to_ppm: f64) -> Result<(usize, Vec<String>), String> {
    let mut applied = 0;
    let mut unmatched = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        let cells: Vec<&str> = line.split([',', ';', '\t']).map(str::trim).collect();
        if cells.len() < 2 {
            return Err(format!("Line {}: expected a selection label and a value.", index + 1));
        }
        let Ok(value) = cells[1].parse::<f64>() else {
            if index == 0 {
                continue;
            }
            return Err(format!("Line {}: \"{}\" is not a number.", index + 1, cells[1]));
        };
        let mut found = false;
        for s in session.selections.iter_mut().filter(|s| s.label == cells[0]) {
            s.is_ppm = Some(value * to_ppm);
            found = true;
            applied += 1;
        }
        if !found {
            unmatched.push(cells[0].to_string());
        }
    }
    Ok((applied, unmatched))
}

pub fn save_session(session: &Session, path: &Path) -> Result<(), String> {
    let mut copy = session.clone();
    copy.software_version = crate::VERSION.to_string();
    let text = serde_json::to_string_pretty(&copy).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Result of opening a saved session.
pub struct Loaded {
    pub session: Session,
    /// Files whose contents no longer match their recorded hash, or that are gone.
    pub changed_files: Vec<String>,
}

pub fn load_session(path: &Path) -> Result<Loaded, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let session: Session =
        serde_json::from_str(&text).map_err(|e| format!("This is not a readable session file: {e}"))?;
    let mut dirs = Vec::new();
    if let Some(d) = path.parent() {
        dirs.push(d.to_path_buf());
        if let Some(up) = d.parent() {
            dirs.push(up.to_path_buf());
        }
    }
    reopen_session(session, &dirs)
}

/// Re-reads the raw data of a deserialised session. Files that are no longer
/// where the session says are looked for in `search_dirs` (same relative
/// place, or anywhere below with the same name and contents).
pub fn reopen_session(mut session: Session, search_dirs: &[PathBuf]) -> Result<Loaded, String> {
    if session.format == OLD_SESSION_FORMAT {
        session.format = SESSION_FORMAT.to_string();
    }
    if session.format != SESSION_FORMAT {
        return Err(format!("Unknown session format \"{}\".", session.format));
    }
    let mut changed = relocate_session(&mut session, search_dirs);
    match session.source.clone() {
        SessionSource::Synthetic { seed, part } => {
            session.inputs = if part == DemoPart::Inclusions {
                std::sync::Arc::new(crate::synthetic_inclusions::demo_inputs(seed))
            } else {
                crate::synthetic::demo_session_part(seed, part).inputs
            };
        }
        SessionSource::Files { paths, laser_log } => {
            let list: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
            for record in session.files.iter().chain(session.laser_log_file.iter()) {
                match std::fs::read(&record.path) {
                    Ok(bytes) if io::sha256_of(&bytes) == record.sha256 => {}
                    Ok(_) => changed.push(format!("{} has changed since this session was saved.", record.path)),
                    Err(_) => changed.push(format!("{} can't be read.", record.path)),
                }
            }
            let log = laser_log.as_ref().map(PathBuf::from);
            let imported = io::import_files(&list, log.as_deref()).map_err(|e| {
                format!("{e} The data may have moved: open the session again and choose \"Find moved data\" to point to the new folder.")
            })?;
            session.inputs = Arc::new(imported.inputs);
        }
    }
    Ok(Loaded { session, changed_files: changed })
}

/// Where a missing file is now: the same trailing path below one of `dirs`,
/// else a file with the same name and (when known) contents up to 5 levels below.
pub fn find_moved(original: &str, sha256: Option<&str>, dirs: &[PathBuf]) -> Option<PathBuf> {
    let orig = Path::new(original);
    if orig.exists() {
        return None;
    }
    let parts: Vec<String> = orig.components().filter_map(|c| match c {
        std::path::Component::Normal(s) => Some(s.to_string_lossy().to_string()),
        _ => None,
    }).collect();
    let matches = |p: &Path| -> bool {
        match sha256 {
            Some(h) if p.is_file() => std::fs::read(p).map(|b| io::sha256_of(&b) == h).unwrap_or(false),
            _ => p.exists(),
        }
    };
    for d in dirs {
        for k in (1..=parts.len().min(6)).rev() {
            let mut cand = d.clone();
            for part in &parts[parts.len() - k..] {
                cand.push(part);
            }
            if matches(&cand) {
                return Some(cand);
            }
        }
    }
    let name = parts.last()?;
    fn walk(dir: &Path, name: &str, depth: usize, ok: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
        if depth > 5 {
            return None;
        }
        let entries = std::fs::read_dir(dir).ok()?;
        let mut subdirs = Vec::new();
        for e in entries.flatten() {
            let p = e.path();
            if p.file_name().is_some_and(|n| n.to_string_lossy() == name) && ok(&p) {
                return Some(p);
            }
            if p.is_dir() {
                subdirs.push(p);
            }
        }
        subdirs.into_iter().find_map(|s| walk(&s, name, depth + 1, ok))
    }
    dirs.iter().find_map(|d| walk(d, name, 0, &matches))
}

/// Points the session's file paths to where moved files are now. Returns notes.
pub fn relocate_session(session: &mut Session, dirs: &[PathBuf]) -> Vec<String> {
    if dirs.is_empty() {
        return Vec::new();
    }
    let mut map: Vec<(String, String)> = Vec::new();
    let try_one = |p: &str, sha: Option<&str>, map: &mut Vec<(String, String)>| {
        if map.iter().any(|m| m.0 == p) {
            return;
        }
        if let Some(n) = find_moved(p, sha, dirs) {
            map.push((p.to_string(), n.to_string_lossy().to_string()));
        }
    };
    for f in session.files.iter().chain(session.laser_log_file.iter()) {
        try_one(&f.path, Some(&f.sha256), &mut map);
    }
    if let SessionSource::Files { paths, laser_log } = &session.source {
        for p in paths.iter().chain(laser_log.iter()) {
            try_one(p, None, &mut map);
        }
    }
    if map.is_empty() {
        return Vec::new();
    }
    let fix = |p: &mut String| {
        if let Some((_, n)) = map.iter().find(|m| m.0 == *p) {
            *p = n.clone();
        }
    };
    for f in session.files.iter_mut().chain(session.laser_log_file.iter_mut()) {
        fix(&mut f.path);
    }
    if let SessionSource::Files { paths, laser_log } = &mut session.source {
        for p in paths.iter_mut() {
            fix(p);
        }
        if let Some(l) = laser_log {
            fix(l);
        }
    }
    vec![format!("{} moved file(s) found in their new place; save the session to keep the new locations.", map.len())]
}
