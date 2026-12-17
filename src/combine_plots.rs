// SPDX-License-Identifier: GPL-3.0-or-later
//! Combine plots: concordia, isotopic weighted mean, REE diagram,
//! composition plots and chemical against isotopic ages.

use crate::app::ChemApp;
use crate::epma::{group_choices, group_picker, group_rows, GroupPick};
use crate::epma_pages::{offer, save_fig};
use crate::figure::{self, Figure};
use crate::plots::{self, Bar, Colors};
use chemchron_core::columns::{display_name, plottable_fields};
use chemchron_core::concordia::{concordia_age, discordia, reject_concordia_outliers, Pt};
use chemchron_core::row::*;
use chemchron_core::upb::{has_upb, upb_rejection};
use chemchron_core::upbstats::{age_type_label, concordia_data, isotopic_weighted_mean, preferred_age_type, systematic_for, AGE_TYPES};
use egui::{Color32, RichText, Ui};
use chemchron_laser::theme::{fmt_pm, segmented, stat};

fn sel_state(app: &ChemApp) -> &crate::rowtable::TableState {
    crate::epma_pages::selection_state(app)
}

fn age_type_combo(ui: &mut Ui, id: &str, v: &mut String) {
    egui::ComboBox::from_id_salt(id).selected_text(age_type_label(v)).show_ui(ui, |ui| {
        for t in AGE_TYPES {
            ui.selectable_value(v, t.to_string(), age_type_label(t));
        }
    });
}

/// The concordia curve and its age labels: a red that reads on the dark window
/// and on the white page of a saved figure.
const CONCORDIA_RED: Color32 = Color32::from_rgb(200, 40, 45);

pub fn page_concordia(app: &mut ChemApp, ui: &mut Ui) {
    let t = app.theme();
    ui.heading("Concordia");
    let choices = group_choices(&app.data.rows, true);
    let reject = app.settings.reject_outliers;
    {
        let c = &mut app.combine;
        let before = (c.conc_group.clone(), c.conc_wetherill);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Analyses").color(t.dim));
            group_picker(ui, "conc_group", &mut c.conc_group, &choices);
            segmented(ui, &t, &mut c.conc_wetherill, &[(false, "Tera–Wasserburg"), (true, "Wetherill")]);
            ui.checkbox(&mut c.conc_show_disc, "Show discordant / imprecise / excluded");
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut c.conc_age, "Concordia age");
            ui.add_enabled(c.conc_age, egui::Checkbox::new(&mut c.conc_decay, "incl. decay-constant errors"));
            ui.separator();
            ui.checkbox(&mut c.conc_discordia, "Discordia");
            ui.add_enabled(c.conc_discordia, egui::Checkbox::new(&mut c.conc_anchor, "anchor lower intercept at"));
            ui.add_enabled(c.conc_discordia && c.conc_anchor, egui::DragValue::new(&mut c.conc_anchor_ma).suffix(" Ma").range(0.0..=4500.0));
        });
        // another group or diagram starts from the whole view again (as in the laser part)
        if before != (c.conc_group.clone(), c.conc_wetherill) {
            c.conc_view = chemchron_laser::plot::View::default();
        }
    }
    let idx = group_rows(&app.data.rows, &app.combine.conc_group.clone(), sel_state(app));
    let rows: Vec<&Row> = idx.iter().map(|i| &app.data.rows[*i]).collect();
    let crit = app.settings.upb.criteria();
    let group_colors = app.group_colors();
    let colors = Colors::for_rows(&group_colors, &rows);
    let wetherill = app.combine.conc_wetherill;
    // all spots (once each), with whether they are used
    let all_rows: Vec<&Row> = rows.iter().copied().filter(|r| has_upb(r)).collect();
    let mut shown = Vec::new();
    for (i, x, sx, y, sy, rho) in concordia_data(&all_rows, wetherill) {
        let r = all_rows[i];
        let used = upb_rejection(r, &crit).is_none();
        if !used && !app.combine.conc_show_disc {
            continue;
        }
        let why = upb_rejection(r, &crit).map(|w| format!(" ({w})")).unwrap_or_default();
        shown.push((i, x, sx, y, sy, rho, colors.of(r), used, format!("{}{why}", text(r, "Label"))));
    }
    let incl: Vec<&Row> = all_rows.iter().copied().filter(|r| upb_rejection(r, &crit).is_none()).collect();
    let tw: Vec<Pt> = concordia_data(&incl, false).into_iter().map(|(_, x, sx, y, sy, r)| (x, sx, y, sy, r)).collect();
    let mut kept = tw.clone();
    let mut n_rej = 0;
    if reject && tw.len() > 2 {
        let (k, r) = reject_concordia_outliers(&tw, app.settings.rejection_sigma, 2);
        n_rej = r.len();
        kept = k.into_iter().map(|i| tw[i]).collect();
    }
    let decay = app.settings.decay.clone();
    let rel = (decay.lambda_238_rel_1s_pct / 100.0, decay.lambda_235_rel_1s_pct / 100.0);
    let ca = if app.combine.conc_age && !kept.is_empty() { concordia_age(&kept, &decay, if app.combine.conc_decay { Some(rel) } else { None }) } else { None };
    let dc = if app.combine.conc_discordia {
        let anchor = if app.combine.conc_anchor { Some(app.combine.conc_anchor_ma) } else { None };
        discordia(&tw, &decay, anchor)
    } else {
        None
    };
    let mut fig = plots::concordia(&shown, wetherill, &decay, ca.as_ref(), dc.as_ref(), &app.combine.conc_group.label(), CONCORDIA_RED, t.curve, app.combine.conc_view.window);
    if let Some(c) = &ca {
        let (sys, src) = systematic_for(&chemchron_core::pipeline::upb_options(&app.settings, false).systematic, &incl, "concordia", app.settings.upb.systematic_pct);
        let s2 = sys / 100.0 * c.age_ma;
        let total = (c.age_2s_ma.powi(2) + s2 * s2).sqrt();
        fig.notes.push(format!("With the systematic term ({sys:.2} %, {src}): {:.2} ± {:.2} Ma{}", c.age_ma, total, if n_rej > 0 { format!(" · {n_rej} spots rejected as outliers") } else { String::new() }));
    }
    fig.legend = colors.legend();
    let row_ids: Vec<String> = all_rows.iter().map(|r| text(r, "Row_ID")).collect();
    let n_shown = shown.len();
    let mut save = false;
    let colour_list = colour_groups(app);
    ui.horizontal(|ui| {
        if let Some(c) = &ca {
            stat(ui, &t, "Concordia age (Ma)", &fmt_pm(c.age_ma, c.age_2s_ma), t.accent, 170.0);
            stat(ui, &t, "MSWD", &format!("{:.2}", c.mswd), t.text, 70.0);
            stat(ui, &t, "n", &c.n.to_string(), t.text, 50.0);
        }
        if let Some(d) = &dc {
            for i in &d.intercepts {
                stat(ui, &t, if i.anchored { "Anchored intercept" } else { "Intercept (Ma)" }, &fmt_pm(i.age_ma, i.age_2s_ma), t.text, 150.0);
            }
        }
        save = ui.button("Save figure…").clicked();
        colour_menu(ui, &colour_list);
        if ui
            .add_enabled(app.combine.conc_view.window.is_some(), egui::Button::new("Reset view"))
            .on_hover_text("Show all analyses again (double-clicking the plot does the same)")
            .clicked()
        {
            app.combine.conc_view = chemchron_laser::plot::View::default();
        }
    });
    let fig = crate::figure::with_view(fig, &app.combine.conc_view);
    offer(app, &fig, if wetherill { "concordia_wetherill" } else { "concordia_tw" });
    if save {
        save_fig(app, &fig, if wetherill { "concordia_wetherill" } else { "concordia_tw" });
    }
    if n_shown == 0 {
        ui.label(RichText::new("No U–Pb spots in this choice. Link laser data first (Link laser data).").color(t.warn));
        return;
    }
    let h = ui.available_height() - 10.0;
    let ev = figure::show(ui, &t, &fig, &mut app.combine.conc_view, h);
    if let Some(local) = ev.clicked {
        if let Some(i) = row_ids.get(local).and_then(|l| app.data.index_of(l)) {
            toggle_upb(app, i);
        }
    }
}

