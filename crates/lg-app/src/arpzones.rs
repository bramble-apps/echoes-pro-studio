//! The Arpeggiator's Keyboard Split zones (Remote / Arpeggio / Through) with the Remote Key
//! editor, the octave-dragging keyboard, Grid-mode ties, and the draggable range bar the
//! Chord Trigger shows above its upper keyboard (with Multi mode's chord transposition).

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
use lg_dsp::midifx::{self, arp::*, chord, Status};

use crate::look;

fn is_black(k: i32) -> bool {
    matches!(k.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

// ---------------------------------------------------------------------------------------------
// key positions on a keyboard drawn like midifx::keyboard (white keys in a row)

fn white_w(kb: Rect, klo: i32, khi: i32) -> f32 {
    kb.width() / (klo..=khi).filter(|k| !is_black(*k)).count().max(1) as f32
}

/// Left and right edge of key `k` (clamped into the keyboard's range).
pub fn key_span(kb: Rect, klo: i32, khi: i32, k: i32) -> (f32, f32) {
    let w = white_w(kb, klo, khi);
    let k = k.clamp(klo, khi);
    let idx = (klo..k).filter(|x| !is_black(*x)).count() as f32;
    if is_black(k) {
        (kb.min.x + idx * w - 0.3 * w, kb.min.x + idx * w + 0.3 * w)
    } else {
        (kb.min.x + idx * w, kb.min.x + (idx + 1.0) * w)
    }
}

/// The key under x (a black key maps to the white one it sits on).
pub fn key_at(kb: Rect, klo: i32, khi: i32, x: f32) -> i32 {
    let whites: Vec<i32> = (klo..=khi).filter(|k| !is_black(*k)).collect();
    let w = white_w(kb, klo, khi);
    let i = (((x - kb.min.x) / w).floor().max(0.0) as usize).min(whites.len().saturating_sub(1));
    whites.get(i).copied().unwrap_or(klo)
}

/// Dragging sideways over a keyboard reveals more octaves, one octave at a time: `acc` collects
/// the drag, the new lowest key (multiples of 12, `span` keys must still fit).
pub fn octave_drag(acc: &mut f32, dx: f32, white_w: f32, lo: i32, span: i32) -> i32 {
    *acc += dx;
    let octave = white_w * 7.0;
    let mut lo = lo;
    while *acc <= -octave {
        *acc += octave;
        lo += 12;
    }
    while *acc >= octave {
        *acc -= octave;
        lo -= 12;
    }
    lo.clamp(0, ((127 - span) / 12) * 12)
}

// ---------------------------------------------------------------------------------------------
// zones

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Zone {
    pub lo: i32,
    pub hi: i32,
}

fn overlap(a: Zone, b: Zone) -> bool {
    a.lo <= b.hi && b.lo <= a.hi
}

/// The Arpeggio zone (0) and the Remote zone (1) from the values.
pub fn zones(v: &[f32]) -> [Zone; 2] {
    let g = |i: usize| v.get(i).copied().unwrap_or(0.0).round() as i32;
    let n = g(REMOTE_N).max(1);
    let rl = g(REMOTE_LO).clamp(0, 127);
    [Zone { lo: g(ZONE_LO as usize), hi: g(ZONE_HI as usize) }, Zone { lo: rl, hi: (rl + n - 1).min(127) }]
}

pub fn store_zones(v: &mut [f32], z: &[Zone; 2]) {
    if v.len() <= REMOTE_N {
        return;
    }
    v[ZONE_LO as usize] = z[0].lo as f32;
    v[ZONE_HI as usize] = z[0].hi as f32;
    v[REMOTE_LO] = z[1].lo as f32;
    v[REMOTE_N] = (z[1].hi - z[1].lo + 1) as f32;
}

/// Turning Keyboard Split on with no Remote zone yet: a zone of 12 keys below the Arpeggio zone
/// (the Arpeggio zone moves up if they would overlap).
pub fn init_zones(v: &mut [f32]) {
    if v.len() <= REMOTE_N || v[REMOTE_N] >= 1.0 {
        return;
    }
    let mut z = zones(v);
    z[1] = Zone { lo: 36, hi: 47 };
    if overlap(z[0], z[1]) {
        z[0] = Zone { lo: 48, hi: 127 };
    }
    store_zones(v, &z);
}

/// Dragging a zone's handle: its low or high edge goes to `key`, never into the other zone.
pub fn resize(z: &mut [Zone; 2], which: usize, high_edge: bool, key: i32) {
    let o = z[1 - which];
    let mut m = z[which];
    if high_edge {
        m.hi = key.clamp(m.lo, 127);
        if o.lo > m.lo {
            m.hi = m.hi.min(o.lo - 1);
        }
    } else {
        m.lo = key.clamp(0, m.hi);
        if o.hi < m.hi {
            m.lo = m.lo.max(o.hi + 1);
        }
    }
    z[which] = m;
}

/// Dragging a zone's name by `d` keys. Touching zones move together; otherwise the zone stops
/// against the other one, or swaps places with it once its centre passes the other's.
pub fn move_zone(z: &mut [Zone; 2], which: usize, d: i32) {
    let o = z[1 - which];
    let me = z[which];
    if me.hi + 1 == o.lo || o.hi + 1 == me.lo {
        let lo = me.lo.min(o.lo);
        let hi = me.hi.max(o.hi);
        let d = d.clamp(-lo, 127 - hi);
        for q in z.iter_mut() {
            q.lo += d;
            q.hi += d;
        }
        return;
    }
    let w = me.hi - me.lo;
    let lo = (me.lo + d).clamp(0, 127 - w);
    let new = Zone { lo, hi: lo + w };
    if !overlap(new, o) {
        z[which] = new;
        return;
    }
    let left_of_o = me.lo < o.lo;
    let passed = if left_of_o { new.lo + new.hi >= o.lo + o.hi } else { new.lo + new.hi <= o.lo + o.hi };
    // past the other's centre the zones swap places; otherwise the zone sits against the other
    let lo = if left_of_o == passed { o.hi + 1 } else { o.lo - 1 - w };
    if lo >= 0 && lo + w <= 127 {
        z[which] = Zone { lo, hi: lo + w };
    }
}

/// Grid mode: dragging a bar from step `from` into the next step `to` ties it: the step turns
/// on (a rest step comes back) and takes the Chord setting of the step it is tied from.
pub fn tie_into(v: &mut [f32], from: usize, to: usize) {
    if from >= STEPS || to >= STEPS || from == to || v.len() < DATA + STEPS * STEP_FLOATS {
        return;
    }
    let a = DATA + from * STEP_FLOATS;
    let b = DATA + to * STEP_FLOATS;
    v[b] = 1.0;
    v[b + 3] = 1.0;
    v[b + 4] = v[a + 4];
}

// ---------------------------------------------------------------------------------------------
// the draggable bar over a keyboard

pub enum Drag {
    None,
    Lo(i32),
    Hi(i32),
    /// The whole bar moved by this many keys.
    Body(i32),
}

/// A range bar above a keyboard (`kb`, keys `klo..=khi`) from key `lo` to `hi`: handles at both
/// ends resize it, the middle (when `body`) moves it.
pub fn interval_bar(ui: &mut egui::Ui, id: egui::Id, bar: Rect, kb: Rect, klo: i32, khi: i32, lo: i32, hi: i32, body: bool, fill: Color32, label: &str) -> Drag {
    let x0 = key_span(kb, klo, khi, lo).0;
    let x1 = key_span(kb, klo, khi, hi).1;
    let r = Rect::from_min_max(pos2(x0, bar.min.y), pos2(x1.max(x0 + 4.0), bar.max.y));
    let p = ui.painter();
    p.rect_filled(r, 3.0, fill);
    p.text(r.center(), Align2::CENTER_CENTER, label, look::regular(9.0), Color32::WHITE);
    let hw = 6.0f32.min(r.width() / 3.0);
    let (lh, rh) = (Rect::from_min_max(r.min, pos2(r.min.x + hw, r.max.y)), Rect::from_min_max(pos2(r.max.x - hw, r.min.y), r.max));
    p.rect_filled(lh, 2.0, Color32::from_black_alpha(90));
    p.rect_filled(rh, 2.0, Color32::from_black_alpha(90));
    let mid = Rect::from_min_max(pos2(lh.max.x, r.min.y), pos2(rh.min.x, r.max.y));
    let cursor = |resp: &egui::Response| {
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
    };
    let lr = ui.interact(lh, id.with("lo"), Sense::drag());
    cursor(&lr);
    if lr.dragged() {
        if let Some(pp) = lr.interact_pointer_pos() {
            return Drag::Lo(key_at(kb, klo, khi, pp.x));
        }
    }
    let rr = ui.interact(rh, id.with("hi"), Sense::drag());
    cursor(&rr);
    if rr.dragged() {
        if let Some(pp) = rr.interact_pointer_pos() {
            return Drag::Hi(key_at(kb, klo, khi, pp.x));
        }
    }
    if body {
        let mr = ui.interact(mid, id.with("mid"), Sense::drag());
        let ak = id.with("anchor");
        if mr.drag_started() {
            if let Some(pp) = mr.interact_pointer_pos() {
                let k = key_at(kb, klo, khi, pp.x);
                ui.data_mut(|d| d.insert_temp(ak, k));
            }
        }
        if mr.dragged() {
            if let (Some(pp), Some(a)) = (mr.interact_pointer_pos(), ui.data(|d| d.get_temp::<i32>(ak))) {
                let k = key_at(kb, klo, khi, pp.x);
                if k != a {
                    ui.data_mut(|d| d.insert_temp(ak, k));
                    return Drag::Body(k - a);
                }
            }
        }
    }
    Drag::None
}

// ---------------------------------------------------------------------------------------------
// Chord Trigger: range bar and Multi chord transposition

/// Moves every memorized chord (trigger key and notes) by `d` semitones; what would leave the
/// keyboard is dropped.
pub fn transpose_chords(v: &mut Vec<f32>, d: i32) {
    let all: Vec<(usize, i32, Vec<u8>)> = (0..128).filter_map(|s| {
        let (k, n) = chord::chord_of(v, s);
        (!n.is_empty()).then_some((s, k, n))
    }).collect();
    for s in 0..128 {
        chord::set_chord(v, s, -1, &[]);
    }
    for (s, k, n) in all {
        let ns = s as i32 + d;
        let notes: Vec<u8> = n.iter().map(|x| *x as i32 + d).filter(|x| (0..128).contains(x)).map(|x| x as u8).collect();
        if (0..128).contains(&ns) && !notes.is_empty() {
            chord::set_chord(v, ns as usize, k + d, &notes);
        }
    }
}

/// What the range bar's drag does to the Trigger range (and, in Multi mode, the chords).
/// Returns true when something changed.
pub fn apply_range_drag(v: &mut Vec<f32>, drag: Drag, multi: bool) -> bool {
    let (lo, hi) = (v[chord::LO as usize].round() as i32, v[chord::HI as usize].round() as i32);
    let (lo, hi) = (lo.min(hi), lo.max(hi));
    match drag {
        Drag::None => false,
        Drag::Lo(k) => {
            v[chord::LO as usize] = k.min(hi) as f32;
            v[chord::HI as usize] = hi as f32;
            true
        }
        Drag::Hi(k) => {
            v[chord::LO as usize] = lo as f32;
            v[chord::HI as usize] = k.max(lo) as f32;
            true
        }
        Drag::Body(d) => {
            let d = d.clamp(-lo, 127 - hi);
            v[chord::LO as usize] = (lo + d) as f32;
            v[chord::HI as usize] = (hi + d) as f32;
            if multi && d != 0 {
                transpose_chords(v, d);
            }
            true
        }
    }
}

// ---------------------------------------------------------------------------------------------
// the Arpeggiator keyboard

const KEYS: i32 = 60;
const SHORT: [&str; 19] = ["Play", "Latch", "Up", "Down", "Up/Dn", "Out-in", "Rand", "AsPl", "Var1", "Var2", "Var3", "Var4", "Rng1", "Rng2", "Rng3", "Rng4", "Oct/Inv", "Live/Grid", "Clear"];

/// The keyboard under the Arpeggiator: the notes coming in and going out, dragging it sideways
/// reveals other octaves. With `splits` (the Keyboard group): the Keyboard Split button, the
/// zone bars (Remote, Arpeggio; the rest is Through) and the Remote Key editor.
pub fn keyboard_section(ui: &mut egui::Ui, v: &mut [f32], st: &Status, splits: bool, changed: &mut Option<(&'static str, bool)>) {
    let sid = egui::Id::new("arp-kb-state");
    let (mut lo, mut open, mut acc) = ui.data(|d| d.get_temp::<(i32, bool, f32)>(sid)).unwrap_or((36, false, 0.0));
    let split = v[SPLIT as usize] >= 0.5;
    if splits {
        ui.horizontal(|ui| {
            if ui.add(egui::Button::selectable(split, "Keyboard Split")).on_hover_text("Divides the keyboard into Remote, Arpeggio and Through zones").clicked() {
                v[SPLIT as usize] = if split { 0.0 } else { 1.0 };
                if !split {
                    init_zones(v);
                }
                *changed = Some(("Arpeggiator Keyboard Split", true));
            }
            // the Remote button exists only while Keyboard Split is on
            if split && ui.add(egui::Button::selectable(open, "Remote")).on_hover_text("Shows the Remote Key editor").clicked() {
                open = !open;
            }
        });
    }
    if !split {
        open = false;
    } else if v[REMOTE_N] < 1.0 {
        init_zones(v);
    }
    let mut z = zones(v);
    let before = z;
    let full = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 0.0));
    if splits && split {
        let (br, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
        let kbr = Rect::from_min_max(pos2(full.min.x, br.min.y), pos2(full.max.x, br.max.y));
        for (which, name, col) in [(1usize, "Remote", Color32::from_rgb(0xc9, 0x7a, 0x2a)), (0, "Arpeggio", Color32::from_rgb(0x2a, 0x6c, 0xd6))] {
            match interval_bar(ui, egui::Id::new(("arp-zone", which)), br, kbr, lo, lo + KEYS, z[which].lo, z[which].hi, true, col, name) {
                Drag::Lo(k) => resize(&mut z, which, false, k),
                Drag::Hi(k) => resize(&mut z, which, true, k),
                Drag::Body(d) => move_zone(&mut z, which, d),
                Drag::None => {}
            }
        }
        ui.label(egui::RichText::new("Remote and Arpeggio zones; keys outside both play through").small());
    }
    let (kr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let range = (splits && split).then(|| (z[0].lo as u8, z[0].hi as u8));
    crate::midifx::keyboard(ui, kr, lo as u8, (lo + KEYS) as u8, &st.input, &st.output, range, "arp-keys");
    // dragging the keyboard shows more octaves, one at a time
    let dr = ui.interact(kr, egui::Id::new("arp-kb-drag"), Sense::drag());
    if dr.dragged() {
        lo = octave_drag(&mut acc, dr.drag_delta().x, white_w(kr, lo, lo + KEYS), lo, KEYS);
    } else {
        acc = 0.0;
    }
    if splits && split {
        // keys that are not in the Remote zone / Arpeggio zone are Through: dim nothing here
        let p = ui.painter_at(kr);
        for (which, col) in [(1usize, Color32::from_rgb(0xc9, 0x7a, 0x2a)), (0, Color32::from_rgb(0x2a, 0x6c, 0xd6))] {
            let (a, b) = (key_span(kr, lo, lo + KEYS, z[which].lo.clamp(lo, lo + KEYS)).0, key_span(kr, lo, lo + KEYS, z[which].hi.clamp(lo, lo + KEYS)).1);
            p.rect_stroke(Rect::from_min_max(pos2(a, kr.min.y), pos2(b, kr.max.y)), 0.0, Stroke::new(1.5, col), egui::StrokeKind::Inside);
        }
    }
    if open && split {
        remote_editor(ui, &mut z, changed);
    }
    if z != before {
        store_zones(v, &z);
        *changed = Some(("Arpeggiator Keyboard Zone", false));
    }
    ui.data_mut(|d| d.insert_temp(sid, (lo, open, acc)));
}

/// The Remote Key editor: a zoomed keyboard around the Remote zone naming what each key does;
/// keys outside the zone are dimmed (they do nothing), the bar's borders resize the zone (a
/// bigger zone reaches more commands).
fn remote_editor(ui: &mut egui::Ui, z: &mut [Zone; 2], changed: &mut Option<(&'static str, bool)>) {
    let _ = changed;
    let rz = z[1];
    let klo = (rz.lo - 2).clamp(0, 127 - 31);
    let khi = klo + 31;
    let (br, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
    let (kr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    let bar = Rect::from_min_max(pos2(kr.min.x, br.min.y), pos2(kr.max.x, br.max.y));
    crate::midifx::keyboard(ui, kr, klo as u8, khi as u8, &[], &[], Some((rz.lo as u8, rz.hi as u8)), "arp-remote-keys");
    let p = ui.painter_at(kr);
    for k in klo..=khi {
        let (a, b) = key_span(kr, klo, khi, k);
        let inside = k >= rz.lo && k <= rz.hi;
        let r = Rect::from_min_max(pos2(a, kr.min.y), pos2(b, if is_black(k) { kr.min.y + kr.height() * 0.6 } else { kr.max.y }));
        if !inside {
            p.rect_filled(r, 2.0, Color32::from_black_alpha(130));
        } else if let Some(n) = SHORT.get((k - rz.lo) as usize) {
            p.text(pos2(r.center().x, r.min.y + 9.0), Align2::CENTER_CENTER, *n, look::regular(7.5), if is_black(k) { Color32::WHITE } else { Color32::BLACK });
        }
    }
    match interval_bar(ui, egui::Id::new("arp-remote-bar"), bar, kr, klo, khi, rz.lo, rz.hi, false, Color32::from_rgb(0xc9, 0x7a, 0x2a), "Remote") {
        Drag::Lo(k) => resize(z, 1, false, k),
        Drag::Hi(k) => resize(z, 1, true, k),
        _ => {}
    }
    let n = (z[1].hi - z[1].lo + 1).max(0) as usize;
    ui.label(egui::RichText::new(format!("{} of {} remote commands available", n.min(midifx::arp::REMOTE_FUNCS.len()), midifx::arp::REMOTE_FUNCS.len())).small());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn z(a: (i32, i32), b: (i32, i32)) -> [Zone; 2] {
        [Zone { lo: a.0, hi: a.1 }, Zone { lo: b.0, hi: b.1 }]
    }

    #[test]
    fn handles_stop_at_the_other_zone() {
        let mut zz = z((48, 127), (36, 47));
        resize(&mut zz, 0, false, 20);
        assert_eq!(zz[0].lo, 48);
        resize(&mut zz, 1, true, 90);
        assert_eq!(zz[1].hi, 47);
        resize(&mut zz, 1, false, 30);
        assert_eq!((zz[1].lo, zz[1].hi), (30, 47));
    }

    #[test]
    fn touching_zones_move_together() {
        let mut zz = z((48, 100), (36, 47));
        move_zone(&mut zz, 0, 5);
        assert_eq!(zz, z((53, 105), (41, 52)));
        move_zone(&mut zz, 1, -100);
        assert_eq!(zz[1].lo, 0);
        assert_eq!(zz[0].lo, 12);
    }

    #[test]
    fn zones_swap_but_never_overlap() {
        let mut zz = z((60, 100), (20, 30));
        // moving the Remote zone up against the Arpeggio zone stops there
        move_zone(&mut zz, 1, 20);
        assert_eq!(zz[1], Zone { lo: 40, hi: 50 });
        assert!(!overlap(zz[0], zz[1]));
        let mut zz = z((60, 100), (20, 30));
        move_zone(&mut zz, 1, 45);
        assert_eq!(zz[1], Zone { lo: 59 - 10, hi: 59 });
        // past the centre: swap to the other side
        let mut zz = z((60, 70), (20, 30));
        move_zone(&mut zz, 1, 50);
        assert_eq!(zz[1], Zone { lo: 71, hi: 81 });
        assert!(!overlap(zz[0], zz[1]));
    }

    #[test]
    fn octave_drag_moves_one_octave_at_a_time() {
        let mut acc = 0.0;
        assert_eq!(octave_drag(&mut acc, -30.0, 10.0, 36, 60), 36);
        assert_eq!(octave_drag(&mut acc, -45.0, 10.0, 36, 60), 48);
        assert_eq!(octave_drag(&mut acc, 200.0, 10.0, 48, 60), 24);
    }

    #[test]
    fn tying_into_a_step_turns_it_on_and_copies_chord() {
        let mut v = lg_dsp::midifx::defaults("Arpeggiator");
        v[DATA + 4] = 1.0; // step 0 is a chord
        v[DATA + STEP_FLOATS] = 0.0; // step 1 rests
        tie_into(&mut v, 0, 1);
        assert_eq!((v[DATA + STEP_FLOATS], v[DATA + STEP_FLOATS + 3], v[DATA + STEP_FLOATS + 4]), (1.0, 1.0, 1.0));
        // a non-chord step tied into a chord step turns Chord off
        tie_into(&mut v, 2, 1);
        assert_eq!(v[DATA + STEP_FLOATS + 4], 0.0);
    }

    #[test]
    fn range_bar_body_transposes_chords_in_multi_only() {
        let mut v = lg_dsp::midifx::defaults("Chord Trigger");
        chord::set_chord(&mut v, 60, 60, &[60, 64, 67]);
        let (lo, hi) = (v[chord::LO as usize], v[chord::HI as usize]);
        apply_range_drag(&mut v, Drag::Body(2), false);
        assert_eq!(chord::chord_of(&v, 60).1, vec![60, 64, 67]);
        assert_eq!(v[chord::LO as usize], lo + 2.0);
        apply_range_drag(&mut v, Drag::Body(2), true);
        assert!(chord::chord_of(&v, 60).1.is_empty());
        assert_eq!(chord::chord_of(&v, 62), (62, vec![62, 66, 69]));
        assert_eq!(v[chord::HI as usize], hi + 4.0);
        // handles resize the range
        apply_range_drag(&mut v, Drag::Hi(100), true);
        assert_eq!(v[chord::HI as usize], 100.0);
    }
}
