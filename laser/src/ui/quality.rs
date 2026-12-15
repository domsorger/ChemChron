// SPDX-License-Identifier: GPL-3.0-or-later
//! Quality: reference materials against their accepted values, and every flagged analysis.

use crate::app::TraceApp;
use crate::theme::{self, fmt_sig, form_row, section, stat, tag};
use egui::{RichText, Ui};
use egui_extras::{Column, TableBuilder};
use chemchron_laser_core::drs::qa::QaStatus;
use chemchron_laser_core::model::*;

/// The views of the Quality page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QualityView {
    /// Each reference material against its accepted values.
    #[default]
    Accepted,
    /// Trace elements: all reference materials side by side, element by element.
    SideBySide,
    /// Each reference spot against the other spots of its group.
    Spots,
}

impl TraceApp {
    pub fn page_quality(&mut self, ui: &mut Ui) {
        let t = self.theme();
        let alarms = self.red.qa.alarms();
        let warnings = self.red.qa.warnings();
        let passes = self.red.qa.rows.iter().filter(|r| r.status == QaStatus::Pass).count();
        let flagged: Vec<(u64, String, String)> = self
            .session
            .selections
            .iter()
            .zip(&self.red.selections)
            .filter(|(_, r)| !r.flags.is_empty())
            .map(|(s, r)| (s.id, s.label.clone(), r.flags.join(", ")))
            .collect();
        ui.horizontal(|ui| {
            stat(ui, &t, "Checks passed", &passes.to_string(), t.ok, 100.0);
            stat(ui, &t, "Warnings", &warnings.to_string(), if warnings > 0 { t.warn } else { t.text }, 100.0);
            stat(ui, &t, "Alarms", &alarms.to_string(), if alarms > 0 { t.alarm } else { t.text }, 100.0);
            stat(ui, &t, "Flagged analyses", &flagged.len().to_string(), if flagged.is_empty() { t.text } else { t.warn }, 110.0);
        });
        let unconfirmed: Vec<String> = self
            .session
            .groups
            .iter()
            .filter_map(|g| self.session.rm_of(g.id))
            .filter(|m| !m.confirmed)
            .map(|m| m.name.clone())
            .collect();
        if !unconfirmed.is_empty() {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(t.warn, format!("Accepted values not checked yet: {}.", unconfirmed.join(", ")));
                ui.label(RichText::new(if self.embedded { "Check them against the certificates in Settings > Reference materials (tick \"Checked against the certificate\") before trusting a pass or an alarm." } else { "Check them against the certificates on the Reference materials page before trusting a pass or an alarm." }).color(t.dim));
            });
        }
        ui.add_space(8.0);
        egui::Panel::right(crate::theme::layout_id("qa_side")).resizable(true).default_size(320.0).size_range(224.0..=800.0).frame(egui::Frame::NONE).show(ui, |ui| {
            egui::ScrollArea::both().auto_shrink([false, false]).id_salt("qa_side").show(ui, |ui| {
                egui::Frame::NONE.outer_margin(egui::Margin { left: 10, ..Default::default() }).show(ui, |ui| {
                    self.qa_limits(ui);
                    let notes = self.red.warnings.clone();
                    if !notes.is_empty() {
                        section(ui, &t, "Notes", |ui| {
                            for w in notes {
                                ui.colored_label(t.warn, w);
                            }
                        });
                    }
                    section(ui, &t, "Flagged analyses", |ui| {
                        if flagged.is_empty() {
                            ui.label(RichText::new("None. Every analysis passed the automatic checks.").color(t.dim));
                        }
                        for (id, label, flags) in &flagged {
                            ui.horizontal_wrapped(|ui| {
                                if ui.link(label).clicked() {
                                    self.results.jump_to = Some(*id);
                                    self.page = crate::app::Page::Results;
                                }
                                ui.label(RichText::new(flags).color(t.warn).size(12.0));
                            });
                        }
                    });
                });
            });
        });
        egui::CentralPanel::default().frame(t.card().inner_margin(egui::Margin::same(6))).show(ui, |ui| {
            if self.red.te.is_some() {
                let mut view = self.quality_view;
                theme::segmented(ui, &t, &mut view, &[(QualityView::Accepted, "Against accepted values"), (QualityView::SideBySide, "Elements: materials side by side"), (QualityView::Spots, "Spots against their group")]);
                self.quality_view = view;
                ui.add_space(4.0);
            } else {
                self.quality_view = QualityView::Accepted;
            }
            match self.quality_view {
                QualityView::SideBySide => {
                    self.quality_side_by_side(ui);
                    return;
                }
                QualityView::Spots => {
                    self.quality_spots(ui);
                    return;
                }
                QualityView::Accepted => {}
            }
            let rows = self.red.qa.rows.clone();
            if rows.is_empty() {
                crate::theme::info(ui, &t, "No reference material has accepted values to compare with. Assign one to a group on the Signal page.");
                return;
            }
            TableBuilder::new(ui)
                .id_salt("qa_table")
                .striped(true)
                .column(Column::initial(92.0).clip(true).resizable(true))
                .column(Column::initial(132.0).clip(true).resizable(true))
                .column(Column::initial(92.0).clip(true).resizable(true))
                .column(Column::initial(70.0).clip(true).resizable(true))
                .column(Column::initial(92.0).clip(true).resizable(true))
                .column(Column::initial(70.0).clip(true).resizable(true))
                .column(Column::initial(64.0))
                .column(Column::initial(54.0))
                .column(Column::initial(30.0))
                .column(Column::remainder().at_least(70.0))
                .header(22.0, |mut h| {
                    for title in ["Group", "Quantity", "Measured", "± 2s", "Accepted", "± 2s", "Diff. %", "MSWD", "n", "Result"] {
                        h.col(|ui| { ui.label(RichText::new(title).strong().size(12.5)); });
                    }
                })
                .body(|body| {
                    body.rows(22.0, rows.len(), |mut row| {
                        let r = &rows[row.index()];
                        let cell = |ui: &mut Ui, text: String| {
                            ui.add(egui::Label::new(RichText::new(text).size(12.5)).selectable(false).truncate());
                        };
                        row.col(|ui| cell(ui, r.group.clone()));
                        row.col(|ui| cell(ui, r.quantity.clone()));
                        let (measured, measured_2s) = theme::fmt_pm_split(r.measured, r.measured_2s);
                        let (accepted, accepted_2s) = theme::fmt_pm_split(r.accepted, r.accepted_2s);
                        row.col(|ui| cell(ui, measured));
                        row.col(|ui| cell(ui, measured_2s));
                        row.col(|ui| cell(ui, accepted));
                        row.col(|ui| cell(ui, accepted_2s));
                        row.col(|ui| cell(ui, format!("{:+.2}", r.diff_pct)));
                        row.col(|ui| cell(ui, format!("{:.2}", r.mswd)));
                        row.col(|ui| cell(ui, r.n.to_string()));
                        row.col(|ui| match r.status {
                            QaStatus::Pass => tag(ui, "Pass", t.ok),
                            QaStatus::Warn => tag(ui, "Warning", t.warn),
                            QaStatus::Alarm => tag(ui, "Alarm", t.alarm),
                            QaStatus::Primary => {
                                ui.label(RichText::new("Primary").color(t.dim).size(12.0)).on_hover_text("Used for normalising, so it agrees by construction");
                            }
                        });
                    });
                });
        });
        let _ = theme::fmt_sig;
    }

    /// Every element with each reference material of the session: measured
    /// over accepted, the material used for calibrating it, and a choice.
    fn quality_side_by_side(&mut self, ui: &mut Ui) {
        let t = self.theme();
        let rows = chemchron_laser_core::drs::calib::material_matrix(&self.session, &self.red);
        let groups = chemchron_laser_core::drs::calib::material_groups(&self.session);
        // only the materials that have at least one element
        let groups: Vec<u64> = groups.into_iter().filter(|g| rows.iter().any(|r| r.cells.iter().any(|c| c.group == *g))).collect();
        if rows.is_empty() || groups.is_empty() {
            crate::theme::info(ui, &t, "No element is calibrated yet, or no reference material has accepted element contents.");
            return;
        }
        let session = &self.session;
        let name = |id: u64| session.group(id).map_or("?".to_string(), |g| g.name.clone());
        let channel_name = |c: usize| session.inputs.channels[c].name.clone();
        let (warn, alarm) = (session.settings.qa.warn_pct.max(5.0), session.settings.qa.alarm_pct.max(10.0));
        let n_suggested = rows.iter().filter(|r| r.suggested.is_some()).count();
        let has_choices = !session.settings.te.channel_group.is_empty();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Measured / accepted − 1 for each reference material (mean of its spots). Framed: the material that calibrates the element. Hover a cell for what calibrating with that material would change; click it to do so.").color(t.dim).size(11.5));
        });
        // what the buttons and cells ask for, applied after the table
        let mut copy: Option<String> = None;
        let mut use_suggested = false;
        let mut clear = false;
        let mut set: Option<(String, u64)> = None;
        ui.horizontal(|ui| {
            if ui.button("Copy table").on_hover_text("As tab-separated text, for a spreadsheet").clicked() {
                let mut text = String::from("Channel\tCalibrated with");
                for g in &groups {
                    text.push_str(&format!("\t{0} (%)\t{0} 2se (%)\t{0} n", name(*g)));
                }
                text.push_str("\tSuggested\n");
                for r in &rows {
                    text.push_str(&format!("{}\t{}", channel_name(r.channel), name(r.cal_group)));
                    for g in &groups {
                        match r.cells.iter().find(|c| c.group == *g) {
                            Some(c) => text.push_str(&format!("\t{:.2}\t{:.2}\t{}", 100.0 * (c.ratio - 1.0), 100.0 * c.ratio2se, c.n)),
                            None => text.push_str("\t\t\t"),
                        }
                    }
                    text.push_str(&format!("\t{}\n", r.suggested.map_or(String::new(), name)));
                }
                copy = Some(text);
            }
            if n_suggested > 0
                && ui
                    .button(format!("Use the suggested material for {n_suggested} elements"))
                    .on_hover_text("Each of those elements is then calibrated with the material that brings the others closest to their accepted values")
                    .clicked()
            {
                use_suggested = true;
            }
            if has_choices && ui.button("All with the calibration reference").on_hover_text("Forget the choices per element").clicked() {
                clear = true;
            }
        });
        ui.add_space(4.0);
        egui::ScrollArea::both().auto_shrink([false, false]).id_salt("qa_side_by_side").show(ui, |ui| {
            egui::Grid::new("qa_matrix").striped(true).spacing([10.0, 3.0]).min_col_width(60.0).show(ui, |ui| {
                ui.label(RichText::new("Channel").strong().size(12.5));
                for g in &groups {
                    ui.label(RichText::new(name(*g)).strong().size(12.5)).on_hover_text("Measured / accepted − 1 (%), mean of its spots");
                    ui.label(RichText::new("± 2se %").strong().size(12.5)).on_hover_text(format!("Uncertainty of the {} value to the left (2se, %)", name(*g)));
                }
                ui.label(RichText::new("Calibrate with").strong().size(12.5));
                ui.label(RichText::new("Others off by").strong().size(12.5)).on_hover_text("Median difference of the other materials from their accepted values with the material used");
                ui.label(RichText::new("Suggested").strong().size(12.5)).on_hover_text("The material that brings the others closest to their accepted values (with three materials or more)");
                ui.label(RichText::new("Others off by then").strong().size(12.5)).on_hover_text("Median difference of the other materials with the suggested material");
                ui.end_row();
                for r in &rows {
                    let ch = channel_name(r.channel);
                    ui.label(RichText::new(&ch).size(12.5));
                    let used = r.cells.iter().find(|c| c.group == r.cal_group).map(|c| c.ratio);
                    for g in &groups {
                        let Some(c) = r.cells.iter().find(|c| c.group == *g) else {
                            ui.label(RichText::new("–").color(t.dim));
                            ui.label("");
                            continue;
                        };
                        let d = 100.0 * (c.ratio - 1.0);
                        let color = if *g == r.cal_group { t.dim } else if d.abs() >= alarm { t.alarm } else if d.abs() >= warn { t.warn } else { t.ok };
                        let text = RichText::new(format!("{d:+.1} %")).color(color).size(12.5);
                        let mut hover = format!("{} in {}: measured / accepted {} ± {} (2se, {} spots).", ch, name(*g), fmt_sig(c.ratio, 4), fmt_sig(c.ratio2se, 2), c.n);
                        if *g == r.cal_group {
                            hover.push_str(" Calibrates this element, so it agrees by construction.");
                        } else if let Some(u) = used {
                            hover.push_str(&format!(" Calibrating {ch} with {} instead would change every unknown's {ch} by {:+.1} %.", name(*g), 100.0 * (u / c.ratio - 1.0)));
                        }
                        let response = if *g == r.cal_group {
                            egui::Frame::NONE.stroke(egui::Stroke::new(1.0, t.accent)).inner_margin(egui::Margin::symmetric(3, 0)).show(ui, |ui| ui.label(text)).inner
                        } else {
                            ui.add(egui::Label::new(text).sense(egui::Sense::click()))
                        };
                        if response.on_hover_text(hover).clicked() && *g != r.cal_group {
                            set = Some((ch.clone(), *g));
                        }
                        ui.label(RichText::new(if c.ratio2se.is_finite() { format!("{:.1}", 100.0 * c.ratio2se) } else { "–".into() }).color(t.dim).size(12.5));
                    }
                    egui::ComboBox::from_id_salt(("cal_with", r.channel)).selected_text(name(r.cal_group)).width(110.0).show_ui(ui, |ui| {
                        for c in &r.cells {
                            if ui.selectable_label(c.group == r.cal_group, name(c.group)).clicked() && c.group != r.cal_group {
                                set = Some((ch.clone(), c.group));
                            }
                        }
                    });
                    let spread = |s: f64| if s.is_finite() { format!("{:.1} %", 100.0 * s) } else { "–".into() };
                    ui.label(RichText::new(spread(r.spread_now)).color(if r.suggested.is_some() { t.text } else { t.dim }).size(12.5));
                    match r.suggested {
                        Some(h) => tag(ui, &name(h), t.warn),
                        None => {
                            ui.label("");
                        }
                    }
                    ui.label(RichText::new(if r.suggested.is_some() { spread(r.spread_suggested) } else { String::new() }).color(t.warn).size(12.5));
                    ui.end_row();
                }
            });
        });
        if let Some(text) = copy {
            ui.ctx().copy_text(text);
            self.say("Copied the table.", false);
        }
        let primary = self.session.settings.te.primary_group;
        let mut choices: Vec<(String, u64)> = Vec::new();
        if use_suggested {
            choices.extend(rows.iter().filter_map(|r| Some((self.session.inputs.channels[r.channel].name.clone(), r.suggested?))));
        }
        choices.extend(set);
        let te = &mut self.session.settings.te;
        if clear {
            te.channel_group.clear();
            self.changed = true;
        }
        for (ch, g) in choices {
            if primary == Some(g) {
                te.channel_group.remove(&ch);
            } else {
                te.channel_group.insert(ch, g);
            }
            self.changed = true;
        }
    }

    /// Each reference spot against the other spots of its group.
    fn quality_spots(&mut self, ui: &mut Ui) {
        let t = self.theme();
        let checks = chemchron_laser_core::drs::calib::spot_checks(&self.session, &self.red);
        if checks.is_empty() {
            crate::theme::info(ui, &t, "No reference material has two spots or more with enough elements to compare.");
            return;
        }
        let n_unlike = checks.iter().filter(|c| c.unlike).count();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("For every element, a spot's counts per µg/g are compared with the three spots of its group nearest in time. \"Pattern off\" is the typical (median) difference element by element once the spot's overall yield is taken out; \"Yield\" is that overall factor. A spot far off while the rest of its group agrees was probably mislabelled or missed; it is then compared with the other reference materials of the session.").color(t.dim).size(11.5));
        });
        if n_unlike > 0 {
            ui.colored_label(t.alarm, format!("{n_unlike} spots don't look like their group. Check them on the Signal page; a mislabelled spot can be moved to the right group there."));
        }
        ui.add_space(4.0);
        let session = &self.session;
        let name = |id: u64| session.group(id).map_or("?".to_string(), |g| g.name.clone());
        let mut rows = checks;
        rows.sort_by(|a, b| b.unlike.cmp(&a.unlike).then(b.off.total_cmp(&a.off)));
        let mut jump = None;
        TableBuilder::new(ui)
            .id_salt("qa_spots")
            .striped(true)
            .column(Column::initial(130.0).clip(true).resizable(true))
            .column(Column::initial(110.0).clip(true).resizable(true))
            .column(Column::initial(84.0))
            .column(Column::initial(70.0))
            .column(Column::initial(96.0))
            .column(Column::initial(70.0))
            .column(Column::initial(120.0))
            .column(Column::initial(110.0).clip(true).resizable(true))
            .column(Column::remainder().at_least(70.0))
            .header(22.0, |mut h| {
                for title in ["Spot", "Group", "Pattern off", "Yield", "Group typical", "Elements", "Result", "Looks like", "Its pattern off"] {
                    h.col(|ui| {
                        ui.label(RichText::new(title).strong().size(12.5));
                    });
                }
            })
            .body(|body| {
                body.rows(22.0, rows.len(), |mut row| {
                    let r = &rows[row.index()];
                    row.col(|ui| {
                        if ui.link(RichText::new(&r.label).size(12.5)).on_hover_text("Show it on the Signal page").clicked() {
                            jump = Some(r.id);
                        }
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(name(r.group)).size(12.5));
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(format!("{:.0} %", 100.0 * r.off)).size(12.5));
                    });
                    row.col(|ui| {
                        let far = r.level > 4.0 || r.level < 0.25;
                        ui.label(RichText::new(format!("× {}", fmt_sig(r.level, 2))).color(if far { t.alarm } else { t.text }).size(12.5))
                            .on_hover_text("Counts per µg/g of the spot over its neighbours in the group, all elements together. Yields scatter by some tens of percent; beyond a factor of 4 it is not the same material.");
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(format!("{:.0} %", 100.0 * r.typical)).color(t.dim).size(12.5));
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(r.n_channels.to_string()).size(12.5));
                    });
                    row.col(|ui| if r.unlike { tag(ui, "Unlike its group", t.alarm) } else { tag(ui, "Fits", t.ok) });
                    row.col(|ui| {
                        if let Some((h, _)) = r.looks_like {
                            ui.label(RichText::new(name(h)).color(t.warn).size(12.5));
                        }
                    });
                    row.col(|ui| {
                        if let Some((_, off)) = r.looks_like {
                            ui.label(RichText::new(format!("{:.0} %", 100.0 * off)).color(t.warn).size(12.5));
                        }
                    });
                });
            });
        if let Some(id) = jump {
            self.selected = Some(id);
            self.page = crate::app::Page::Signal;
        }
    }

    fn qa_limits(&mut self, ui: &mut Ui) {
        let t = self.theme();
        let mut changed = false;
        section(ui, &t, "Limits", |ui| {
            let q = &mut self.session.settings.qa;
            form_row(ui, &t, "Warn at", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut q.warn_pct).speed(0.1).range(0.0..=100.0).suffix(" %")).changed();
            });
            form_row(ui, &t, "Alarm at", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut q.alarm_pct).speed(0.1).range(0.0..=100.0).suffix(" %")).changed();
            });
            form_row(ui, &t, "Discordance flag", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut q.flag_discordance_pct).speed(0.5).range(0.0..=100.0).suffix(" %")).changed();
            });
            form_row(ui, &t, "Common Pb flag", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut q.flag_common_pct).speed(0.1).range(0.0..=100.0).suffix(" %")).changed();
            });
            form_row(ui, &t, "Outlier flag", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut q.flag_outlier_pct).speed(0.5).range(0.0..=100.0).suffix(" %")).changed();
            });
            crate::theme::info(ui, &t, "Trace elements use at least 5 % and 10 %: reference values for elements are less exact than isotope ratios.");
        });
        self.changed |= changed;
        let _ = GroupKind::Sample;
    }
}