fn toggle_upb(app: &mut ChemApp, i: usize) {
    app.data.checkpoint("Include / leave out of U–Pb averages");
    if chemchron_core::upb::included_in_upb(&app.data.rows[i]) {
        set(&mut app.data.rows[i], "UPb_Include", serde_json::Value::Bool(false));
    } else {
        app.data.rows[i].remove("UPb_Include");
    }
    app.data.refresh(&app.settings);
}

pub fn page_upb_mean(app: &mut ChemApp, ui: &mut Ui) {
    let t = app.theme();
    ui.heading("U–Pb weighted mean");
    let choices = group_choices(&app.data.rows, true);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Analyses").color(t.dim));
        group_picker(ui, "iwm_group", &mut app.combine.iwm_group, &choices);
        ui.label("Age");
        age_type_combo(ui, "iwm_type", &mut app.combine.iwm_type);
        ui.checkbox(&mut app.combine.iwm_show_disc, "Show discordant / imprecise");
        let mut rank = app.settings.rank_by_age;
        if ui.checkbox(&mut rank, "Rank by age").changed() {
            app.settings.rank_by_age = rank;
            app.save_settings();
        }
    });
    let idx = group_rows(&app.data.rows, &app.combine.iwm_group.clone(), sel_state(app));
    let rows: Vec<&Row> = idx.iter().map(|i| &app.data.rows[*i]).collect();
    let ty = app.combine.iwm_type.clone();
    let crit = app.settings.upb.criteria();
    let opts = chemchron_core::pipeline::upb_options(&app.settings, false);
    let (sys, src) = systematic_for(&opts.systematic, &rows, &ty, app.settings.upb.systematic_pct);
    let reject = app.settings.reject_outliers;
    let w = isotopic_weighted_mean(&rows, &ty, sys, reject, app.settings.rejection_sigma, &crit);
    let group_colors = app.group_colors();
    let colors = Colors::for_rows(&group_colors, &rows);
    let split = chemchron_core::upbstats::split_spots(&rows, &ty, &crit);
    let mut bars: Vec<Bar> = Vec::new();
    let rejected: Vec<usize> = w.as_ref().map(|w| w.wm.rejected_idx.clone()).unwrap_or_default();
    for (i, a, s) in &split.used {
        bars.push(Bar { id: idx[*i], group: Colors::group_of(rows[*i]), label: format!("{}{}", text(rows[*i], "Label"), if rejected.contains(i) { " (rejected)" } else { "" }), age: *a, s2: 2.0 * s, used: !rejected.contains(i), color: colors.of(rows[*i]) });
    }
    if app.combine.iwm_show_disc {
        for (i, a, s) in &split.rejected {
            let why = upb_rejection(rows[*i], &crit).unwrap_or("");
            bars.push(Bar { id: idx[*i], group: Colors::group_of(rows[*i]), label: format!("{} ({why})", text(rows[*i], "Label")), age: *a, s2: 2.0 * s, used: false, color: colors.of(rows[*i]) });
        }
    }
    let mean = w.as_ref().map(|w| (w.wm.mean, w.wm.total_2s, w.wm.mswd, w.wm.p_value));
    if app.combine.iwm_group == GroupPick::Selection && !app.settings.rank_by_age {
        crate::epma_pages::order_like_table(app, &mut bars);
    }
    let mut fig = plots::weighted_mean(&mut bars, mean, &app.combine.iwm_group.label(), &format!("{} age (Ma)", age_type_label(&ty)), app.settings.rank_by_age, t.accent);
    if let Some(w) = &w {
        fig.notes.push(format!(
            "Weighted mean {:.2} ± {:.2} Ma (2σ incl. systematic {sys:.2} % [{src}]; analytical {:.2}{}) · MSWD {:.2}, P = {:.3}, n = {} · {} discordant/imprecise not used{}",
            w.wm.mean,
            w.wm.total_2s,
            w.wm.expanded_2s,
            if w.wm.inflated { " incl. √MSWD" } else { "" },
            w.wm.mswd,
            w.wm.p_value,
            w.wm.n,
            w.discordant.len(),
            if w.n_duplicates > 0 { format!(" · {} repeated spots counted once", w.n_duplicates) } else { String::new() }
        ));
    }
    if ty == "t68" && preferred_age_type(&rows) == "t76" {
        fig.notes.push("Median ²⁰⁶Pb/²³⁸U age above 1000 Ma: ²⁰⁷Pb/²⁰⁶Pb ages are usually preferred.".into());
    }
    let mut save = false;
    let colour_list = colour_groups(app);
    ui.horizontal(|ui| {
        match &w {
            Some(w) => {
                stat(ui, &t, "Weighted mean (Ma)", &fmt_pm(w.wm.mean, w.wm.total_2s), t.accent, 170.0);
                stat(ui, &t, "MSWD", &format!("{:.2}", w.wm.mswd), if w.wm.inflated { t.warn } else { t.text }, 70.0);
                stat(ui, &t, "n", &w.wm.n.to_string(), t.text, 50.0);
            }
            None => {
                ui.label(RichText::new("A weighted mean needs at least 2 usable spots.").color(t.warn));
            }
        }
        save = ui.button("Save figure…").clicked();
        colour_menu(ui, &colour_list);
    });
    let fig = crate::figure::with_view(fig, &app.combine.iwm_view);
    offer(app, &fig, "weighted_mean_upb");
    if save {
        save_fig(app, &fig, "weighted_mean_upb");
    }
    let h = ui.available_height() - 10.0;
    let ev = figure::show(ui, &t, &fig, &mut app.combine.iwm_view, h);
    if let Some(i) = ev.clicked {
        toggle_upb(app, i);
    }
}

