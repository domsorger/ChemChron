// SPDX-License-Identifier: GPL-3.0-or-later
//! The inclusion panel of Signal & selections: the host subtraction of an
//! inclusion analysis (host intervals, host reference, scale, host standard,
//! method) and its result.

use crate::app::TraceApp;
use crate::theme::{self, form_row, section, tag};
use chemchron_laser_core::drs::inclusion::{assemblage_line, assemblage_mean, contents_at_host_amounts, input_for, preset, InclusionResult, PRESET_HOSTS};
use chemchron_laser_core::model::*;
use egui::{FontId, Pos2, RichText, Shape, Stroke, Ui};

/// A channel picker.
fn channel_combo(ui: &mut Ui, id: &str, value: &mut String, names: &[String]) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).selected_text(if value.is_empty() { "choose" } else { value.as_str() }).width(78.0).show_ui(ui, |ui| {
        for n in names {
            if ui.selectable_label(value == n, n).clicked() {
                *value = n.clone();
                changed = true;
            }
        }
    });
    changed
}

/// A content in µg/g with its 1σ.
fn content(ui: &mut Ui, ppm: &mut f64, sd: &mut f64) -> bool {
    let mut changed = false;
    let sp = ppm.abs().max(1.0) * 1e-3;
    changed |= ui.add(egui::DragValue::new(ppm).speed(sp).max_decimals(3).range(0.0..=1e6)).on_hover_text("µg/g").changed();
    ui.label("±");
    changed |= ui.add(egui::DragValue::new(sd).speed(sp).max_decimals(3).range(0.0..=1e6)).on_hover_text("1σ, µg/g").changed();
    changed
}

/// A good first host interval for an inclusion lying in a spot: the part of
/// the spot before the inclusion, else after it.
pub fn host_window(spot: &Selection, start: f64, end: f64) -> Vec<(f64, f64)> {
    let gap = 0.3;
    if start - gap - spot.start >= 1.5 {
        vec![(spot.start, start - gap)]
    } else if spot.end - (end + gap) >= 1.5 {
        vec![(end + gap, spot.end)]
    } else {
        Vec::new()
    }
}

impl TraceApp {
    /// The spot a selection lies in (another selection covering it).
    fn spot_around(&self, s: &Selection) -> Option<Selection> {
        self.session
            .selections
            .iter()
            .filter(|x| x.id != s.id && x.inclusion.is_none() && x.start <= s.start && x.end >= s.end)
            .filter(|x| self.session.group_of(x).is_some_and(|g| g.kind != GroupKind::Baseline))
            .min_by(|a, b| (a.end - a.start).total_cmp(&(b.end - b.start)))
            .cloned()
    }

    /// Makes a selection an inclusion analysis, with the preset of its host's mineral.
    pub fn make_inclusion(&mut self, id: u64) {
        let Some(index) = self.session.selections.iter().position(|s| s.id == id) else { return };
        let s = self.session.selections[index].clone();
        let spot = self.spot_around(&s);
        let host_group = spot.as_ref().map_or(s.group, |h| h.group);
        let mineral = self.session.group(host_group).and_then(|g| g.mineral.clone()).unwrap_or_default();
        let mut setup = preset(&self.session, &mineral, InclusionKind::Mineral).unwrap_or_default();
        setup.host_mineral = mineral;
        if let Some(h) = &spot {
            setup.host_selection = Some(h.id);
            setup.host = host_window(h, s.start, s.end);
        }
        let msg = if setup.host.is_empty() {
            "Now draw the host interval: \"Draw host interval\", then drag over clean host on the plot."
        } else {
            "Host interval set to the clean part of the spot; check it, and set the contents of the inclusion."
        };
        self.session.selections[index].inclusion = Some(setup);
        self.changed = true;
        // its time range is left out of the spot around it for every element (Session::inclusion_ranges)
        self.say(format!("{} is now an inclusion analysis. {msg}", s.label), false);
    }

    /// Adds a host interval to the selected inclusion (at most two are kept).
    pub fn add_host_interval(&mut self, start: f64, end: f64) {
        let Some(id) = self.selected else { return };
        let Some(s) = self.session.selections.iter_mut().find(|s| s.id == id) else { return };
        let Some(setup) = s.inclusion.as_mut() else {
            self.say("Select an inclusion analysis first.", true);
            return;
        };
        if end - start < 0.5 {
            self.say("A host interval needs at least half a second.", true);
            return;
        }
        if setup.host.len() >= 2 {
            setup.host.remove(0);
        }
        setup.host.push((start, end));
        setup.host.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.changed = true;
        self.say(format!("Host interval {start:.1}–{end:.1} s set."), false);
    }

