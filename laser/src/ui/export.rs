// SPDX-License-Identifier: GPL-3.0-or-later
//! Export: publication tables with full metadata, IsoplotR input, figures, session.

use crate::app::{sanitize, TraceApp};
use crate::theme::{form_row, group_color, section};
use egui::{RichText, Ui};
use egui_extras::{Column, TableBuilder};
use chemchron_laser_core::export;
use chemchron_laser_core::model::*;

#[derive(Default)]
pub struct ExportState {
    /// What the tables hold (sheets, column blocks, analyses); the groups left out also apply to IsoplotR.
    pub choice: export::ExportChoice,
}

impl TraceApp {
    pub fn page_export(&mut self, ui: &mut Ui) {
        let t = self.theme();
        ui.horizontal(|ui| {
            ui.heading("Export");
            ui.label(RichText::new("Every file states the method, settings and reference values with the numbers.").color(t.dim));
        });
        ui.add_space(6.0);
        egui::Panel::left(crate::theme::layout_id("export_left")).resizable(true).default_size(420.0).size_range(294.0..=1050.0).frame(egui::Frame::NONE).show(ui, |ui| {
            egui::ScrollArea::both().auto_shrink([false, false]).id_salt("export_left").show(ui, |ui| {
                ui.set_width(ui.available_width() - 4.0);
                self.export_files(ui);
                self.export_metadata_form(ui);
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(egui::Margin { left: 10, ..Default::default() })).show(ui, |ui| {
            ui.label(RichText::new("What goes in the metadata").strong());
            ui.add_space(4.0);
            let rows = export::metadata_rows(&self.session, &self.red);
            t.card().inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                ui.set_height(ui.available_height());
                TableBuilder::new(ui)
                    .id_salt("meta_table")
                    .striped(true)
                    .column(Column::initial(230.0).clip(true).resizable(true))
                    .column(Column::remainder().clip(true))
                    .header(20.0, |mut h| {
                        h.col(|ui| { ui.label(RichText::new("Item").strong()); });
                        h.col(|ui| { ui.label(RichText::new("Value").strong()); });
                    })
                    .body(|body| {
                        body.rows(20.0, rows.len(), |mut row| {
                            let (k, v) = &rows[row.index()];
                            row.col(|ui| { ui.add(egui::Label::new(RichText::new(k).size(12.5)).selectable(false).truncate()); });
                            row.col(|ui| {
                                ui.add(egui::Label::new(RichText::new(v).size(12.5).color(t.dim)).selectable(true).truncate()).on_hover_text(v);
                            });
                        });
                    });
            });
        });
    }

    fn write_text(&mut self, name: &str, filter: (&str, &[&str]), text: String) {
        if let Some(path) = rfd::FileDialog::new().set_file_name(name).add_filter(filter.0, filter.1).save_file() {
            match std::fs::write(&path, text) {
                Ok(()) => self.say(format!("Saved {}", path.display()), false),
                Err(e) => self.say(e.to_string(), true),
            }
        }
    }

    fn export_files(&mut self, ui: &mut Ui) {
        let t = self.theme();
        let stem = sanitize(&self.session.name);
        let groups: Vec<(u64, String, [u8; 3])> = self.session.groups.iter().filter(|g| g.kind != GroupKind::Baseline).map(|g| (g.id, g.name.clone(), g.color)).collect();
        let has_upb = self.red.upb.is_some();
        let has_te = self.red.te.is_some();
        let has_inclusions = self.session.selections.iter().any(|s| s.inclusion.is_some());
        section(ui, &t, "Analyses", |ui| {
            ui.label(RichText::new("Groups in the tables and the IsoplotR input").color(t.dim).size(12.0));
            ui.horizontal_wrapped(|ui| {
                for (id, name, color) in &groups {
                    let mut on = !self.export.choice.skip_groups.contains(id);
                    // colour and tick box stay together when the row wraps
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 2, group_color(*color));
                        if ui.checkbox(&mut on, name).changed() {
                            if on {
                                self.export.choice.skip_groups.remove(id);
                            } else {
                                self.export.choice.skip_groups.insert(*id);
                            }
                        }
                    });
                }
            });
            ui.horizontal(|ui| {
                if ui.small_button("All").clicked() {
                    self.export.choice.skip_groups.clear();
                }
                if ui.small_button("None").clicked() {
                    self.export.choice.skip_groups = groups.iter().map(|g| g.0).collect();
                }
                ui.checkbox(&mut self.export.choice.left_out, "Left-out analyses").on_hover_text("Analyses left out of the calculations, marked \"yes\" in the column Left out");
            });
        });
        section(ui, &t, "Results tables", |ui| {
            let c = &mut self.export.choice;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Sheets").color(t.dim));
                ui.checkbox(&mut c.metadata, "Metadata").on_hover_text("Method, settings and reference values (in a CSV: the # lines above the results)");
                ui.checkbox(&mut c.results, "Results").on_hover_text("One row per analysis");
                if has_inclusions {
                    ui.checkbox(&mut c.inclusions, "Inclusions").on_hover_text("Host-subtracted inclusions and assemblage means");
                }
                ui.checkbox(&mut c.qaqc, "QA-QC").on_hover_text("Reference materials against their accepted values");
                if has_upb {
                    ui.checkbox(&mut c.group_ages, "Group ages").on_hover_text("Concordia age and weighted means of every group");
                }
            });
            ui.add_enabled_ui(c.results, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Columns").color(t.dim));
                    ui.checkbox(&mut c.spot_details, "Spot details").on_hover_text("Type, reference material, times, position, spot size, sweeps and flags (label and group always)");
                    if has_upb {
                        ui.checkbox(&mut c.upb_ratios, "U–Pb ratios").on_hover_text("Ratios with every uncertainty, n, outliers and the error correlations");
                        ui.checkbox(&mut c.upb_ages, "U–Pb ages").on_hover_text("Ages with every uncertainty, discordance, Th/U and f206");
                        ui.checkbox(&mut c.corrected, "Common-Pb / ²³⁰Th corrected").on_hover_text("Ratios and ages after the common-Pb and ²³⁰Th corrections");
                    }
                    if has_te {
                        ui.checkbox(&mut c.trace, "Trace elements").on_hover_text("Contents with each uncertainty (also in %), detection limit, n and outliers");
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                for (label, ext, tip) in [
                    ("Export to .xlsx…", "xlsx", "Excel workbook, one sheet for each part ticked"),
                    ("Export to .ods…", "ods", "OpenDocument spreadsheet (LibreOffice), one sheet for each part ticked"),
                    ("Export to .csv…", "csv", "The results with the metadata as # lines; the other parts ticked go to files of their own beside it"),
                ] {
                    if ui.button(label).on_hover_text(tip).clicked() {
                        let filter = match ext {
                            "xlsx" => "Excel",
                            "ods" => "OpenDocument spreadsheet",
                            _ => "CSV",
                        };
                        if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{stem}.{ext}")).add_filter(filter, &[ext]).save_file() {
                            let choice = self.export.choice.clone();
                            let r = match ext {
                                "xlsx" => export::write_xlsx_with(&self.session, &self.red, &choice, &path).map(|_| format!("Saved {}", path.display())),
                                "ods" => export::write_ods_with(&self.session, &self.red, &choice, &path).map(|_| format!("Saved {}", path.display())),
                                _ => export::write_csv_with(&self.session, &self.red, &choice, &path).map(|files| {
                                    if files.len() > 1 { format!("Saved {} and {} more file(s) beside it", path.display(), files.len() - 1) } else { format!("Saved {}", path.display()) }
                                }),
                            };
                            match r {
                                Ok(m) => self.say(m, false),
                                Err(e) => self.say(e, true),
                            }
                        }
                    }
                }
            });
        });
        let iso_groups: Vec<u64> = self
            .session
            .groups
            .iter()
            .filter(|g| g.kind != GroupKind::Baseline && !self.session.rm_of(g.id).is_some_and(|m| m.matrix == "Glass"))
            .map(|g| g.id)
            .filter(|g| !self.export.choice.skip_groups.contains(g))
            .collect();
        if has_upb {
            section(ui, &t, "IsoplotR input", |ui| {
                ui.label(RichText::new("U-Pb formats 1 and 2, with propagated uncertainties at 1 sigma, IsoplotR's default. The groups ticked above, without glasses and left-out analyses.").color(t.dim).size(12.0));
                let chosen = &iso_groups;
                ui.horizontal(|ui| {
                    if ui.button("Wetherill (format 1)…").clicked() {
                        let text = export::isoplotr_text(&self.session, &self.red, export::IsoplotFormat::Wetherill, chosen);
                        self.write_text(&format!("{stem}_isoplotr_wetherill.csv"), ("CSV", &["csv"]), text);
                    }
                    if ui.button("Tera-Wasserburg (format 2)…").clicked() {
                        let text = export::isoplotr_text(&self.session, &self.red, export::IsoplotFormat::TeraWasserburg, chosen);
                        self.write_text(&format!("{stem}_isoplotr_tw.csv"), ("CSV", &["csv"]), text);
                    }
                });
            });
        }
        if self.embedded {
            // inside ChemChron the session is saved from the header ("Save laser session")
            section(ui, &t, "Combined results", |ui| {
                crate::theme::info(ui, &t, "Sends the ratios, ages and element contents of every analysis to Combined results, linked to EPMA analyses with the same label (spots without one become rows of their own). Send again after changing the reduction.");
                match self.sent_revision {
                    Some(r) if r != self.revision => {
                        ui.colored_label(t.warn, "The results changed since they were last sent: send them again to update Combined results.");
                    }
                    Some(_) => {
                        ui.colored_label(t.ok, "Combined results has the current results.");
                    }
                    None => {}
                }
                let has_common = self.session.settings.upb.common_method != CommonPbMethod::None;
                let has_th = self.session.settings.upb.th230_enabled;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("U–Pb ratios").color(t.dim));
                    ui.radio_value(&mut self.send_ratios, crate::app::SendRatios::Measured, "as measured");
                    ui.add_enabled(has_common, egui::RadioButton::new(self.send_ratios == crate::app::SendRatios::CommonPb, "common-Pb corrected"))
                        .on_disabled_hover_text("Choose a common-Pb method on Corrections")
                        .clicked()
                        .then(|| self.send_ratios = crate::app::SendRatios::CommonPb);
                    ui.add_enabled(has_common && has_th, egui::RadioButton::new(self.send_ratios == crate::app::SendRatios::CommonPbTh230, "common Pb + ²³⁰Th corrected"))
                        .on_disabled_hover_text("Needs a common-Pb method and the 230Th correction on Corrections")
                        .clicked()
                        .then(|| self.send_ratios = crate::app::SendRatios::CommonPbTh230);
                });
                if ui.button(RichText::new("Send to Combined results").strong()).clicked() {
                    self.request_push = true;
                }
            });
            return;
        }
        section(ui, &t, "Session", |ui| {
            crate::theme::info(ui, &t, "Selections and settings as readable text. Raw files are referenced by path and fingerprint, not copied.");
            if let Some(p) = &self.session_path {
                ui.label(RichText::new(p.display().to_string()).color(t.dim).size(11.5));
            }
            ui.horizontal(|ui| {
                if ui.button("Save session").clicked() {
                    self.save(None);
                }
                if ui.button("Save a copy…").clicked() {
                    if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{stem}.laser.json")).add_filter("ChemChron laser session", &["json"]).save_file() {
                        self.save(Some(path));
                    }
                }
            });
        });
    }

    fn export_metadata_form(&mut self, ui: &mut Ui) {
        let t = self.theme();
        let mut changed = false;
        section(ui, &t, "About this analysis", |ui| {
            ui.label(RichText::new("For the methods table in a paper. Spot size and repetition rate come from the laser log.").color(t.dim).size(12.0));
            let m = &mut self.session.metadata;
            for (label, value) in [
                ("Laboratory", &mut m.laboratory),
                ("Operator", &mut m.operator),
                ("Mass spectrometer", &mut m.instrument),
                ("Laser system", &mut m.laser),
                ("Carrier gas", &mut m.carrier_gas),
                ("Notes", &mut m.notes),
            ] {
                form_row(ui, &t, label, |ui| {
                    changed |= ui.add(egui::TextEdit::singleline(value).desired_width(260.0)).lost_focus();
                });
            }
        });
        self.changed |= changed;
    }
}