fn multi_groups(ui: &mut Ui, id: &str, sel: &mut Vec<GroupPick>, choices: &[GroupPick]) {
    if sel.is_empty() {
        sel.extend(choices.iter().filter(|c| matches!(c, GroupPick::Flag(..))).cloned());
    }
    // "nothing chosen" is kept as a lone GroupPick::None, as an empty list means all sample groups
    let n = sel.iter().filter(|c| **c != GroupPick::None).count();
    chemchron_laser::theme::sticky_menu(ui, format!("Groups ({n})"), |ui| {
        ui.push_id(id, |ui| {
            ui.horizontal(|ui| {
                if ui.small_button("Select all").clicked() {
                    sel.clear();
                    sel.extend(choices.iter().cloned());
                }
                if ui.small_button("Unselect all").clicked() {
                    *sel = vec![GroupPick::None];
                }
            });
            ui.separator();
            for c in choices {
                let mut on = sel.contains(c);
                if ui.checkbox(&mut on, c.label()).changed() {
                    sel.retain(|x| *x != GroupPick::None);
                    if on {
                        sel.push(c.clone());
                    } else {
                        sel.retain(|x| x != c);
                    }
                    if sel.is_empty() {
                        *sel = vec![GroupPick::None];
                    }
                }
            }
            ui.separator();
            if ui.button("All sample groups").clicked() {
                sel.clear();
                sel.extend(choices.iter().filter(|c| matches!(c, GroupPick::Flag(..))).cloned());
            }
        });
    });
}

fn rows_of_groups(app: &ChemApp, sel: &[GroupPick]) -> Vec<usize> {
    let mut v: Vec<usize> = Vec::new();
    for g in sel {
        for i in group_rows(&app.data.rows, g, sel_state(app)) {
            if !v.contains(&i) {
                v.push(i);
            }
        }
    }
    v
}

pub fn page_ree(app: &mut ChemApp, ui: &mut Ui) {
    let t = app.theme();
    ui.heading("REE diagram (chondrite-normalised)");
    let choices = group_choices(&app.data.rows, true);
    let mut norm_name = app.settings.norm.active.clone();
    {
        let c = &mut app.combine;
        ui.horizontal_wrapped(|ui| {
            multi_groups(ui, "ree_groups", &mut c.ree_sel, &choices);
            let mut mode = (c.ree_groups, c.ree_range);
            if segmented(ui, &t, &mut mode, &[((false, false), "Each analysis"), ((true, false), "Median + IQR per group"), ((true, true), "Median + min–max per group")]) {
                c.ree_groups = mode.0;
                c.ree_range = mode.1;
            }
            ui.checkbox(&mut c.ree_y, "Include Y (between Dy and Ho)");
            ui.label("Values");
            egui::ComboBox::from_id_salt("ree_src").selected_text(c.ree_src.label()).show_ui(ui, |ui| {
                for s in chemchron_core::ree::Source::ALL {
                    ui.selectable_value(&mut c.ree_src, s, s.label());
                }
            });
            ui.label("Normalised to");
            egui::ComboBox::from_id_salt("ree_norm").selected_text(norm_name.clone()).show_ui(ui, |ui| {
                for s in &app.settings.norm.sets {
                    ui.selectable_value(&mut norm_name, s.name.clone(), &s.name);
                }
            });
        });
    }
    if norm_name != app.settings.norm.active {
        app.settings.norm.active = norm_name;
        app.save_settings();
    }
    let idx = rows_of_groups(app, &app.combine.ree_sel.clone());
    let rows: Vec<&Row> = idx.iter().map(|i| &app.data.rows[*i]).filter(|r| flag(r, "Include_In_Average", true)).collect();
    let group_colors = app.group_colors();
    let colors = Colors::for_rows(&group_colors, &rows);
    let norm = app.settings.norm.by_name(&app.settings.norm.active).clone();
    let group_of = |r: &Row| if truthy(r, "Is_Reference") { text(r, "Reference") } else { text(r, "Flag") };
    let fig = plots::ree_diagram(&rows, &norm, app.combine.ree_y, app.combine.ree_src, app.combine.ree_groups, app.combine.ree_range, "REE pattern", &colors, &group_of);
    let mut save = false;
    let colour_list = colour_groups(app);
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} analyses. Undetermined or below-d.l. elements are bridged with a dashed line. LA-ICP-MS values repeated within a grain count once in group medians.", rows.len())).color(t.dim).size(12.0));
        save = ui.button("Save figure…").clicked();
        colour_menu(ui, &colour_list);
    });
    let fig = crate::figure::with_view(fig, &app.combine.ree_view);
    offer(app, &fig, "ree_diagram");
    if save {
        save_fig(app, &fig, "ree_diagram");
    }
    let h = ui.available_height() - 10.0;
    figure::show(ui, &t, &fig, &mut app.combine.ree_view, h);
}

const COMP_KINDS: [&str; 4] = ["Ternary Mnz–Cher–Ht (monazite)", "Exchange vector (monazite)", "X–Y plot", "Ternary (choose fields)"];

