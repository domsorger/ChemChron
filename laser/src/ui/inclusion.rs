// SPDX-License-Identifier: GPL-3.0-or-later
//! The inclusion panel of Signal & selections: the host subtraction of an
//! inclusion analysis (host intervals, host reference, scale, host standard,
//! method) and its result.

use crate::app::TraceApp;
use crate::theme::{self, form_row, section, tag};
use chemchron_laser_core::drs::inclusion::{preset, InclusionResult, PRESET_HOSTS};
use chemchron_laser_core::model::*;
use egui::{RichText, Ui};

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
