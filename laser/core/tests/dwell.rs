// SPDX-License-Identifier: GPL-3.0-or-later
//! Dwell time per channel: estimated, one value, or per element.

use chemchron_laser_core::drs::reduce;
use chemchron_laser_core::model::*;
use chemchron_laser_core::synthetic::demo_session_part;

#[test]
fn each_channel_uses_its_own_dwell_time() {
    let mut s = demo_session_part(1, DemoPart::TraceElements);
    s.settings.te.lod = LodMethod::Pettke;
    let la = s.inputs.channel_index("La139").unwrap();
    let nd = s.inputs.channel_index("Nd146").unwrap();
    let lod = |s: &Session| {
        let red = reduce(s);
        let m = red.te.as_ref().unwrap();
        let r = red.selections.iter().find(|r| r.te.get(la).and_then(|v| v.as_ref()).is_some()).unwrap();
        (m.dwell(la), m.dwell(nd), r.te[la].as_ref().unwrap().lod_pettke, r.te[nd].as_ref().unwrap().lod_pettke)
    };
    let (d_la, d_nd, la0, nd0) = lod(&s);
    assert_eq!(d_la, d_nd, "estimated: the same for all");
    s.settings.te.dwell_per_channel.insert("La139".into(), 4.0 * d_la);
    let (d_la2, d_nd2, la1, nd1) = lod(&s);
    assert!((d_la2 - 4.0 * d_la).abs() < 1e-12 && (d_nd2 - d_nd).abs() < 1e-12);
    // four times the counting time: the limit falls (about half for the background part)
    assert!(la1 < 0.75 * la0, "La LOD {la1} against {la0}");
    assert!((nd1 / nd0 - 1.0).abs() < 1e-9, "Nd unchanged");
}