pub fn page_composition(app: &mut ChemApp, ui: &mut Ui) {
    let t = app.theme();
    ui.heading("Composition plots");
    let choices = group_choices(&app.data.rows, true);
    let mut fields = plottable_fields(&app.data.active);
    // garnet and melt quantities only when there are such analyses (no A/CNK for garnet alone)
    let keep = chemchron_core::columns::keep_for_minerals(fields.iter().map(|f| f.1.clone()).collect(), app.data.rows.iter());
    fields.retain(|f| keep.contains(&f.1));
    for el in &app.data.trace {
        fields.push(("Trace elements (µg/g)".into(), format!("{el}_ppm"), format!("{el} (µg/g)")));
    }
    for f in ["UPb_t68_Ma", "UPb_t76_Ma", "UPb_t82_Ma", "UPb_Disc76_pct"] {
        fields.push(("U–Pb".into(), f.into(), display_name(f)));
    }
    {
        let c = &mut app.combine;
        ui.horizontal_wrapped(|ui| {
            multi_groups(ui, "comp_groups", &mut c.comp_sel, &choices);
            for (i, k) in COMP_KINDS.iter().enumerate() {
                ui.selectable_value(&mut c.comp_kind, i, *k);
            }
        });
        if c.comp_kind >= 2 {
            ui.horizontal_wrapped(|ui| {
                let pick = |ui: &mut Ui, id: &str, v: &mut String| {
                    egui::ComboBox::from_id_salt(id).selected_text(display_name(v)).width(170.0).show_ui(ui, |ui| {
                        let mut last = String::new();
                        for (g, f, l) in &fields {
                            if *g != last {
                                ui.label(RichText::new(g).strong());
                                last = g.clone();
                            }
                            ui.selectable_value(v, f.clone(), l);
                        }
                    });
                };
                ui.label(if c.comp_kind == 2 { "x" } else { "A" });
                pick(ui, "comp_x", &mut c.comp_x);
                ui.label(if c.comp_kind == 2 { "y" } else { "B" });
                pick(ui, "comp_y", &mut c.comp_y);
                if c.comp_kind == 3 {
                    ui.label("C");
                    pick(ui, "comp_z", &mut c.comp_z);
                } else {
                    ui.checkbox(&mut c.comp_log, "log y");
                }
            });
        }
    }
    // another kind of plot or other fields: the screen zoom of the previous one does not fit
    {
        let c = &mut app.combine;
        let key = format!("{}|{}|{}|{}|{}", c.comp_kind, c.comp_x, c.comp_y, c.comp_z, c.comp_log);
        if key != c.comp_view_key {
            c.comp_view.window = None;
            c.comp_view_key = key;
        }
    }
    let idx = rows_of_groups(app, &app.combine.comp_sel.clone());
    let rows: Vec<&Row> = idx.iter().map(|i| &app.data.rows[*i]).filter(|r| !truthy(r, "No_EPMA") || app.combine.comp_kind == 2).collect();
    let group_colors = app.group_colors();
    let colors = Colors::for_rows(&group_colors, &rows);
    let frame = if t.dark { Color32::from_rgb(200, 200, 200) } else { Color32::from_rgb(68, 68, 68) };
    let c = &app.combine;
    let (fig, n): (Figure, usize) = match c.comp_kind {
        0 => plots::ternary(&rows, ["X_monazite", "X_cheralite", "X_huttonite"], ["Mnz", "Cher", "Ht"], "Mnz–Cher–Ht ternary", &colors, frame, c.comp_tern_zoom),
        1 => plots::exchange_vector(&rows, "Exchange vector diagram", &colors),
        2 => plots::binary(&rows, &c.comp_x, &c.comp_y, &display_name(&c.comp_x), &display_name(&c.comp_y), "X–Y plot", &colors, c.comp_log, c.comp_xy_range),
        _ => {
            let (a, b, z) = (display_name(&c.comp_x), display_name(&c.comp_y), display_name(&c.comp_z));
            plots::ternary(&rows, [&c.comp_x, &c.comp_y, &c.comp_z], [&a, &b, &z], "Ternary", &colors, frame, c.comp_tern_zoom)
        }
    };
    // zoom: a corner of the ternary, or the axes of the X–Y plot (saved figures keep it)
    let kind = app.combine.comp_kind;
    let tern_fields: Option<[String; 3]> = match kind {
        0 => Some(["X_monazite".into(), "X_cheralite".into(), "X_huttonite".into()]),
        3 => Some([c.comp_x.clone(), c.comp_y.clone(), c.comp_z.clone()]),
        _ => None,
    };
    let fit = tern_fields.as_ref().and_then(|fl| plots::ternary_fit(&rows, [&fl[0], &fl[1], &fl[2]]));
    let current = (fig.x, fig.y);
    ui.horizontal_wrapped(|ui| {
        let c = &mut app.combine;
        if tern_fields.is_some() {
            ui.label(RichText::new("Zoom").color(t.dim));
            if ui.selectable_label(c.comp_tern_zoom.is_none(), "Whole triangle").clicked() {
                c.comp_tern_zoom = None;
            }
            if ui.add_enabled(fit.is_some(), egui::Button::new("Zoom to the analyses")).on_hover_text("The smallest triangle (a corner of the whole one) that holds all plotted analyses").clicked() {
                c.comp_tern_zoom = fit;
            }
            if let Some(z) = &mut c.comp_tern_zoom {
                ui.label(RichText::new("lowest value of").color(t.dim).size(12.0));
                for (k, name) in ["A", "B", "C"].iter().enumerate() {
                    ui.label(*name);
                    ui.add(egui::DragValue::new(&mut z[k]).speed(0.005).range(0.0..=0.99).max_decimals(3));
                }
                if z.iter().sum::<f64>() >= 0.99 {
                    ui.colored_label(t.alarm, "the three together must stay below 1");
                }
            }
        } else if kind == 2 {
            ui.label(RichText::new("Axes").color(t.dim));
            if ui.selectable_label(c.comp_xy_range.is_none(), "Fit the data").clicked() {
                c.comp_xy_range = None;
            }
            if ui.selectable_label(c.comp_xy_range.is_some(), "Set by hand").clicked() && c.comp_xy_range.is_none() {
                c.comp_xy_range = Some([current.0 .0, current.0 .1, current.1 .0, current.1 .1]);
            }
            if let Some(r) = &mut c.comp_xy_range {
                for (k, name) in ["x from", "to", "y from", "to"].iter().enumerate() {
                    ui.label(RichText::new(*name).color(t.dim).size(12.0));
                    let sp = (r[k].abs() * 0.005).max(1e-4);
                    ui.add(egui::DragValue::new(&mut r[k]).speed(sp).max_decimals(4));
                }
            }
        }
    });
    let mut save = false;
    let colour_list = colour_groups(app);
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{n} of {} analyses plotted (others lack the values; the Mnz–Cher–Ht ternary and the exchange vector need monazite or xenotime)", rows.len())).color(t.dim).size(12.0));
        save = ui.button("Save figure…").clicked();
        colour_menu(ui, &colour_list);
        chemchron_laser::theme::info(ui, &t, "Zoom on every plot: turn the mouse wheel over it, drag to move, double-click to go back to the whole plot. Ternaries also zoom to a corner with Zoom to the analyses, the X–Y plot takes typed axis ranges. A saved figure shows what you see.");
    });
    let fig = crate::figure::with_view(fig, &app.combine.comp_view);
    offer(app, &fig, "composition");
    if save {
        save_fig(app, &fig, "composition");
    }
    let h = ui.available_height() - 10.0;
    figure::show(ui, &t, &fig, &mut app.combine.comp_view, h);
}

