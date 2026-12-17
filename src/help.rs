// SPDX-License-Identifier: GPL-3.0-or-later
//! About window: what ChemChron is, how to work with it, uncertainty
//! calculations, mineral abbreviations, and "About ChemChron".

use crate::app::ChemApp;
use egui::{Context, RichText};

const TOPICS: [&str; 5] = ["Workflow", "Uncertainty calculations", "Inclusions", "Mineral abbreviations", "About ChemChron"];

const COPYRIGHT: &str = "Copyright 2026 Dominik Sorger, Department of Earth Sciences, University of Graz";

const LICENSE_TEXT: &str = "This program is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version (GPL-3.0-or-later).

This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU General Public License for more details: https://www.gnu.org/licenses/gpl-3.0.html";

const SOURCE_CODE: &str = "https://github.com/domsorger/ChemChron";

const DESCRIPTION: &str = "ChemChron is a program for the geochronology and geochemistry of accessory minerals such as monazite, xenotime and zircon. It brings three kinds of work together in one window and one project file:

• LA-ICP-MS data reduction: from the raw time-resolved signal of a laser-ablation ICP-MS session to U–Th–Pb ratios, ages and trace-element contents, with baseline, down-hole and drift corrections, common-Pb and 230Th corrections, internal standards and quality checks.

• EPMA chemical dating: electron-microprobe Th–U–Pb ages with their uncertainty model, mineral formulae and end-members, chemical isochrons and weighted means, checked against reference materials.

• Combined results: chemical ages, U–Pb ages and trace elements of the same analyses linked by label, with summaries, concordia, weighted means, REE and composition plots, long-term logs, exports and publication figures (PDF, SVG, EPS). Every part also works on its own.";

const WORKFLOW: &str = "ChemChron has three parts — LA-ICP-MS, EPMA and Combined results — switched with the buttons at the top, and Settings (top right) for everything lab-wide. One project file keeps all of it; the program starts with an empty project. Files can be dropped on the window: EPMA tables (CSV, Excel, ODS) or a project in EPMA and Combined results, data folders or files in LA-ICP-MS.

LA-ICP-MS. Open a data folder (Element FIN2, Agilent CSV, ESI laser logs) or try the demo session (simulated laser and EPMA data with a known truth). Check the selections (Signal & selections: Ctrl- or Shift-click marks several, right-click moves them to another group; each group has a colour and a mineral). New selections are grouped by spot name: reference materials get their own group (001_610 and 002_610 become NIST 610), spots whose names differ only in the last number join (KM03-72, KM03-73 become KM03; a name used several times is a group too), and every other spot goes into one group, Samples. Each automatic selection runs to where the spot's own signal ends (measured against its own height, so a faint spot next to bright glasses is not cut short; a laser log that stops early is followed up to 5 s); the crop settings then trim it. Switching between laser sessions keeps the ticked channels, zoom and selected analysis of each. Choose the data reduction scheme (U–Pb and trace elements, U–Pb only, trace elements only) and set the corrections: baseline and outlier sweeps, down-hole and primary reference, common Pb and 230Th, the internal standard (as oxide wt% or element µg/g, per group or per spot, imported from a table or taken from the EPMA analysis with the same label). Cut-outs remove inclusions: drawn by hand for chosen elements (and for U–Pb on the Pb, U and Th signals), found automatically for trace elements, or both; a cut-out part can be split off as an analysis of its own. The live concordia follows the selected analysis while you drag its selection. Results, Concordia, Ages and ratios, Elements and Quality are quick checks; Export > Send to Combined results passes the results on. Spots without an EPMA analysis become rows of their own in their laser group: reference spots (glasses too, with the mineral Glass) as that reference material, sample spots in their sample group; an EPMA analysis without sample group takes the laser one.