    /// The settings of an inclusion analysis. Returns whether something changed.
    pub fn inclusion_panel(&mut self, ui: &mut Ui, index: usize) -> bool {
        let t = self.theme();
        let names: Vec<String> = self.session.inputs.channels.iter().filter(|c| c.isotope.is_some()).map(|c| c.name.clone()).collect();
        let mut changed = false;
        let mut host_mode = self.signal.host_mode;
        let mut remove = false;
        let mut apply: Option<(String, InclusionKind)> = None;
        let mut take_epma = false;
        let mut host_from: Option<u64> = None;
        // clean host candidates: spots of sample groups, not inclusions
        let this_id = self.session.selections[index].id;
        let spots: Vec<(u64, String, f64, f64)> = self
            .session
            .selections
            .iter()
            .filter(|x| x.id != this_id && x.inclusion.is_none() && !x.excluded)
            .filter(|x| self.session.group_of(x).is_some_and(|g| g.kind == GroupKind::Sample))
            .map(|x| (x.id, x.label.clone(), x.start, x.end))
            .collect();
        let Some(setup) = self.session.selections[index].inclusion.clone() else { return false };
        let mut s = setup;
        section(ui, &t, "Inclusion (host subtraction)", |ui| {
            crate::theme::info(ui, &t, "This selection is the mixed interval (host + inclusion). As much host signal as it holds is taken off; the rest is the inclusion. How it works: About > Inclusions.");
            form_row(ui, &t, "Kind", |ui| {
                egui::ComboBox::from_id_salt("incl_kind").selected_text(s.kind.label()).width(120.0).show_ui(ui, |ui| {
                    for k in InclusionKind::ALL {
                        if ui.selectable_label(s.kind == k, k.label()).clicked() && s.kind != k {
                            s.kind = k;
                            if !k.is_melt() {
                                s.method = InclusionMethod::HostInterval;
                            }
                            changed = true;
                        }
                    }
                });
            });
            if !s.kind.is_melt() {
                form_row(ui, &t, "Mineral", |ui| {
                    egui::ComboBox::from_id_salt("incl_mineral").selected_text(if s.mineral.is_empty() { "choose" } else { s.mineral.as_str() }).width(110.0).show_ui(ui, |ui| {
                        for m in super::signal::MINERALS {
                            if ui.selectable_label(s.mineral == m, m).clicked() {
                                s.mineral = m.to_string();
                                changed = true;
                            }
                        }
                    });
                });
            }
            form_row(ui, &t, "Host", |ui| {
                egui::ComboBox::from_id_salt("incl_host").selected_text(if s.host_mineral.is_empty() { "mineral" } else { s.host_mineral.as_str() }).width(96.0).show_ui(ui, |ui| {
                    for h in PRESET_HOSTS {
                        if ui.selectable_label(s.host_mineral == h, h).clicked() {
                            s.host_mineral = h.to_string();
                            changed = true;
                        }
                    }
                });
                if ui.small_button("Preset").on_hover_text("Host reference, scale and host standard as usual for this host and kind, with starting values: replace them by the EPMA values").clicked() {
                    apply = Some((s.host_mineral.clone(), s.kind));
                }
            });
            ui.add_space(3.0);
            ui.label(RichText::new("Host intervals").strong()).on_hover_text("Parts of the same spot with clean host only (green on the plot): they show what the host's signal looks like. The one just before the inclusion is best; a second one shows how much the host varies.");
            let mut drop: Option<usize> = None;
            for (k, (a, b)) in s.host.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    changed |= ui.add(egui::DragValue::new(a).speed(0.1).max_decimals(2)).changed();
                    ui.label("–");
                    changed |= ui.add(egui::DragValue::new(b).speed(0.1).max_decimals(2)).changed();
                    ui.label("s");
                    if ui.small_button("x").clicked() {
                        drop = Some(k);
                    }
                });
            }
            if let Some(k) = drop {
                s.host.remove(k);
                changed = true;
            }
            // a clean host spot measured separately (when the inclusion fills most of its own spot)
            ui.horizontal(|ui| {
                ui.label(RichText::new("or from spot").color(t.dim).size(11.5));
                egui::ComboBox::from_id_salt("incl_host_spot").selected_text("choose a clean host spot").width(150.0).show_ui(ui, |ui| {
                    for (sid, label, a, b) in &spots {
                        if ui.selectable_label(false, label).on_hover_text("Use this spot's whole signal as the host interval").clicked() {
                            s.host = vec![(*a, *b)];
                            host_from = Some(*sid);
                            changed = true;
                        }
                    }
                });
            });
            let label = if host_mode { RichText::new("Drawing host…").color(egui::Color32::WHITE).strong() } else { RichText::new("Draw host interval") };
            if ui
                .add(egui::Button::new(label).fill(if host_mode { egui::Color32::from_rgb(40, 120, 70) } else { t.raised }))
                .on_hover_text("Then drag over clean host on the plot (one or two intervals; the one before the inclusion is best)")
                .clicked()
            {
                host_mode = !host_mode;
            }
            ui.add_space(3.0);
            ui.label(RichText::new("1  How much host is in the mix").strong()).on_hover_text("Host reference: an element whose content in the inclusion you know (often 0: only in the host). Its signal in the mix against the host interval gives the amount of host. Known x: the inclusion's mass share of the mix is known from elsewhere.");
            let mut known_x = matches!(s.host_amount, HostAmountSetup::KnownX { .. });
            ui.horizontal(|ui| {
                if ui.radio(!known_x, "from an element (host reference)").on_hover_text("e.g. Al for zircon in garnet (0 in the inclusion), Al with its melt content for a melt inclusion in garnet, Ce for melt in monazite").clicked() && known_x {
                    known_x = false;
                    s.host_amount = HostAmountSetup::Reference(ChannelContent::default());
                    changed = true;
                }
                if ui.radio(known_x, "known share x").on_hover_text("The inclusion's mass fraction of the ablated mix, e.g. 0.15 = 15 % inclusion; needs the host's own content below").clicked() && !known_x {
                    known_x = true;
                    s.host_amount = HostAmountSetup::KnownX { x: 0.1, sd: 0.01 };
                    changed = true;
                }
            });
            match &mut s.host_amount {
                HostAmountSetup::Reference(c) => {
                    ui.horizontal(|ui| {
                        changed |= channel_combo(ui, "incl_ref", &mut c.channel, &names);
                        ui.label("content in the inclusion").on_hover_text("µg/g ± 1σ of this element in the inclusion: 0 when it is only in the host; otherwise its content (e.g. Al of the melt from EPMA)");
                        changed |= content(ui, &mut c.ppm, &mut c.sd);
                    });
                    crate::theme::info(ui, &t, "Choose one element that the host has much of and the inclusion little (e.g. Al for a zircon in garnet). Type its content in the inclusion: 0 if the inclusion has practically none, or the known value if it has some (e.g. Al of the melt from EPMA). No other element needs a value here.");
                }
                HostAmountSetup::KnownX { x, sd } => {
                    ui.horizontal(|ui| {
                        ui.label("x (inclusion share)");
                        changed |= ui.add(egui::DragValue::new(x).speed(0.001).max_decimals(4).range(0.0001..=1.0)).changed();
                        ui.label("±");
                        changed |= ui.add(egui::DragValue::new(sd).speed(0.001).max_decimals(4).range(0.0..=1.0)).changed();
                    });
                }
            }
            ui.add_space(3.0);
            ui.label(RichText::new("2  From signal to µg/g").strong()).on_hover_text("After the host is taken off, the inclusion's signals are relative. One known content of the inclusion (internal standard), or a known oxide total, turns them into µg/g.");
            let mut oxides = matches!(s.scale, InclusionScale::OxideSum { .. });
            ui.horizontal(|ui| {
                if ui.radio(!oxides, "internal standard of the inclusion").on_hover_text("An element with a known content in the inclusion, e.g. K of the glass from EPMA, Zr of a zircon").clicked() && oxides {
                    oxides = false;
                    s.scale = InclusionScale::InternalStandard(ChannelContent::default());
                    changed = true;
                }
                if ui.radio(oxides, "sum of oxides").on_hover_text("The oxides of the measured elements add up to a known total (100 − H2O); elements the host is rich in are left out").clicked() && !oxides {
                    oxides = true;
                    s.scale = InclusionScale::OxideSum { total_wt: 100.0, sd_wt: 1.0, left_out: Vec::new() };
                    changed = true;
                }
            });
            match &mut s.scale {
                InclusionScale::InternalStandard(c) => {
                    ui.horizontal(|ui| {
                        changed |= channel_combo(ui, "incl_is", &mut c.channel, &names);
                        changed |= content(ui, &mut c.ppm, &mut c.sd);
                    });
                }
                InclusionScale::OxideSum { total_wt, sd_wt, left_out } => {
                    ui.horizontal(|ui| {
                        ui.label("total wt%");
                        changed |= ui.add(egui::DragValue::new(total_wt).speed(0.1).max_decimals(2).range(1.0..=100.0)).on_hover_text("Oxides of the elements used (100 − H₂O − the oxides left out)").changed();
                        ui.label("±");
                        changed |= ui.add(egui::DragValue::new(sd_wt).speed(0.1).max_decimals(2).range(0.0..=50.0)).changed();
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("left out:").color(t.dim).size(11.0));
                        let shown = if left_out.is_empty() { "none".to_string() } else { left_out.join(", ") };
                        egui::ComboBox::from_id_salt("incl_left_out").selected_text(shown).width(150.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
                            let elements: Vec<String> = {
                                let mut v: Vec<String> = self.session.inputs.channels.iter().filter_map(|c| c.isotope.as_ref().map(|i| i.element.clone())).collect();
                                v.dedup();
                                v
                            };
                            ui.horizontal(|ui| {
                                if ui.small_button("Select all").clicked() {
                                    *left_out = elements.clone();
                                    changed = true;
                                }
                                if ui.small_button("Unselect all").clicked() {
                                    left_out.clear();
                                    changed = true;
                                }
                            });
                            ui.separator();
                            for e in elements {
                                let mut on = left_out.contains(&e);
                                if ui.checkbox(&mut on, &e).changed() {
                                    if on {
                                        left_out.push(e.clone());
                                    } else {
                                        left_out.retain(|x| *x != e);
                                    }
                                    changed = true;
                                }
                            }
                        });
                    });
                    ui.label(RichText::new("Leave out the elements the host is rich in (in monazite P, Ca, REE, Th, U).").color(t.dim).size(11.0));
                }
            }
            ui.add_space(3.0);
            let mut has_std = s.host_standard.is_some();
            ui.horizontal(|ui| {
                if ui.checkbox(&mut has_std, RichText::new("3  Host's own content (host standard)").strong()).on_hover_text("A known content of the host itself, e.g. Si of the garnet from EPMA (173 000 µg/g). Gives the host's composition and the inclusion's share x of the mix; needed for a known x and the sweep fit. Not needed for the inclusion's contents with a host reference.").changed() {
                    s.host_standard = if has_std { Some(ChannelContent::default()) } else { None };
                    changed = true;
                }
            });
            if let Some(c) = &mut s.host_standard {
                ui.horizontal(|ui| {
                    changed |= channel_combo(ui, "incl_hs", &mut c.channel, &names);
                    changed |= content(ui, &mut c.ppm, &mut c.sd);
                });
            }
            form_row(ui, &t, "Host around it varies (%)", |ui| {
                let mut pct = s.host_rel_sd * 100.0;
                if ui.add(egui::DragValue::new(&mut pct).speed(0.1).max_decimals(1).range(0.0..=50.0)).on_hover_text("How much the host's composition right around the inclusion may differ from the host interval (1σ, %), e.g. 5 for a garnet whose Y and HREE are zoned by about 5 %. It widens the uncertainty and detection limit of the elements that come mostly from the host. With two host intervals ChemChron estimates it itself.").changed() {
                    s.host_rel_sd = pct / 100.0;
                    changed = true;
                }
            });
            form_row(ui, &t, "Method", |ui| {
                ui.label(RichText::new("?").color(t.dim)).on_hover_text("Host interval: subtract the summed host interval. Sweep fit: find the host around the inclusion from the mix itself (zoned host; glassy inclusions only).");
                if ui.radio(s.method == InclusionMethod::HostInterval, "host interval").clicked() && s.method != InclusionMethod::HostInterval {
                    s.method = InclusionMethod::HostInterval;
                    changed = true;
                }
                let fit = ui.add_enabled(s.kind == InclusionKind::Glassy, egui::RadioButton::new(s.method == InclusionMethod::SweepFit, "sweep fit"));
                if fit.on_hover_text("Fits the local host inside the mixed signal (zoned host); glassy inclusions only").clicked() && s.method != InclusionMethod::SweepFit {
                    s.method = InclusionMethod::SweepFit;
                    changed = true;
                }
            });
            form_row(ui, &t, "Contents from", |ui| {
                egui::ComboBox::from_id_salt("incl_majors").selected_text(s.majors.label()).width(150.0).show_ui(ui, |ui| {
                    for m in [MajorsSource::Typed, MajorsSource::EpmaByLabel, MajorsSource::SampleMean] {
                        if ui.selectable_label(s.majors == m, m.label()).clicked() && s.majors != m {
                            s.majors = m;
                            changed = true;
                        }
                    }
                });
                if s.majors != MajorsSource::Typed && ui.small_button("Take from EPMA").on_hover_text("Fill the internal standard, the host reference's content and the oxide total from the EPMA glass analyses (EPMA part)").clicked() {
                    take_epma = true;
                }
            });
            form_row(ui, &t, "Assemblage", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut s.assemblage).desired_width(110.0)).lost_focus();
            });
            if ui.small_button("Not an inclusion").on_hover_text("Remove the host subtraction (the selection stays)").clicked() {
                remove = true;
            }
        });
        self.signal.host_mode = host_mode;
        if let Some(sid) = host_from {
            let label = spots.iter().find(|x| x.0 == sid).map(|x| x.1.clone()).unwrap_or_default();
            self.say(format!("Host interval: the whole spot {label} (a clean host measured separately)."), false);
        }
        if take_epma {
            // after this setup is stored, the main program fills it in
            self.request_inclusions_from_epma = true;
        }
        if host_mode {
            self.signal.cut_mode = false;
        }
        if let Some((host, kind)) = apply {
            match preset(&self.session, &host, kind) {
                Some(p) => {
                    s.host_amount = p.host_amount;
                    s.scale = p.scale;
                    s.host_standard = p.host_standard;
                    changed = true;
                    self.say(format!("Preset for {} in {host} applied: replace the starting contents by your EPMA values.", kind.label().to_lowercase()), false);
                }
                None => self.say("The preset needs channels this session does not have.", true),
            }
        }
        if remove {
            self.session.selections[index].inclusion = None;
            self.signal.host_mode = false;
            return true;
        }
        if changed {
            self.session.selections[index].inclusion = Some(s);
        }
        changed
    }
}