pub fn page_compare(app: &mut ChemApp, ui: &mut Ui) {
    let t = app.theme();
    ui.heading("Chemical against U–Pb ages");
    chemchron_laser::theme::info(ui, &t, "Analyses with both an EPMA chemical age and a linked laser age. The 1:1 line marks agreement; the lower plot shows the age distributions.");
    ui.horizontal(|ui| {
        ui.label("U–Pb age");
        age_type_combo(ui, "cmp_type", &mut app.combine.cmp_type);
        ui.label("Bandwidth (Ma, 0 = automatic)");
        ui.add(egui::DragValue::new(&mut app.combine.kde_bw).range(0.0..=1000.0));
    });
    let ty = app.combine.cmp_type.clone();
    let crit = app.settings.upb.criteria();
    let group_colors = app.group_colors();
    let colors = Colors::for_rows(&group_colors, &app.data.rows.iter().collect::<Vec<_>>());
    let mut fig = Figure::new("", "Chemical age (Ma)", &format!("{} age (Ma)", age_type_label(&ty)));
    let mut n = 0;
    let mut chem = Vec::new();
    let mut iso = Vec::new();
    for (i, r) in app.data.rows.iter().enumerate() {
        if !flag(r, "Include_In_Average", true) {
            continue;
        }
        if let Some(a) = num(r, "Age_Ma") {
            if chemchron_core::stats::usable_for_age_statistics(r) && !truthy(r, "Is_Reference") {
                chem.push(a);
            }
        }
        if has_upb(r) && chemchron_core::upb::included_in_upb(r) && upb_rejection(r, &crit).is_none() && !truthy(r, "Is_Reference") {
            if let Some((a, _)) = chemchron_core::upbstats::age_and_sigma(r, &ty) {
                iso.push(a);
            }
        }
        let (Some((ca, cs)), Some((ia, is))) = (chemchron_core::stats::row_age_sigma(r), chemchron_core::upbstats::age_and_sigma(r, &ty)) else { continue };
        let c = colors.of(r);
        fig.items.push(crate::figure::Item::Line { pts: vec![(ca - 2.0 * cs, ia), (ca + 2.0 * cs, ia)], color: c, width: 1.0, dashed: false });
        fig.items.push(crate::figure::Item::Line { pts: vec![(ca, ia - 2.0 * is), (ca, ia + 2.0 * is)], color: c, width: 1.0, dashed: false });
        fig.marker(ca, ia, c, Some(i), vec![text(r, "Label"), format!("chemical {ca:.1} ± {:.1}", 2.0 * cs), format!("{} {ia:.1} ± {:.1}", age_type_label(&ty), 2.0 * is)]);
        n += 1;
    }
    fig.fit(0.08);
    let lo = fig.x.0.min(fig.y.0);
    let hi = fig.x.1.max(fig.y.1);
    fig.dashed(vec![(lo, lo), (hi, hi)], t.dim, 1.0);
    fig.legend = colors.legend();
    fig.notes.push(format!("{n} analyses with both ages (2σ analytical + excess)"));
    let kde = plots::age_distribution(&[("Chemical (EPMA)".into(), chem, t.accent), (format!("{} (laser)", age_type_label(&ty)), iso, Color32::from_rgb(227, 169, 72))], app.combine.kde_bw, "");
    let mut save = (false, false);
    ui.horizontal(|ui| {
        save.0 = ui.button("Save comparison figure…").clicked();
        save.1 = ui.button("Save distribution figure…").clicked();
    });
    let fig = crate::figure::with_view(fig, &app.combine.cmp_view);
    offer(app, &fig, "chemical_vs_upb");
    if save.0 {
        save_fig(app, &fig, "chemical_vs_upb");
    }
    if save.1 {
        save_fig(app, &kde, "age_distribution");
    }
    let h = (ui.available_height() - 20.0) * 0.6;
    figure::show(ui, &t, &fig, &mut app.combine.cmp_view, h);
    let h2 = ui.available_height() - 10.0;
    figure::show(ui, &t, &kde, &mut app.combine.kde_view, h2);
}

/// Age distributions (kernel density) of chosen groups: chemical ages, U–Pb
/// ages, or both side by side.
pub fn page_age_distribution(app: &mut ChemApp, ui: &mut Ui) {
    let t = app.theme();
    ui.heading("Age distribution");
    chemchron_laser::theme::info(ui, &t, "Kernel density of the ages of the chosen groups (analyses included in averages; U–Pb ages that pass the acceptance criteria). Each age is marked on the axis.");
    let choices = group_choices(&app.data.rows, true);
    {
        let c = &mut app.combine;
        ui.horizontal_wrapped(|ui| {
            multi_groups(ui, "dist_groups", &mut c.dist_sel, &choices);
            segmented(ui, &t, &mut c.dist_kind, &[(0, "Chemical ages"), (1, "U–Pb ages"), (2, "Both")]);
            if c.dist_kind > 0 {
                ui.label("U–Pb age");
                age_type_combo(ui, "dist_type", &mut c.dist_type);
            }
            ui.checkbox(&mut c.dist_pool, "All chosen groups as one curve");
            ui.label("Bandwidth (Ma, 0 = automatic)");
            ui.add(egui::DragValue::new(&mut c.dist_bw).range(0.0..=1000.0));
        });
    }
    let ty = app.combine.dist_type.clone();
    let crit = app.settings.upb.criteria();
    let group_colors = app.group_colors();
    let sel = app.combine.dist_sel.clone();
    let kind = app.combine.dist_kind;
    let mut series: Vec<(String, Vec<f64>, Color32)> = Vec::new();
    let groups: Vec<(String, Vec<usize>)> = if app.combine.dist_pool {
        vec![("All chosen".to_string(), rows_of_groups(app, &sel))]
    } else {
        sel.iter().map(|g| (g.label(), group_rows(&app.data.rows, g, sel_state(app)))).collect()
    };
    for (gi, (name, idx)) in groups.iter().enumerate() {
        let mut chem = Vec::new();
        let mut iso = Vec::new();
        for &i in idx {
            let r = &app.data.rows[i];
            if !flag(r, "Include_In_Average", true) {
                continue;
            }
            if let Some(a) = num(r, "Age_Ma") {
                if chemchron_core::stats::usable_for_age_statistics(r) && !truthy(r, "No_EPMA") {
                    chem.push(a);
                }
            }
            if has_upb(r) && chemchron_core::upb::included_in_upb(r) && upb_rejection(r, &crit).is_none() {
                if let Some((a, _)) = chemchron_core::upbstats::age_and_sigma(r, &ty) {
                    iso.push(a);
                }
            }
        }
        let gname = match &sel.get(gi) {
            Some(GroupPick::Flag(f, _)) if !app.combine.dist_pool => f.clone(),
            Some(GroupPick::Reference(c)) if !app.combine.dist_pool => c.clone(),
            _ => name.clone(),
        };
        let col = crate::plots::group_color(&gname, &group_colors, gi);
        let alt = Color32::from_rgb(227, 169, 72);
        if kind != 1 && !chem.is_empty() {
            series.push((if kind == 2 { format!("{name}, chemical") } else { name.clone() }, chem, col));
        }
        if kind != 0 && !iso.is_empty() {
            let c2 = if kind == 2 { if groups.len() == 1 { alt } else { col.gamma_multiply(0.55) } } else { col };
            series.push((if kind == 2 { format!("{name}, {}", age_type_label(&ty)) } else { name.clone() }, iso, c2));
        }
    }
    let what = match kind {
        0 => "Chemical age".to_string(),
        1 => format!("{} age", age_type_label(&ty)),
        _ => format!("Chemical and {} ages", age_type_label(&ty)),
    };
    let fig = plots::age_distribution(&series, app.combine.dist_bw, &format!("{what} distribution"));
    let fig = crate::figure::with_view(fig, &app.combine.dist_view);
    offer(app, &fig, "age_distribution");
    let mut save = false;
    let colour_list = colour_groups(app);
    ui.horizontal(|ui| {
        let n: usize = series.iter().map(|s| s.1.len()).sum();
        ui.label(RichText::new(format!("{n} ages in {} curves.", series.len())).color(t.dim).size(12.0));
        save = ui.button("Save figure…").clicked();
        colour_menu(ui, &colour_list);
    });
    if save {
        save_fig(app, &fig, "age_distribution");
    }
    if series.is_empty() {
        ui.label(RichText::new("No ages in the chosen groups.").color(t.dim));
        return;
    }
    let h = ui.available_height() - 10.0;
    figure::show(ui, &t, &fig, &mut app.combine.dist_view, h);
}

