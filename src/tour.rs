// SPDX-License-Identifier: GPL-3.0-or-later
//! `--screenshot-tour <folder>`: opens every part and page in turn, dark and
//! light, saves a picture of each into the folder and closes. Used to check
//! the window on another computer (see the take_screenshots scripts).

use crate::app::{ChemApp, Part};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
pub enum Shot {
    Laser(chemchron_laser::app::Page),
    Epma(crate::epma::Page, bool),
    Combine(crate::combine::Page),
    Settings(crate::global::Page),
    /// The inclusion session: Signal & selections with an inclusion selected,
    /// or its Export page.
    Inclusion(chemchron_laser::app::Page),
    /// EPMA Mineral composition showing the garnet and glass analyses.
    EpmaGarnet,
    /// Combined results composition plot: garnet ternary.
    GarnetTernary,
    /// About > Inclusions.
    HelpInclusions,
    /// A Combined results page with its "Colours" window open (true: the
    /// profile colours on Profiles, false: the group colours on the REE diagram).
    Colours(bool),
    /// A Combined results page with its first "?" explanation open.
    InfoCombine(crate::combine::Page),
    /// A laser page with its first "?" explanation open.
    InfoLaser(chemchron_laser::app::Page),
    /// The inclusion's host-amount scan, with more host taken off than found.
    HostScan,
    /// The mixing line across the inclusion's assemblage.
    MixingLine,
}

/// The flag that keeps the first "?" explanation of a page open (see `theme::info`).
pub const OPEN_FIRST_INFO: &str = "tour_open_first_info";

pub struct Tour {
    pub dir: PathBuf,
    pub steps: Vec<(String, Shot, bool)>,
    pub at: usize,
    pub frames: u32,
    pub pending: Option<Arc<Mutex<Option<Result<(), String>>>>>,
    pub keep_dark: bool,
    pub written: Vec<String>,
}

fn slug(s: &str) -> String {
    let v: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    v.split('_').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("_")
}

pub fn plan() -> Vec<(String, Shot)> {
    use crate::combine::Page as C;
    use crate::epma::Page as E;
    let mut v: Vec<(String, Shot)> = Vec::new();
    for p in chemchron_laser::app::Page::ALL {
        if p != chemchron_laser::app::Page::References {
            v.push((format!("laser_{}", slug(p.title())), Shot::Laser(p)));
        }
    }
    for (p, n) in [(E::Data, "data"), (E::Geochronology, "geochronology"), (E::Composition, "composition")] {
        v.push((format!("epma_{n}"), Shot::Epma(p, false)));
        if p != E::Data {
            v.push((format!("epma_{n}_references"), Shot::Epma(p, true)));
        }
    }
    for (p, n) in [
        (C::Data, "data"),
        (C::Summary, "summary"),
        (C::Isochron, "isochron"),
        (C::WeightedMean, "weighted_mean"),
        (C::Concordia, "concordia"),
        (C::Ree, "ree"),
        (C::Composition, "composition"),
        (C::Profiles, "profiles"),
        (C::Compare, "chemical_vs_upb"),
        (C::AgeDist, "age_distribution"),
        (C::LongTerm, "long_term"),
        (C::Export, "export"),
    ] {
        v.push((format!("combined_{n}"), Shot::Combine(p)));
    }
    for p in crate::global::Page::ALL {
        v.push((format!("settings_{}", slug(&format!("{p:?}"))), Shot::Settings(p)));
    }
    // inclusions, garnet and melt (demo inclusion session and EPMA garnet / glass)
    v.push(("inclusion_signal".into(), Shot::Inclusion(chemchron_laser::app::Page::Signal)));
    v.push(("inclusion_export".into(), Shot::Inclusion(chemchron_laser::app::Page::Export)));
    v.push(("epma_garnet_glass".into(), Shot::EpmaGarnet));
    v.push(("combined_garnet_ternary".into(), Shot::GarnetTernary));
    v.push(("about_inclusions".into(), Shot::HelpInclusions));
    v.push(("combined_profiles_colours".into(), Shot::Colours(true)));
    v.push(("combined_ree_colours".into(), Shot::Colours(false)));
    v.push(("combined_profiles_explanation".into(), Shot::InfoCombine(C::Profiles)));
    v.push(("inclusion_host_scan".into(), Shot::HostScan));
    v.push(("inclusion_mixing_line".into(), Shot::MixingLine));
    v.push(("laser_corrections_explanation".into(), Shot::InfoLaser(chemchron_laser::app::Page::Corrections)));
    v
}