Trace-element calibration and checks (LA-ICP-MS). Drift correction (Corrections > Trace elements) sets how each calibration material is followed through the session: Mean, Linear fit, Join the dots, Step forward or a smoothing spline (the automatic spline is a straight line below 6 analyses). Internal standard per group (Corrections > internal standard): the accepted value of a reference material (used automatically when the internal-standard channel is chosen; Read reference-material values sets it again for every material that has one and links groups named like a listed material, e.g. BCR2 to BCR-2G), a typed value, or the sum of oxides — all measured elements as oxides (iron as FeO) add up to the total you type (100 wt% for anhydrous minerals, less for hydrous ones; Halicz & Günther 2004, Liu et al. 2008); the internal-standard channel then only links the elements, and every element of the mineral above about 0.1 wt% must be measured. The ± 2s column gives the uncertainty of the internal-standard content (e.g. from the EPMA analysis); it is added to every content of the group's spots. Quality > Elements: materials side by side lists every element with each reference material of the session (measured / accepted − 1, mean of its spots); the framed one calibrates the element. Hovering a cell tells how much calibrating that element with that material would change the unknowns; clicking it (or Calibrate with) does it. With three materials or more ChemChron suggests the material that brings the others closest to their accepted values. Quality > Spots against their group compares every reference spot, element by element, with the three spots of its group nearest in time: a spot whose pattern of counts per µg/g is far off (or whose yield is off by more than a factor of 4) while its group agrees was probably mislabelled or missed; ChemChron names the reference material it does look like, and flags it. Signal & selections > Channels: Element ratios (Intermediate, counts) and Content ratios (Output, µg/g) show any element over any other through the signal, e.g. Zr/Si to see an inclusion or La/Yb.

EPMA. Import microprobe exports or ChemChron CSV tables (each file is one EPMA session), paste a table from the clipboard (button or Ctrl+V on the Data page; it is added at once) or add single points; assign sample groups and reference materials and look at chemical ages and mineral formulae in the Geochronology and Mineral composition tables.

Combined results. Everything linked by analysis label (case and leading zeros of the last number ignored): Data (Geochronology and Mineral composition), the Summary (ages, or group composition means), chemical isochron, weighted mean (chemical or U–Pb), concordia, REE diagram (each analysis, median with IQR or min–max), composition plots, profiles (analyses labelled <name> Line <n> against distance, from the stage positions or a step, with a second axis for low contents; Line through laser spots joins the laser-only points, Symbols sets the point size), chemical against U–Pb ages, the long-term logs and the exports. Every plot also works with only chemical ages, only U–Pb ages or only trace elements. Save figure… sets width, aspect ratio, font size and title and writes PDF, SVG or EPS.

Tables. Click a column group's name to fold it; double-click a label, comment or session to edit it (comments and sessions go to all selected rows); Show hides sample groups, reference materials, analyses left out, PbO below d.l. or discordant U–Pb; Sort … then … sorts on two columns; the buttons above the table and the right-click menu assign groups, references and minerals, switch between included and left out, and plot the selection (in table order).

Settings. Working directory, window colours, sample groups and their colours, the one reference-material list (code, alternative codes that identify it in labels, one reference age, laser values, each element shown and typed in µg/g, element wt% or oxide wt% such as SiO2 (the unit menu converts; an oxide added as a quantity becomes its element); reference-material files in JSON can be imported; Recognise references in labels again re-checks the EPMA analyses and the group names of every laser session, joining groups like 001_610 and 002_610 into one NIST 610 group), decay constants (one set for every part), EPMA settings, the uncertainty models (chemical and U–Pb), U–Pb criteria and the laser quality limits. Reset window layout reopens folded sections and resets column widths.

Undo and Redo (Ctrl+Z, Ctrl+Shift+Z) take back the latest change wherever it was made: analyses, laser session or lab settings.";

const UNCERTAINTY: &str = "Chemical ages. Each analysis has an analytical 2σ from its Th, U and Pb counting errors (or 1 % Th/U, 2 % Pb when the import has none), propagated through the total-Pb age equation. Analytical + excess adds a random excess per analysis (from the reference materials of its EPMA session: the excess that brings their pooled MSWD to 1); the total adds the systematic term (from the long-term log once it holds 3 sessions, until then the manual value; optionally the decay constants). Weighted means and isochrons are weighted on analytical + excess, expanded by √MSWD when the chi-square test rejects the fit (P < 0.05, as IsoplotR), and get the systematic term once. Reference analyses are compared with their accepted age using the total.