/// A multiple choice of fields in a drop-down list.
fn pick_fields(ui: &mut Ui, id: &str, chosen: &mut Vec<String>, fields: &[(String, String, String)]) -> bool {
    let mut changed = false;
    let shown = if chosen.is_empty() { "none".to_string() } else { chosen.iter().map(|f| display_name(f)).collect::<Vec<_>>().join(", ") };
    egui::ComboBox::from_id_salt(id).selected_text(shown).width(200.0).height(420.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.small_button("Select all").clicked() {
                *chosen = fields.iter().map(|f| f.1.clone()).collect();
                changed = true;
            }
            if ui.small_button("Unselect all").clicked() {
                chosen.clear();
                changed = true;
            }
        });
        ui.separator();
        let mut last = String::new();
        for (g, f, l) in fields {
            if *g != last {
                ui.label(RichText::new(g).strong());
                last = g.clone();
            }
            let mut on = chosen.contains(f);
            if ui.checkbox(&mut on, l).changed() {
                if on {
                    chosen.push(f.clone());
                } else {
                    chosen.retain(|x| x != f);
                }
                changed = true;
            }
        }
    });
    changed
}

/// Profiles: analyses along a line ("<name> Line <n>"), quantities against distance.
pub fn page_profiles(app: &mut ChemApp, ui: &mut Ui) {
    use chemchron_core::profile::{manual_profile_points, profile_names, profile_points, ManualPoint, ManualProfile, ProfileOptions};
    let t = app.theme();
    ui.heading("Profiles");
    let names = profile_names(&app.data.rows);
    // a profile by hand from the rows selected in the Data tables
    let selected: Vec<String> = {
        let c = &app.combine;
        let ids: std::collections::BTreeSet<&String> = c.table.selected.iter().chain(&c.comp_table.selected).collect();
        app.data.rows.iter().map(|r| text(r, "Row_ID")).filter(|id| ids.contains(id)).collect()
    };
    ui.horizontal_wrapped(|ui| {
        let c = &mut app.combine;
        if ui
            .add_enabled(!selected.is_empty(), egui::Button::new(format!("New profile from the {} selected rows", selected.len())))
            .on_hover_text("Select the analyses in Combined results > Data (Ctrl- or Shift-click), then make them a profile here")
            .clicked()
        {
            c.prof_manual.push(ManualProfile { name: format!("Profile {}", c.prof_manual.len() + 1), points: selected.iter().map(|id| ManualPoint { row_id: id.clone(), distance_um: None }).collect() });
            c.prof_manual_sel = Some(c.prof_manual.len() - 1);
            c.prof_view.window = None;
        }
        if ui.button("New empty profile").clicked() {
            c.prof_manual.push(ManualProfile { name: format!("Profile {}", c.prof_manual.len() + 1), points: Vec::new() });
            c.prof_manual_sel = Some(c.prof_manual.len() - 1);
            c.prof_view.window = None;
        }
        chemchron_laser::theme::info(ui, &t, "Two kinds of profile: analyses labelled \"<name> Line <number>\" form one by themselves; any other analyses can be put together by hand (New profile from the selected rows, or add them below one by one). In a profile by hand each point takes the distance you type, otherwise its projection on the line through the points with stage positions, otherwise its place in the list times the EPMA step.");
    });
    if app.combine.prof_manual_sel.is_some_and(|k| k >= app.combine.prof_manual.len()) {
        app.combine.prof_manual_sel = None;
    }
    if names.is_empty() && app.combine.prof_manual.is_empty() {
        ui.label(RichText::new("No profile yet. Analyses labelled \"<name> Line <number>\" (as the microprobe labels line analyses) form one by themselves; others can be put together by hand.").color(t.dim));
        return;
    }
    if names.is_empty() && app.combine.prof_manual_sel.is_none() {
        app.combine.prof_manual_sel = Some(0);
    }
    // quantities that can be plotted
    let mut fields = plottable_fields(&app.data.active);
    for el in &app.data.trace {
        fields.push(("Trace elements (µg/g)".into(), format!("{el}_ppm"), format!("{el} (µg/g)")));
    }
    let keep = chemchron_core::columns::keep_for_minerals(fields.iter().map(|f| f.1.clone()).collect(), app.data.rows.iter());
    fields.retain(|f| keep.contains(&f.1) && !f.1.starts_with("Age") && !f.1.starts_with("UPb"));
    {
        let c = &mut app.combine;
        if c.prof_manual_sel.is_none() && !names.iter().any(|n| n.0 == c.prof_name) {
            c.prof_name = names[0].0.clone();
        }
        if c.prof_left.is_empty() && c.prof_right.is_empty() {
            if fields.iter().any(|f| f.1 == "X_alm") {
                c.prof_left = vec!["X_alm".into()];
                c.prof_right = vec!["X_prp".into(), "X_grs".into(), "X_sps".into()];
            } else if let Some(f) = fields.first() {
                c.prof_left = vec![f.1.clone()];
            }
        }
        if c.prof_opts.is_none() {
            c.prof_opts = Some(ProfileOptions::default());
        }
    }
    let mut o = app.combine.prof_opts.clone().unwrap_or_default();
    let points_of = |app: &ChemApp, o: &ProfileOptions| match app.combine.prof_manual_sel.and_then(|k| app.combine.prof_manual.get(k)) {
        Some(m) => manual_profile_points(&app.data.rows, m, o),
        None => profile_points(&app.data.rows, &app.combine.prof_name, o),
    };
    let manual = app.combine.prof_manual_sel.is_some();
    let (first_pts, with_xy) = points_of(app, &o);
    let has_laser = !manual && first_pts.iter().any(|x| x.laser_only);
    let shown_name = match app.combine.prof_manual_sel.and_then(|k| app.combine.prof_manual.get(k)) {
        Some(m) => format!("{} (by hand)", m.name),
        None => app.combine.prof_name.clone(),
    };
    {
        let c = &mut app.combine;
        let mut reset = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Profile").color(t.dim));
            egui::ComboBox::from_id_salt("prof_name").selected_text(shown_name.clone()).width(200.0).show_ui(ui, |ui| {
                for (n, k) in &names {
                    if ui.selectable_label(c.prof_manual_sel.is_none() && c.prof_name == *n, format!("{n} ({k} points)")).clicked() {
                        c.prof_name = n.clone();
                        c.prof_manual_sel = None;
                        reset = true;
                    }
                }
                for (k, m) in c.prof_manual.iter().enumerate() {
                    if ui.selectable_label(c.prof_manual_sel == Some(k), format!("{} (by hand, {} points)", m.name, m.points.len())).clicked() {
                        c.prof_manual_sel = Some(k);
                        reset = true;
                    }
                }
            });
            ui.label(RichText::new("Left axis").color(t.dim));
            reset |= pick_fields(ui, "prof_left", &mut c.prof_left, &fields);
            ui.label(RichText::new("Right axis (dashed)").color(t.dim));
            reset |= pick_fields(ui, "prof_right", &mut c.prof_right, &fields);
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Distance").color(t.dim));
            ui.selectable_value(&mut o.centre_zero, false, "from the start (rim)");
            ui.selectable_value(&mut o.centre_zero, true, "from the middle (core)");
            ui.checkbox(&mut o.reverse, "reversed");
            if with_xy {
                ui.label(RichText::new("from the stage positions").color(t.dim).size(12.0));
            } else {
                ui.label(RichText::new(if manual { "step" } else { "EPMA step" }).color(t.dim));
                ui.add(egui::DragValue::new(&mut o.step_um).speed(0.5).range(0.01..=10000.0).suffix(" µm"));
            }
            if has_laser {
                ui.label(RichText::new("laser step").color(t.dim));
                ui.add(egui::DragValue::new(&mut o.laser_step_um).speed(0.5).range(0.01..=10000.0).suffix(" µm"));
                ui.label(RichText::new("laser start").color(t.dim));
                ui.add(egui::DragValue::new(&mut o.laser_offset_um).speed(0.5).suffix(" µm"));
            }
            ui.checkbox(&mut c.prof_all_points, "all points").on_hover_text("Also points of other minerals (e.g. quartz on the line) and those whose composition check failed (cracks, low totals)");
        });
        if reset {
            c.prof_view.window = None;
        }
        if Some(&o) != c.prof_opts.as_ref() {
            c.prof_opts = Some(o.clone());
            c.prof_view.window = None;
        }
    }
    // the points of a profile by hand: name, distances, adding and removing
    if let Some(k) = app.combine.prof_manual_sel {
        manual_profile_editor(app, ui, k);
    }
    let (mut pts, _) = points_of(app, &o);
    let c = &app.combine;
    let mut hidden = 0;
    if !c.prof_all_points {
        // the mineral most points of the line have; points of others and failed checks are left out
        let mut count: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        for p in pts.iter().filter(|p| !p.laser_only) {
            *count.entry(text(&app.data.rows[p.row], "Mineral")).or_default() += 1;
        }
        let main = count.into_iter().max_by_key(|x| x.1).map(|x| x.0).unwrap_or_default();
        let before = pts.len();
        pts.retain(|p| {
            let r = &app.data.rows[p.row];
            let check = text(r, "Composition_check");
            p.laser_only || (text(r, "Mineral") == main && (check.is_empty() || check == "ok"))
        });
        hidden = before - pts.len();
    }
    let named = |v: &[String]| -> Vec<(String, String)> { v.iter().map(|f| (f.clone(), display_name(f))).collect() };
    let title = match c.prof_manual_sel.and_then(|k| c.prof_manual.get(k)) {
        Some(m) => m.name.clone(),
        None => format!("Profile {}", c.prof_name),
    };
    let marker = if c.prof_marker > 0.0 { c.prof_marker } else { 2.5 };
    let fig = plots::profile(&app.data.rows, &pts, &named(&c.prof_left), &named(&c.prof_right), &title, &c.prof_colours, c.prof_laser_line, marker);
    // the colours in use, for the Colours menu
    let in_use: Vec<(String, Color32)> = fig.legend.iter().zip(c.prof_left.iter().chain(&c.prof_right)).map(|((_, col), f)| (f.clone(), *col)).collect();
    let fig = crate::figure::with_view(fig, &app.combine.prof_view);
    let mut save = false;
    let mut copy = false;
    let (mut laser_line, mut marker_size) = (c.prof_laser_line, marker);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "{} points{}; open symbols: laser spots without EPMA analysis",
                pts.len(),
                if hidden > 0 { format!(", {hidden} left out (other mineral or failed check; tick all points to see them)") } else { String::new() }
            ))
            .color(t.dim)
            .size(12.0),
        );
        save = ui.button("Save figure…").clicked();
        ui.checkbox(&mut laser_line, "Line through laser spots").on_hover_text("Join the laser spots without EPMA analysis (open symbols) with a line of their own");
        ui.label(RichText::new("Symbols").color(t.dim).size(12.0));
        ui.add(egui::DragValue::new(&mut marker_size).range(1.0..=8.0).speed(0.05).max_decimals(1)).on_hover_text("Size of the points");
        let entries: Vec<(String, String, Color32)> = in_use.iter().map(|(f, c)| (f.clone(), display_name(f), *c)).collect();
        colour_window(ui, "Profile colours", "cc_profile_colour", &entries, "Colours of the plotted quantities (saved with the project)");
        copy = ui.button("Copy table").on_hover_text("Label, distance and the plotted quantities, tab-separated, for a spreadsheet").clicked();
        chemchron_laser::theme::info(ui, &t, "Points of a profile are analyses labelled \"<name> Line <number>\". EPMA points with stage positions (X, Y) are placed by their projection on the line from the first to the last point; without positions by their number and the EPMA step. Laser spots without an EPMA analysis of their own (other labels or other points) follow the laser step and start, so the two lines can be lined up. Laser contents of a spot with the same label as an EPMA point sit on that point. Mouse wheel zooms, a saved figure keeps the view.");
    });
    app.combine.prof_laser_line = laser_line;
    app.combine.prof_marker = marker_size;
    let c = &app.combine;
    if copy {
        let mut out = String::from("Label\tDistance (µm)\tLaser only");
        let all: Vec<String> = c.prof_left.iter().chain(&c.prof_right).cloned().collect();
        for f in &all {
            out.push_str(&format!("\t{}", display_name(f)));
        }
        out.push('\n');
        for p in &pts {
            let r = &app.data.rows[p.row];
            out.push_str(&format!("{}\t{:.2}\t{}", text(r, "Label"), p.distance_um, if p.laser_only { "yes" } else { "" }));
            for f in &all {
                out.push_str(&format!("\t{}", num(r, f).map(|v| format!("{v}")).unwrap_or_default()));
            }
            out.push('\n');
        }
        ui.ctx().copy_text(out);
        app.say(format!("Profile {} copied ({} points).", app.combine.prof_name, pts.len()), false);
    }
    if let Some((f, rgb)) = ui.ctx().data_mut(|d| d.remove_temp::<(String, [u8; 3])>(egui::Id::NULL.with("cc_profile_colour"))) {
        app.combine.prof_colours.insert(f, rgb);
    }
    if ui.ctx().data_mut(|d| d.remove_temp::<bool>(egui::Id::NULL.with("cc_profile_colour_reset"))).unwrap_or(false) {
        app.combine.prof_colours.clear();
    }
    offer(app, &fig, "profile");
    if save {
        save_fig(app, &fig, "profile");
    }
    let h = ui.available_height() - 10.0;
    figure::show(ui, &t, &fig, &mut app.combine.prof_view, h);
}