/// Opens the laser session whose name contains `part` (the open one stays when it matches).
fn open_session(app: &mut ChemApp, part: &str) {
    if app.laser.session.name.contains(part) {
        return;
    }
    if let Some(k) = app.laser_waiting.iter().position(|w| w.name().contains(part)) {
        crate::laser_sessions::switch_to(app, k);
    }
}

pub fn start(app: &mut ChemApp, dir: PathBuf) {
    let mut steps = Vec::new();
    for dark in [true, false] {
        // CHEMCHRON_TOUR_ONLY=<part of a name> takes only those pictures
        let only = std::env::var("CHEMCHRON_TOUR_ONLY").unwrap_or_default();
        for (k, (n, s)) in plan().into_iter().enumerate() {
            if !n.contains(only.as_str()) {
                continue;
            }
            steps.push((format!("{}{:02}_{n}_{}", if dark { "a" } else { "b" }, k + 1, if dark { "dark" } else { "light" }), s, dark));
        }
    }
    app.tour = Some(Tour { dir, steps, at: 0, frames: 0, pending: None, keep_dark: app.settings.dark, written: Vec::new() });
}

pub fn apply(app: &mut ChemApp, s: Shot, dark: bool) {
    app.dark = dark;
    app.help_open = false;
    app.laser.signal.show_host_scan = matches!(s, Shot::HostScan);
    app.laser.signal.host_scan = if matches!(s, Shot::HostScan) { 1.2 } else { 1.0 };
    app.laser.signal.show_mixing = matches!(s, Shot::MixingLine);
    if matches!(s, Shot::MixingLine) {
        app.laser.signal.mix_element = "Rb85".into();
    }
    let s = if matches!(s, Shot::HostScan | Shot::MixingLine) { Shot::Inclusion(chemchron_laser::app::Page::Signal) } else { s };
    match s {
        Shot::Inclusion(p) => {
            app.part = Part::Laser;
            open_session(app, "inclusion");
            app.laser.page = p;
            if let Some(sel) = app.laser.session.selections.iter().find(|x| x.label == "DEMO-GRT_3_incl").cloned() {
                app.laser.selected = Some(sel.id);
                let host = sel.inclusion.as_ref().and_then(|i| i.host.first().copied()).unwrap_or((sel.start - 5.0, sel.start));
                app.laser.signal.x = (host.0 - 2.0, sel.end + 4.0);
                let picks: Vec<chemchron_laser_core::drs::SeriesKey> = ["K39", "Rb85", "Zr90", "Al27", "Y89"]
                    .iter()
                    .filter_map(|n| app.laser.session.inputs.channel_index(n))
                    .map(chemchron_laser_core::drs::SeriesKey::Raw)
                    .collect();
                app.laser.signal.picks = picks;
            }
        }
        Shot::EpmaGarnet => {
            app.part = Part::Epma;
            app.epma.page = crate::epma::Page::Composition;
            app.epma.show_refs = false;
            app.epma.comp_table.search = "DEMO-".into();
        }
        Shot::GarnetTernary => {
            app.part = Part::Combine;
            app.combine.page = crate::combine::Page::Composition;
            app.combine.comp_kind = 3;
            app.combine.comp_x = "X_alm".into();
            app.combine.comp_y = "X_prp".into();
            app.combine.comp_z = "X_grs".into();
            // zoomed into the corner the garnets lie in
            let rows: Vec<&chemchron_core::row::Row> = app.data.rows.iter().collect();
            app.combine.comp_tern_zoom = crate::plots::ternary_fit(&rows, ["X_alm", "X_prp", "X_grs"]);
        }
        Shot::HelpInclusions => {
            app.help_open = true;
            app.help_topic = 2;
        }
        Shot::Colours(profiles) => {
            app.part = Part::Combine;
            app.combine.page = if profiles { crate::combine::Page::Profiles } else { crate::combine::Page::Ree };
        }
        Shot::InfoCombine(p) => {
            app.part = Part::Combine;
            app.combine.page = p;
        }
        Shot::InfoLaser(p) => {
            open_session(app, "U–Pb");
            app.part = Part::Laser;
            app.laser.page = p;
        }
        Shot::HostScan | Shot::MixingLine => {}
        Shot::Laser(p) => {
            open_session(app, "U–Pb");
            app.epma.comp_table.search.clear();
            app.part = Part::Laser;
            app.laser.page = p;
        }
        Shot::Epma(p, refs) => {
            app.part = Part::Epma;
            app.epma.page = p;
            app.epma.show_refs = refs;
        }
        Shot::Combine(p) => {
            app.part = Part::Combine;
            app.combine.page = p;
            app.combine.wm_upb = false;
        }
        Shot::Settings(p) => {
            app.part = Part::Settings;
            app.global.page = p;
        }
    }
}