Isochrons. PbO against ThO2* or UO2* (Suzuki & Dunkley 2014), York regression; x* and the age are iterated to convergence; the age uncertainty comes from the curvature of the full total-Pb misfit, independent of the Th or U form. Outlier rejection is leave-one-out, never below 3 points.

Isotopic ages. Every analysis has its analytical 2σ (the sweeps) and the session's excess (analytical + excess). The excess is set in Settings > Uncertainty models > U–Pb for the whole program: from the session's reference materials (the primary and the secondaries together, MSWD 1; reference spots are not tested for discordance, and the ²⁰⁷Pb/²⁰⁶Pb of secondaries younger than 1000 Ma is left out, as their Pb–Pb age is too imprecise), or manual values; single ratios of a material can be left out by hand. Means and concordia ages are weighted on analytical + excess, expanded by √MSWD when P < 0.05, and get the systematic term, which is part of every total: from the U–Pb long-term log (all logged reference materials, except the Pb–Pb ages of those younger than 1000 Ma, once it holds 3 sessions; until then the manual value), the accepted-value uncertainty of the primary reference material, and optionally the decay constants. The LA-ICP-MS part shows the same totals. Each laser spot counts once even when copied to several EPMA analyses of a grain. Discordant (|disc.| above the threshold whose 95 % ellipse misses the concordia, or above the hard limit) and imprecise spots are left out of means. Concordia ages follow Ludwig (1998), optionally with decay-constant errors; discordia lines York (2004). Decay constants: λ238U and λ235U Jaffey et al. (1971), λ232Th Le Roux & Glendenin (1963), 238U/235U = 137.818 (Hiess et al. 2012).

Trace elements. Int2SE: 2 standard errors over the sweeps of the spot. Analytical + excess (Prop2s) adds the channel's calibration excess (the scatter of the calibration spots beyond counting, MSWD 1) and the uncertainty of the internal-standard content: typed per group or per spot (± % 2s), and with the sum of oxides also the counting scatter of all the elements summed. Total (RMInc2s) adds the accepted-value uncertainty of the calibration material (element and internal standard). Results > Elements shows each element in four columns: the content (b.d.l. when below the detection limit), the chosen uncertainty (± 2σ, µg/g), the same in % of the content and the detection limit (d.l., µg/g); the export adds a % column after Int2SE, Prop2s and RMInc2s, and Combined results gets each laser content with its 2σ (µg/g), 2σ (%) and detection limit. Quality shows every value and its uncertainty in separate columns.";

const MINERALS: &str = "Mnz monazite · Xtm xenotime · Thr thorite · Urn uraninite · Tho thorianite · Zrn zircon · Grt garnet (Warr 2021, IMA–CNMNC symbols); Melt: glass or crystallised melt. End-members: Mnz monazite, Cher cheralite, Ht huttonite; garnet Alm almandine, Prp pyrope, Grs grossular, Sps spessartine, Adr andradite, Uv uvarovite (with Fe2+ and Fe3+ from charge balance on 8 cations and 12 O, Droop 1987, or all Fe as Fe2+).";

/// How the host subtraction of inclusions works, in plain words.
pub const INCLUSIONS: &str = "Why subtract the host. A laser spot on an inclusion never ablates the inclusion alone: as the laser drills, host and inclusion are ablated together, and the share of each changes from sweep to sweep. The inclusion analysis (the selection, label …_incl) is this mixed interval. A host interval (green on the plot, drawn with Draw host interval) is a part of the same spot with clean host only; it shows what the host's signal looks like. ChemChron takes from the mixed signal as much host signal as is in it; what is left is the inclusion. Two things have to be known for that: how much host is in the mixture, and how the inclusion's left-over signal becomes µg/g.