/// The sample groups of the project with their colours (for the Colours menu).
pub fn colour_groups(app: &ChemApp) -> Vec<(String, Color32)> {
    let chosen = app.group_colors();
    let mut names: Vec<String> = app.data.rows.iter().map(|r| text(r, "Flag")).filter(|f| !f.is_empty()).collect();
    names.sort();
    names.dedup();
    names.iter().enumerate().map(|(i, g)| (g.clone(), plots::group_color(g, &chosen, i))).collect()
}

pub const COLOUR_CHANGE: &str = "cc_group_colour_change";

/// A "Colours" button that opens a small window of colour buttons (a colour
/// picker can't live inside a drop-down menu: clicking into it closes the
/// menu). Each change is handed on with `key` and applied by the caller.
fn colour_window(ui: &mut Ui, title: &str, key: &str, entries: &[(String, String, Color32)], hint: &str) {
    let open_id = egui::Id::NULL.with(("colour_window_open", key));
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
    let r = ui.button("Colours").on_hover_text(hint);
    if r.clicked() {
        open = !open;
    }
    if open {
        egui::Window::new(title)
            .id(egui::Id::NULL.with(("colour_window", key)))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(r.rect.left_bottom() + egui::vec2(0.0, 6.0))
            .show(ui.ctx(), |ui| {
                if entries.is_empty() {
                    ui.label("Nothing to colour");
                }
                for (id, name, c) in entries {
                    ui.horizontal(|ui| {
                        let mut rgb = [c.r(), c.g(), c.b()];
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with(key), (id.clone(), rgb)));
                        }
                        ui.label(name);
                    });
                }
                if key == "cc_profile_colour" && ui.small_button("Default colours").clicked() {
                    ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with("cc_profile_colour_reset"), true));
                }
            });
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
}