/// Called every frame while the tour runs; true when it is over.
pub fn drive(app: &mut ChemApp, ctx: &egui::Context) -> bool {
    let Some(mut tour) = app.tour.take() else { return false };
    ctx.request_repaint();
    if tour.at >= tour.steps.len() {
        let index: String = tour.written.iter().map(|n| format!("{n}\n")).collect();
        let _ = std::fs::write(tour.dir.join("list.txt"), index);
        app.dark = tour.keep_dark;
        app.settings.dark = tour.keep_dark;
        app.save_settings_quiet();
        println!("Saved {} pictures in {}", tour.written.len(), tour.dir.display());
        return true;
    }
    let (name, shot, dark) = tour.steps[tour.at].clone();
    if tour.frames == 0 {
        apply(app, shot, dark);
        // open (or close again) the windows and explanations this picture shows
        let colours = match shot {
            Shot::Colours(true) => Some("cc_profile_colour"),
            Shot::Colours(false) => Some(crate::combine_plots::COLOUR_CHANGE),
            _ => None,
        };
        ctx.data_mut(|d| {
            for key in ["cc_profile_colour", crate::combine_plots::COLOUR_CHANGE] {
                d.insert_temp(egui::Id::NULL.with(("colour_window_open", key)), colours == Some(key));
            }
            d.insert_temp(egui::Id::NULL.with(OPEN_FIRST_INFO), matches!(shot, Shot::InfoCombine(_) | Shot::InfoLaser(_)));
        });
    }
    tour.frames += 1;
    if tour.frames == 30 && tour.pending.is_none() {
        let p = tour.dir.join(format!("{name}.png"));
        let done: Arc<Mutex<Option<Result<(), String>>>> = Arc::new(Mutex::new(None));
        let d = done.clone();
        let cb = egui::ScreenshotCallback::new(move |image: Arc<egui::ColorImage>| {
            *d.lock().unwrap() = Some(crate::app::save_png(&p, &image));
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
        tour.pending = Some(done);
    }
    let finished = tour.pending.as_ref().and_then(|d| d.lock().unwrap().take());
    if let Some(r) = finished {
        match r {
            Ok(()) => tour.written.push(format!("{name}.png")),
            Err(e) => eprintln!("{name}: {e}"),
        }
        tour.pending = None;
        tour.frames = 0;
        tour.at += 1;
    } else if tour.frames > 600 {
        eprintln!("{name}: no picture, skipped");
        tour.pending = None;
        tour.frames = 0;
        tour.at += 1;
    }
    app.tour = Some(tour);
    false
}