1. How much host is in the mix (host reference or known share x).
• Host reference: one element (only one, not all host elements) whose content in the inclusion you know. Usually it is an element found only in the host (content in the inclusion 0), e.g. Al for a zircon in garnet, Ce or P for a melt inclusion in monazite, Si for a fluid inclusion in quartz. All of its signal in the mixture is then host, so its signal in the mixed interval divided by that in the host interval is the amount of host R (in units of the host interval). R × the host-interval signal of every element is subtracted. If the reference element is also in the inclusion (e.g. Al in a granitic melt, about 7.7 wt% Al = 77 000 µg/g), type its content in the inclusion: ChemChron first takes off the inclusion's share of it. Together with the internal standard this is the method of two internal standards (Halter et al. 2002). The reference should differ strongly between host and inclusion; ChemChron warns when it does not.
• Known share x: the mass fraction of the inclusion in the ablated mixture is known from elsewhere (e.g. 0.15 = 15 % inclusion, 85 % host), with its uncertainty. Needs the host standard (below) and an internal standard that is in host and inclusion.

2. From signal to µg/g (internal standard of the inclusion, or sum of oxides). After the subtraction the inclusion's signals are relative; one content of the inclusion makes them absolute, as the internal standard does for a mineral.
• Internal standard: an element with a known content in the inclusion and its 1σ, e.g. K from the EPMA analysis of the glass, Zr (about 48 wt%) for a zircon. It should be high in the inclusion and low in the host.
• Sum of oxides: the oxides of the measured elements add up to a known total (100 − H2O, the oxides that are left out subtracted). Elements the host is rich in are left out, because their inclusion part is too uncertain (in monazite P, Ca, the REE, Th and U).
• Contents from: the values can be typed (or assigned), taken from the EPMA glass analysis with the same label (glassy inclusions), or from the mean of the EPMA analyses of the glassy inclusions of the same sample (polyphase inclusions, with their scatter as 1σ). Take from EPMA fills them in.

Host from another spot: when the inclusion fills most of its own spot, choose a clean host spot measured separately (or from spot); its whole signal is used as the host interval.

The spot around a split-off inclusion: its time range is left out of the spot for every element, so the spot keeps a clean host signal; this follows the inclusion when it is moved or resized.

3. Host's own content (host standard) — one known content of the host itself, e.g. Si of the garnet from its EPMA analysis (17.3 wt% = 173 000 µg/g), with its 1σ. It is not needed for the inclusion's contents when a host reference is used, but with it ChemChron also gives the host composition in µg/g and the mass fraction x of the inclusion in the mixture (shown with the result). Known x and the sweep fit need it.

4. Host around it varies (%) — how much the host right around the inclusion may differ from the host interval (1σ, relative), e.g. by zoning. If a garnet is zoned so that its Y may differ by about 5 % between the host interval and the inclusion, type 5. This widens the uncertainty and the detection limit of the elements that come mostly from the host (Y and the heavy REE in garnet), so they are given as b.d.l. (below the detection limit) instead of as wrong numbers. With two host intervals (one before and one after the inclusion) ChemChron finds this itself and uses the larger value. A host interval after the inclusion can contain the inclusion's washout (e.g. Na): the one before is better.

5. Method.
• Host interval: the mixed and host intervals are summed and subtracted as above (also for polyphase inclusions, whose crystals are part of the inclusion and are never cut as spikes).
• Sweep fit (glassy inclusions only): the host's composition around the inclusion is found from the mixed signal itself (the centre of the inclusion against its edges), so a zoned host is not taken from the host interval. Needs the host standard and an internal standard.