impl TraceApp {
    /// The host-amount scan: the inclusion recalculated while the subtracted
    /// host amount is varied by hand, the REE pattern drawn against the one of
    /// the found amount with the range its uncertainty allows shaded, and every
    /// element's change listed, so you see which elements stay stable.
    pub fn host_scan(&mut self, ui: &mut Ui, index: usize) {
        let t = self.theme();
        let sel = self.session.selections[index].clone();
        let Some(setup) = sel.inclusion.as_ref() else { return };
        let Some(Ok(res)) = self.red.result_for(sel.id).and_then(|r| r.inclusion.clone()) else { return };
        let Ok((input, _)) = input_for(&self.session, &self.red, &sel, setup) else { return };
        let r0 = res.r_host;
        if !(r0 > 0.0) {
            return;
        }
        let r2 = if res.r_host_2s.is_finite() { res.r_host_2s } else { 0.0 };
        let mut k = self.signal.host_scan;
        if self.signal.show_host_scan {
            ui.scroll_to_cursor(Some(egui::Align::Min));
        }
        section(ui, &t, "Host-amount scan", |ui| {
            crate::theme::info(ui, &t, "Take off more or less host than was found and see how the inclusion changes: elements the host hardly holds stay put, host-rich ones swing. Solid grey: the result; coloured: the chosen amount; shaded: the range of the found amount ± 2s. Only for looking: the result keeps the found amount.");
            ui.horizontal(|ui| {
                ui.label(RichText::new("Host taken off (× found)").color(t.dim));
                if ui.small_button("Found").clicked() {
                    k = 1.0;
                }
            });
            // the slider fits the (often narrow) column, its value box beside it
            ui.spacing_mut().slider_width = (ui.available_width() - 70.0).max(80.0);
            ui.add(egui::Slider::new(&mut k, 0.5..=1.5).step_by(0.01).fixed_decimals(2));
            ui.label(
                RichText::new(format!(
                    "R = {} (found {} ± {} 2s: {:.0}–{:.0} %)",
                    theme::fmt_sig(k * r0, 3),
                    theme::fmt_sig(r0, 3),
                    theme::fmt_sig(r2, 2),
                    100.0 * (r0 - r2) / r0,
                    100.0 * (r0 + r2) / r0
                ))
                .color(t.dim)
                .size(11.5),
            );
            let scan = contents_at_host_amounts(&input, &[r0, k * r0, r0 - r2, r0 + r2]);
            let names: Vec<String> = input.channels.iter().map(|c| c.element.clone()).collect();
            // REE (and Y between Dy and Ho) of the inclusion, normalised to CI chondrite
            let ree: Vec<(usize, &str, f64)> = super::elements::CHONDRITE
                .iter()
                .filter_map(|(e, c)| names.iter().position(|n| n == e).map(|j| (j, *e, *c)))
                .collect();
            if ree.len() >= 2 {
                let norm = |row: usize, j: usize, c: f64| scan[row][j] / c;
                let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                for row in 0..4 {
                    for (j, _, c) in &ree {
                        let v = norm(row, *j, *c);
                        if v > 0.0 && v.is_finite() {
                            lo = lo.min(v);
                            hi = hi.max(v);
                        }
                    }
                }
                if lo.is_finite() {
                    let (_, painter, rect) = crate::plot::allocate(ui, egui::vec2(ui.available_width(), 190.0));
                    let f = crate::plot::Frame2 {
                        rect,
                        x: (-0.5, ree.len() as f64 - 0.5),
                        y: (10f64.powf((lo.log10() - 0.03).floor()), 10f64.powf((hi.log10() + 0.03).ceil())),
                        log_y: true,
                    };
                    crate::plot::axes(&painter, &t, &f, "", "Inclusion / chondrite");
                    painter.rect_filled(
                        egui::Rect::from_min_max(Pos2::new(rect.left() - 6.0, rect.bottom() + 1.0), Pos2::new(rect.right() + 6.0, rect.bottom() + 19.0)),
                        0,
                        t.panel,
                    );
                    for (i, (_, e, _)) in ree.iter().enumerate() {
                        painter.text(Pos2::new(f.px(i as f64), rect.bottom() + 5.0), egui::Align2::CENTER_TOP, *e, FontId::proportional(11.0), t.dim);
                    }
                    let clip = painter.with_clip_rect(rect);
                    let pt = |row: usize, i: usize| -> Option<Pos2> {
                        let (j, _, c) = ree[i];
                        let v = norm(row, j, c);
                        (v > 0.0 && v.is_finite()).then(|| f.pos(i as f64, v))
                    };
                    // the range of the found amount ± 2s, segment by segment
                    let band = t.accent.linear_multiply(0.18);
                    for i in 0..ree.len().saturating_sub(1) {
                        if let (Some(a), Some(b), Some(c), Some(d)) = (pt(2, i), pt(2, i + 1), pt(3, i + 1), pt(3, i)) {
                            clip.add(Shape::convex_polygon(vec![a, b, c, d], band, Stroke::NONE));
                        }
                    }
                    for (row, color, width) in [(0, t.dim, 1.5), (1, t.accent, 2.0)] {
                        // gaps where a value is zero or negative
                        let mut run: Vec<Pos2> = Vec::new();
                        for i in 0..=ree.len() {
                            match (i < ree.len()).then(|| pt(row, i)).flatten() {
                                Some(p) => {
                                    run.push(p);
                                    clip.circle_filled(p, 2.5, color);
                                }
                                None => {
                                    if run.len() >= 2 {
                                        clip.add(Shape::line(std::mem::take(&mut run), Stroke::new(width, color)));
                                    }
                                    run.clear();
                                }
                            }
                        }
                    }
                }
            }
            // every element: the result, at the chosen amount, and the change
            egui::ScrollArea::vertical().id_salt("host_scan_values").max_height(200.0).show(ui, |ui| {
                egui::Grid::new("host_scan_grid").num_columns(4).spacing([10.0, 1.0]).striped(true).show(ui, |ui| {
                    for h in ["Element", "Result", "At this amount", "Change"] {
                        ui.label(RichText::new(h).color(t.dim).size(11.5));
                    }
                    ui.end_row();
                    for (j, name) in names.iter().enumerate() {
                        let (a, b) = (scan[0][j], scan[1][j]);
                        ui.label(RichText::new(name).size(12.0));
                        ui.label(RichText::new(theme::fmt_sig(a, 4)).size(12.0));
                        ui.label(RichText::new(if b.is_finite() { theme::fmt_sig(b, 4) } else { "–".into() }).size(12.0));
                        let ch = if a != 0.0 { 100.0 * (b / a - 1.0) } else { f64::NAN };
                        let text = if ch.is_finite() { format!("{ch:+.1} %") } else { "–".into() };
                        ui.label(RichText::new(text).size(11.5).color(if ch.abs() > 20.0 { t.warn } else { t.dim }));
                        ui.end_row();
                    }
                });
            });
        });
        self.signal.host_scan = k;
    }
}