/// "Colours": a colour button per sample group; a change is the group's colour
/// everywhere (as in Settings > Sample group colours).
pub fn colour_menu(ui: &mut Ui, groups: &[(String, Color32)]) {
    let entries: Vec<(String, String, Color32)> = groups.iter().map(|(g, c)| (g.clone(), g.clone(), *c)).collect();
    colour_window(ui, "Group colours", COLOUR_CHANGE, &entries, "Colours of the sample groups: used in every plot and table, and saved with the lab settings (Settings > General > Sample group colours)");
}

/// Applies a colour chosen in a Colours menu.
pub fn apply_colour_change(app: &mut ChemApp, ctx: &egui::Context) {
    if let Some((g, rgb)) = ctx.data_mut(|d| d.remove_temp::<(String, [u8; 3])>(egui::Id::NULL.with(COLOUR_CHANGE))) {
        app.settings.flag_colors.insert(g, plots::to_hex(Color32::from_rgb(rgb[0], rgb[1], rgb[2])));
        app.save_settings();
    }
}

/// Name, points and distances of a profile put together by hand.
fn manual_profile_editor(app: &mut ChemApp, ui: &mut Ui, k: usize) {
    let t = app.theme();
    let labels: Vec<(String, String, Option<(f64, f64)>)> = app
        .data
        .rows
        .iter()
        .map(|r| (text(r, "Row_ID"), text(r, "Label"), num(r, "Stage_X").zip(num(r, "Stage_Y"))))
        .collect();
    let c = &mut app.combine;
    let mut delete = false;
    egui::CollapsingHeader::new(RichText::new("Points of this profile").strong()).id_salt(("prof_manual", k)).default_open(true).show(ui, |ui| {
        let search = &mut c.prof_add_search;
        let Some(m) = c.prof_manual.get_mut(k) else { return };
        ui.horizontal(|ui| {
            ui.label(RichText::new("Name").color(t.dim));
            ui.add(egui::TextEdit::singleline(&mut m.name).desired_width(180.0));
            if ui.small_button("Delete this profile").clicked() {
                delete = true;
            }
        });
        let mut remove: Option<usize> = None;
        let mut swap: Option<(usize, usize)> = None;
        egui::ScrollArea::vertical().id_salt(("prof_points", k)).max_height(170.0).show(ui, |ui| {
            egui::Grid::new(("prof_grid", k)).num_columns(4).spacing([8.0, 2.0]).striped(true).show(ui, |ui| {
                let n = m.points.len();
                for (j, p) in m.points.iter_mut().enumerate() {
                    let (label, xy) = labels.iter().find(|l| l.0 == p.row_id).map_or(("(gone)".to_string(), None), |l| (l.1.clone(), l.2));
                    ui.label(RichText::new(label).size(12.0));
                    let mut typed = p.distance_um.is_some();
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut typed, "").on_hover_text("Type the distance; otherwise from the stage position (or the place in the list × step)").changed() {
                            p.distance_um = if typed { Some(0.0) } else { None };
                        }
                        if let Some(d) = &mut p.distance_um {
                            ui.add(egui::DragValue::new(d).speed(0.5).suffix(" µm"));
                        } else {
                            ui.label(RichText::new(if xy.is_some() { "from X/Y" } else { "place × step" }).color(t.dim).size(11.5));
                        }
                    });
                    ui.horizontal(|ui| {
                        if j > 0 && ui.small_button("up").clicked() {
                            swap = Some((j, j - 1));
                        }
                        if j + 1 < n && ui.small_button("down").clicked() {
                            swap = Some((j, j + 1));
                        }
                    });
                    if ui.small_button("x").on_hover_text("Leave this point out of the profile").clicked() {
                        remove = Some(j);
                    }
                    ui.end_row();
                }
            });
        });
        if let Some((a, b)) = swap {
            m.points.swap(a, b);
        }
        if let Some(j) = remove {
            m.points.remove(j);
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Add").color(t.dim));
            ui.add(egui::TextEdit::singleline(search).hint_text("label contains …").desired_width(160.0));
        });
        if !search.trim().is_empty() {
            let q = search.to_lowercase();
            ui.horizontal_wrapped(|ui| {
                let offered: Vec<(String, String)> = labels
                    .iter()
                    .filter(|l| l.1.to_lowercase().contains(&q) && !m.points.iter().any(|p| p.row_id == l.0))
                    .take(40)
                    .map(|l| (l.0.clone(), l.1.clone()))
                    .collect();
                for (id, label) in offered {
                    if ui.small_button(format!("+ {label}")).clicked() {
                        m.points.push(chemchron_core::profile::ManualPoint { row_id: id, distance_um: None });
                    }
                }
            });
        }
    });
    if delete {
        c.prof_manual.remove(k);
        c.prof_manual_sel = None;
    }
}