6. The result. x (the inclusion's share of the mixture), R, warnings, and for every element the content in µg/g with its 2s analytical / 2s with the calibration scatter (excess), a detection limit that counts the subtracted host as background, \"b.d.l.\" (below the detection limit) below it, and \"h\" where more than 10 times as much signal comes from the host as from the inclusion (the value then depends strongly on the host subtraction). The uncertainty is found by repeating the calculation 2000 times with counting statistics, the host variation and the typed uncertainties. Inclusions of one assemblage are averaged in the export (sheet Inclusions). In Combined results an inclusion is a row of its own with the host-subtracted contents; melt inclusions get the mineral Melt. The laser pages Results, Elements and Spot map show an inclusion analysis without host subtraction (host and inclusion together); its host-subtracted contents are in the Inclusion result on the Signal page, the export sheet Inclusions and Combined results.

7. Host-amount scan (Signal page, under the Inclusion result). Move the slider to take off more or less host than was found (0.5 to 1.5 times R) and see the inclusion change: its REE pattern (relative to CI chondrite) is drawn for the found amount (grey) and the chosen one (coloured), with the range of the found amount ± 2s shaded, and a list gives every element's change in per cent (above 20 % marked). Elements the host hardly holds stay put; host-rich ones (Y and the heavy REE in garnet) swing or turn negative, which shows which values can be trusted. Only for looking: the result keeps the found amount.

8. Mixing line across an assemblage (Signal page, below the host-amount scan; shown when the inclusion has an assemblage name). Every inclusion of the assemblage as it was ablated (host and inclusion together, in µg/g) is drawn against its inclusion share x. Inclusions that trapped the same melt or mineral lie on one straight line from the host (x = 0) to the inclusion (x = 1); the line read at x = 1, with its 2 SE from the scatter of the points, is the assemblage's composition, and the line at x = 0 should meet the host measured in the host intervals (square). A point off the line is an inclusion that differs (another melt, a trapped crystal) or a wrong x. The table lists every element's line value beside the mean of the single inclusions (ratio outside 0.8–1.2 marked). Needs at least three inclusions with x, i.e. with the host standard set. The export sheet Inclusions gets a row \"Mixing line of assemblage …\" under the assemblage mean.

Example: granitic melt inclusion in garnet. Host reference Al27 with 77 000 µg/g in the inclusion (from EPMA), internal standard K39 with the K of the glass (EPMA), host standard Si29 173 000 µg/g, host interval just before the inclusion. Reliable: Na, K, Rb, Cs, Ba, Sr, the light REE, Th, U; Y and the heavy REE are the garnet's and come out as limits. In monazite the REE, Th, U and Y of a melt inclusion can't be determined at all (the host has thousands of times more).

After Halter et al. (2002, Chem. Geol. 183), Heinrich et al. (2003, Geochim. Cosmochim. Acta 67), Guillong et al. (2008, MAC Short Course 40) and Stumpf et al. (2026, Comput. Geosci. 219).";

pub fn window(app: &mut ChemApp, ctx: &Context) {
    let mut open = app.help_open;
    egui::Window::new("About ChemChron").open(&mut open).default_size([680.0, 560.0]).show(ctx, |ui| {
        ui.horizontal(|ui| {
            for (i, t) in TOPICS.iter().enumerate() {
                ui.selectable_value(&mut app.help_topic, i, *t);
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| match app.help_topic {
            0 => {
                ui.label(WORKFLOW);
            }
            1 => {
                ui.label(UNCERTAINTY);
            }
            2 => {
                ui.label(INCLUSIONS);
            }
            3 => {
                ui.label(MINERALS);
            }
            _ => {
                ui.horizontal(|ui| {
                    let tex = ui.ctx().load_texture("about_icon", egui::ColorImage::from_rgba_unmultiplied([96, 96], &crate::icon::rgba(96)), Default::default());
                    ui.image((tex.id(), egui::vec2(64.0, 64.0)));
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("ChemChron {}", env!("CARGO_PKG_VERSION"))).strong().size(20.0));
                        ui.label(COPYRIGHT);
                    });
                });
                ui.add_space(8.0);
                ui.label(DESCRIPTION);
                ui.add_space(8.0);
                ui.label(RichText::new(LICENSE_TEXT).size(12.0));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Source code:").size(12.0));
                    ui.hyperlink(SOURCE_CODE);
                });
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Settings folder: {}", app.settings.dir.display())).size(12.0));
            }
        });
    });
    app.help_open = open;
}