impl TraceApp {
    /// The mixing line across the inclusion's assemblage: the mixed interval of
    /// every inclusion of the assemblage (host + inclusion as ablated) against
    /// its inclusion share x, one element at a time, with the straight line
    /// through them read at x = 1 (the inclusion) and x = 0 (the host); below,
    /// every element's line value beside the mean of the single inclusions.
    pub fn mixing_line_section(&mut self, ui: &mut Ui, index: usize) {
        let t = self.theme();
        let sel = &self.session.selections[index];
        let Some(name) = sel.inclusion.as_ref().map(|i| i.assemblage.trim().to_string()) else { return };
        if name.is_empty() {
            return;
        }
        let this_id = sel.id;
        // the inclusions of the assemblage: (label, is this one, result)
        let members: Vec<(String, bool, InclusionResult)> = self
            .session
            .selections
            .iter()
            .filter(|s| !s.excluded && s.inclusion.as_ref().is_some_and(|i| i.assemblage.trim() == name))
            .filter_map(|s| {
                let r = self.red.result_for(s.id)?.inclusion.clone()?.ok()?;
                Some((s.label.clone(), s.id == this_id, r))
            })
            .collect();
        let top = ui.cursor().top();
        let results: Vec<&InclusionResult> = members.iter().map(|m| &m.2).collect();
        // channels in the order of the session, with their names
        let names: Vec<String> = self.session.inputs.channels.iter().map(|c| c.name.clone()).collect();
        let mut channels: Vec<usize> = members.iter().flat_map(|m| m.2.values.iter().map(|v| v.channel)).collect();
        channels.sort_unstable();
        channels.dedup();
        let lines: Vec<(usize, Option<chemchron_laser_core::drs::inclusion::AssemblageLine>)> = channels.iter().map(|c| (*c, assemblage_line(&results, *c))).collect();
        let mut chosen = self.signal.mix_element.clone();
        section(ui, &t, &format!("Mixing line: assemblage {name}"), |ui| {
            crate::theme::info(ui, &t, "Every inclusion of the assemblage as it was ablated (host + inclusion together, in µg/g) against its inclusion share x. Inclusions that trapped the same melt or mineral lie on one straight line from the host (x = 0) to the inclusion (x = 1): the line read at x = 1 is the assemblage's composition, found without trusting any single host subtraction. A point off the line is an inclusion that differs (another melt, a trapped crystal) or has a wrong x. Hollow circles at x = 1: the single inclusions' own results. Needs three inclusions with x, i.e. with the host's own content (host standard) set.");
            let usable = members.iter().filter(|m| m.2.x.is_some()).count();
            if usable < 3 {
                ui.label(
                    RichText::new(format!(
                        "{} inclusion{} of this assemblage with an inclusion share x: the line needs at least three (and the host standard set in each).",
                        usable,
                        if usable == 1 { "" } else { "s" }
                    ))
                    .color(t.dim)
                    .size(11.5),
                );
                return;
            }
            let fitted: Vec<usize> = lines.iter().filter(|l| l.1.is_some()).map(|l| l.0).collect();
            if fitted.is_empty() {
                ui.label(RichText::new("No element has three usable points.").color(t.dim).size(11.5));
                return;
            }
            let label_of = |c: usize| names.get(c).cloned().unwrap_or_default();
            // a first element the host hardly holds: the line is then best seen
            let current = names.iter().position(|n| *n == chosen).filter(|c| fitted.contains(c)).unwrap_or_else(|| {
                ["Rb", "Ba", "Cs", "La", "Th", "U", "K", "Na"]
                    .iter()
                    .find_map(|e| fitted.iter().copied().find(|c| self.session.inputs.channels[*c].isotope.as_ref().is_some_and(|i| i.element == *e)))
                    .unwrap_or(fitted[0])
            });
            chosen = label_of(current);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Element").color(t.dim));
                egui::ComboBox::from_id_salt("mix_element").selected_text(chosen.clone()).width(90.0).show_ui(ui, |ui| {
                    for c in &fitted {
                        let n = label_of(*c);
                        if ui.selectable_label(n == chosen, &n).clicked() {
                            chosen = n;
                        }
                    }
                });
            });
            let current = names.iter().position(|n| *n == chosen).unwrap_or(current);
            let Some(line) = lines.iter().find(|l| l.0 == current).and_then(|l| l.1.clone()) else { return };
            // the points with their inclusion, and each inclusion's own result at x = 1
            let pts: Vec<(f64, f64, &str, bool)> = members
                .iter()
                .filter_map(|(label, me, r)| {
                    let x = r.x?;
                    let v = r.values.iter().find(|v| v.channel == current)?;
                    v.mix_ppm.is_finite().then_some((x, v.mix_ppm, label.as_str(), *me))
                })
                .collect();
            let own: Vec<f64> = members
                .iter()
                .filter_map(|m| m.2.values.iter().find(|v| v.channel == current))
                .filter(|v| !v.below_lod && v.ppm.is_finite())
                .map(|v| v.ppm)
                .collect();
            let mut ys: Vec<f64> = pts.iter().map(|p| p.1).chain(own.iter().copied()).collect();
            ys.extend([line.inclusion + line.inclusion_2se, line.inclusion - line.inclusion_2se, line.host_at_zero]);
            if line.host_measured.is_finite() {
                ys.push(line.host_measured);
            }
            let lo = ys.iter().copied().filter(|v| v.is_finite()).fold(f64::INFINITY, f64::min).min(0.0);
            let hi = ys.iter().copied().filter(|v| v.is_finite()).fold(f64::NEG_INFINITY, f64::max);
            let (response, painter, rect) = crate::plot::allocate(ui, egui::vec2(ui.available_width(), 210.0));
            let f = crate::plot::Frame2 { rect, x: (-0.03, 1.03), y: crate::plot::pad(lo, hi, 0.06), log_y: false };
            crate::plot::axes(&painter, &t, &f, "x (inclusion share of the mixture)", &format!("{chosen} µg/g"));
            let clip = painter.with_clip_rect(rect);
            let accent2 = if t.dark { egui::Color32::from_rgb(240, 170, 80) } else { egui::Color32::from_rgb(200, 110, 20) };
            // the line from the host to the inclusion, and the 2 SE at x = 1
            clip.line_segment([f.pos(0.0, line.host_at_zero), f.pos(1.0, line.inclusion)], Stroke::new(1.5, accent2));
            let top = f.pos(1.0, line.inclusion + line.inclusion_2se);
            let bottom = f.pos(1.0, line.inclusion - line.inclusion_2se);
            clip.line_segment([top, bottom], Stroke::new(1.5, accent2));
            for p in [top, bottom] {
                clip.line_segment([p - egui::vec2(5.0, 0.0), p + egui::vec2(5.0, 0.0)], Stroke::new(1.5, accent2));
            }
            let at1 = f.pos(1.0, line.inclusion);
            clip.add(Shape::convex_polygon(
                vec![at1 + egui::vec2(0.0, -6.0), at1 + egui::vec2(6.0, 0.0), at1 + egui::vec2(0.0, 6.0), at1 + egui::vec2(-6.0, 0.0)],
                accent2,
                Stroke::NONE,
            ));
            // the host measured in the host intervals
            if line.host_measured.is_finite() {
                let h = f.pos(0.0, line.host_measured);
                clip.rect_filled(egui::Rect::from_center_size(h, egui::vec2(8.0, 8.0)), 0, t.ok);
            }
            for v in &own {
                clip.circle_stroke(f.pos(1.0, *v), 4.0, Stroke::new(1.2, t.dim));
            }
            for (x, y, _, me) in &pts {
                let p = f.pos(*x, *y);
                clip.circle_filled(p, if *me { 5.0 } else { 4.0 }, if *me { t.accent } else { t.text });
            }
            // the inclusion under the pointer
            if let Some(hp) = response.hover_pos() {
                if let Some((x, y, label, _)) = pts.iter().min_by(|a, b| f.pos(a.0, a.1).distance(hp).total_cmp(&f.pos(b.0, b.1).distance(hp))) {
                    if f.pos(*x, *y).distance(hp) < 12.0 {
                        crate::plot::hover_box(&painter, &t, rect, hp, &[label.to_string(), format!("x = {}", theme::fmt_sig(*x, 3)), format!("{chosen} {} µg/g", theme::fmt_sig(*y, 4))]);
                    }
                }
            }
            ui.label(RichText::new(format!("x = 1 (inclusion): {} ± {} µg/g (2 SE)", theme::fmt_sig(line.inclusion, 4), theme::fmt_sig(line.inclusion_2se, 2))).color(accent2).size(12.0));
            let host_text = if line.host_measured.is_finite() {
                format!("x = 0 (host): {}; host intervals: {}", theme::fmt_sig(line.host_at_zero, 3), theme::fmt_sig(line.host_measured, 3))
            } else {
                format!("x = 0 (host): {}", theme::fmt_sig(line.host_at_zero, 3))
            };
            ui.label(RichText::new(host_text).color(t.dim).size(11.5));
            ui.label(RichText::new("Filled: the inclusions (this one coloured); hollow: their own results; diamond: the line at x = 1; square: the host of the host intervals.").color(t.dim).size(11.0));
            // every element: the line at x = 1 against the mean of the single inclusions
            egui::ScrollArea::both().id_salt("mixing_values").max_height(200.0).show(ui, |ui| {
                egui::Grid::new("mixing_grid").num_columns(4).spacing([8.0, 1.0]).striped(true).show(ui, |ui| {
                    for (h, tip) in [
                        ("Element", ""),
                        ("Line ± 2 SE", "The mixing line read at x = 1 (µg/g)"),
                        ("Mean", "Mean of the single inclusions above their detection limit (µg/g); hover for the SD and number"),
                        ("Ratio", "Line / mean: outside 0.8–1.2 marked"),
                    ] {
                        let r = ui.label(RichText::new(h).color(t.dim).size(11.5));
                        if !tip.is_empty() {
                            r.on_hover_text(tip);
                        }
                    }
                    ui.end_row();
                    for (c, l) in &lines {
                        let Some(l) = l else { continue };
                        ui.label(RichText::new(label_of(*c)).size(12.0));
                        ui.label(RichText::new(format!("{} ± {}", theme::fmt_sig(l.inclusion, 3), theme::fmt_sig(l.inclusion_2se, 2))).size(12.0));
                        let mean = assemblage_mean(&results, *c);
                        match mean {
                            Some((m, sd, n)) => ui.label(RichText::new(theme::fmt_sig(m, 3)).size(12.0)).on_hover_text(format!("SD {} between {n} inclusions", theme::fmt_sig(sd, 2))),
                            None => ui.label(RichText::new("b.d.l.").color(t.dim).size(12.0)),
                        };
                        let ratio = mean.map_or(f64::NAN, |(m, _, _)| l.inclusion / m);
                        let text = if ratio.is_finite() { format!("{ratio:.2}") } else { "–".into() };
                        ui.label(RichText::new(text).size(11.5).color(if (ratio - 1.0).abs() > 0.2 { t.warn } else { t.dim }));
                        ui.end_row();
                    }
                });
            });
        });
        if self.signal.show_mixing {
            // the whole section in view, its end at the bottom (screenshot tour)
            let bottom = ui.cursor().top();
            ui.scroll_to_rect(egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=bottom), Some(egui::Align::Min));
        }
        self.signal.mix_element = chosen;
    }
}

/// The result of an inclusion: x, warnings and one line per element.
pub fn inclusion_result(ui: &mut Ui, t: &theme::Theme, r: &Result<InclusionResult, String>, names: &[String]) {
    match r {
        Err(e) => {
            ui.label(RichText::new(format!("Inclusion not calculated: {e}.")).color(t.alarm));
        }
        Ok(r) => {
            ui.horizontal_wrapped(|ui| {
                if let Some(x) = r.x {
                    tag(ui, &format!("inclusion {:.1} % of the mixture", 100.0 * x), t.accent);
                }
                tag(ui, &format!("host amount R = {}", theme::fmt_sig(r.r_host, 3)), t.dim);
            });
            for w in &r.warnings {
                ui.label(RichText::new(w).color(t.warn).size(11.5));
            }
            crate::theme::info(ui, &t, "Host-subtracted, µg/g; 2s analytical / with excess. h: mostly host signal (host share above 10).");
            egui::ScrollArea::vertical().id_salt("incl_values").max_height(260.0).show(ui, |ui| {
                egui::Grid::new("incl_grid").num_columns(4).spacing([8.0, 1.0]).striped(true).show(ui, |ui| {
                    for v in &r.values {
                        let name = names.get(v.channel).cloned().unwrap_or_else(|| v.element.clone());
                        ui.label(RichText::new(name).size(12.0));
                        if v.below_lod {
                            ui.label(RichText::new(format!("b.d.l. (< {})", theme::fmt_sig(v.lod, 3))).color(t.dim).size(12.0));
                            ui.label("");
                        } else {
                            ui.label(RichText::new(theme::fmt_sig(v.ppm, 4)).size(12.0));
                            ui.label(RichText::new(format!("± {} / {}", theme::fmt_sig(v.unc2s, 2), theme::fmt_sig(v.unc2s_excess, 2))).color(t.dim).size(11.5));
                        }
                        ui.label(RichText::new(if v.host_share > 10.0 { "h" } else { "" }).color(t.warn).size(11.5));
                        ui.end_row();
                    }
                });
            });
        }
    }
}
