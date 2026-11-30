//! What the control surface's encoders (V-Pots) edit beyond Volume and Pan, as the Control Surface
//! Group's parameters say: Pan on a surround strip (Surround Parameter), the Send mode (Send
//! Parameter: Destination, Level, Position, Mute; the Send Slot across channels or all sends of the
//! selected channel in pages), the EQ mode (EQ Band, EQ Parameter across channels, or the eight
//! bands' four parameters of the selected channel in pages), Channel Strip Parameter Automation and
//! Displayed Par., the Touch/Release message of learned assignments (automation writes while a
//! control is touched), Flip Group (assignments in one flip group swap their parameters while Flip
//! is on) and Text Feedback (the value as text on a Mackie display).
//!
//! surfaces.rs calls `enc` for every V-Pot (turn, push, LCD cell, ring): None means the default
//! Volume / Pan / plug-in handling.

use lg_core::ctrlsurf::{self as cs, Assignment, Class, StripParam, Strip, ValueMode};

use crate::app::App;
use crate::surfaces::Model;

pub const COMMANDS: &[&str] = &[];

pub const MODE_SEND: u8 = 2;
pub const MODE_EQ: u8 = 5;
/// Channel Strip Parameter: Automation (the encoder steps the automation mode), Displayed Par.
/// (the encoder sets the automation parameter shown in the Tracks window).
pub const MODE_AUTO: u8 = 6;
pub const MODE_DISPLAYED: u8 = 7;

/// The Channel Strip Parameter pop-up's entries (STRIP_PARAMS) the surface can carry out, with
/// the V-Pot mode each sets.
pub const CS_PARAMS: [(usize, u8); 8] = [(0, 0), (1, 1), (2, MODE_FORMAT), (3, MODE_INPUT), (4, MODE_OUTPUT), (5, MODE_AUTO), (6, MODE_GROUP), (7, MODE_DISPLAYED)];

/// Channel Strip Parameter Format / Input / Output / Group: the encoder steps through the
/// strip's mono / stereo format, its inputs, its outputs, or its group (none or one).
pub const MODE_FORMAT: u8 = 8;
pub const MODE_INPUT: u8 = 9;
pub const MODE_OUTPUT: u8 = 10;
pub const MODE_GROUP: u8 = 11;

/// What one encoder edits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// A surround panner parameter (index into SURROUND_PARAMS).
    Surround(usize),
    /// A Channel EQ band (0–7) and its parameter (0 Frequency, 1 Gain, 2 Q, 3 Bypass).
    Eq(usize, usize),
    /// A send slot (0-based) and its parameter (0 Destination, 1 Level, 2 Position, 3 Mute).
    Send(u8, usize),
    Automation,
    Displayed,
    /// Mono or Stereo; the inputs and outputs the Mixer's slots offer; no group or one group.
    Format,
    Input,
    Output,
    Group,
    /// Group Edit mode: a setting (index into surfgrp::SETTINGS) of the Mix Group `t`.
    GroupSetting(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Enc {
    pub t: usize,
    pub act: Act,
}

/// Per-row view of a mode: 0 across channel strips (Multi Channel), 1 the selected channel alone
/// with its parameters in pages (Channel Strip view).
pub fn channel_view(app: &App, row: usize, mode: u8) -> bool {
    crate::surfext::gx(app, row, if mode == MODE_EQ { "EQ Channel Strip View" } else { "Send Channel Strip View" }) == 1
}

/// A V-Pot mode button pressed: the mode starts (EQ in its Channel Strip view, Send across
/// channels); the same button again switches between the two views.
pub fn mode_button(app: &mut App, row: usize, old: u8, new: u8) {
    let key = if new == MODE_EQ { "EQ Channel Strip View" } else if new == MODE_SEND { "Send Channel Strip View" } else { return };
    let cur = crate::surfext::gx(app, row, key);
    let nv = if old == new { 1 - cur } else if new == MODE_EQ { 1 } else { 0 };
    crate::surfext::set_gx(app, row, key, nv);
}

/// The 32 parameters of the Channel Strip views: page parameter key.
fn page_key(mode: u8) -> &'static str {
    if mode == MODE_EQ { "All EQs Parameter Page" } else { "All Sends Parameter Page" }
}

/// The Channel Strip Parameter pop-up set from the surface (index into STRIP_PARAMS): a mode the
/// surface can carry out, else it stays as it was.
pub fn set_cs_param(app: &mut App, row: usize, idx: usize) -> bool {
    let Some(&(_, mode)) = CS_PARAMS.iter().find(|x| x.0 == idx) else { return false };
    let Some(g) = app.hub.surf.groups.get_mut(row) else { return false };
    g.strip_param = mode;
    crate::surfext::set_gx(app, row, "Channel Strip Parameter", idx as i32);
    true
}

/// The next Channel Strip Parameter the surface supports (a Relative / Toggle control).
pub fn step_cs_param(app: &mut App, row: usize, by: i32) {
    let cur = app.hub.surf.groups.get(row).map_or(0, |g| g.strip_param);
    let i = CS_PARAMS.iter().position(|x| x.1 == cur).unwrap_or(0) as i32;
    let n = CS_PARAMS.len() as i32;
    let nx = (i + by).rem_euclid(n) as usize;
    set_cs_param(app, row, CS_PARAMS[nx].0);
}

/// What V-Pot `k` of device `d` edits in these modes (None: the default handling).
pub fn enc(app: &App, d: usize, k: u8) -> Option<Enc> {
    let s = &app.hub.surf;
    let dev = s.devices.get(d)?;
    if matches!(dev.model, Model::Hui | Model::Generic | Model::RecordingLight | Model::Launchpad) {
        return None;
    }
    let row = dev.row;
    let g = s.groups.get(row)?;
    if g.flip == 2 {
        return None;
    }
    let (e0, _) = crate::surfaces::encoders(app, d);
    let e = e0 + k as usize;
    let strip = || crate::surfaces::strip_of(app, d, k);
    match g.strip_param {
        1 => {
            // Pan on a surround strip: the Surround Parameter
            let t = strip()?;
            let out = crate::mixstate::output_of(app, t);
            if !matches!(out, crate::audio::Out::Surround | crate::audio::Out::Object) {
                return None;
            }
            let i = crate::surfext::gx(app, row, "Surround Parameter").clamp(0, 7) as usize;
            surround_param(out == crate::audio::Out::Object, i, crate::surround::strip_stereo(app, t), app.sur.format.has_height())?;
            Some(Enc { t, act: Act::Surround(i) })
        }
        MODE_SEND => {
            if channel_view(app, row, MODE_SEND) {
                let t = g.track_lock.or(app.selected_track)?;
                let j = crate::surfext::gx(app, row, page_key(MODE_SEND)).max(0) as usize + e;
                (j < 32).then_some(Enc { t, act: Act::Send((j / 4) as u8, j % 4) })
            } else {
                let t = strip()?;
                Some(Enc { t, act: Act::Send((g.send_slot.max(1) - 1) as u8, crate::surfext::gx(app, row, "Send Parameter").clamp(0, 3) as usize) })
            }
        }
        MODE_EQ => {
            if channel_view(app, row, MODE_EQ) {
                let t = g.track_lock.or(app.selected_track)?;
                let j = crate::surfext::gx(app, row, page_key(MODE_EQ)).max(0) as usize + e;
                (j < 32).then_some(Enc { t, act: Act::Eq(j / 4, j % 4) })
            } else {
                let t = strip()?;
                Some(Enc { t, act: Act::Eq((crate::surfext::gx(app, row, "EQ Band").clamp(1, 8) - 1) as usize, crate::surfext::gx(app, row, "EQ Parameter").clamp(0, 3) as usize) })
            }
        }
        MODE_AUTO => Some(Enc { t: strip()?, act: Act::Automation }),
        MODE_DISPLAYED => Some(Enc { t: strip()?, act: Act::Displayed }),
        MODE_FORMAT => Some(Enc { t: strip()?, act: Act::Format }),
        MODE_INPUT => Some(Enc { t: strip()?, act: Act::Input }),
        MODE_OUTPUT => Some(Enc { t: strip()?, act: Act::Output }),
        MODE_GROUP => Some(Enc { t: strip()?, act: Act::Group }),
        crate::surfgrp::MODE_GROUP_EDIT => Some(Enc { t: crate::surfgrp::edited_group(app, row)?, act: Act::GroupSetting(crate::surfgrp::setting_at(app, row, e)?) }),
        _ => None,
    }
}

/// The surround panner parameter (automation number) a Surround Parameter edits on a surround
/// panner or a 3D object panner, when that strip has it.
pub fn surround_param(object: bool, i: usize, stereo: bool, height: bool) -> Option<u8> {
    use crate::surround as s;
    match (object, i) {
        (false, 0) => Some(s::P_ANGLE),
        (false, 1) => Some(s::P_DIVERSITY),
        (false, 2) => Some(s::P_LFE),
        (false, 3) => stereo.then_some(s::P_SPREAD),
        (false, 6) => Some(s::P_CENTER),
        (false, 7) => height.then_some(s::P_ELEVATION),
        // X and Y: the puck's place (the joystick), on a panner through its angle
        (false, 4) => Some(s::P_X),
        (false, 5) => Some(s::P_Y),
        (true, 4) | (true, 0) => Some(s::P_X),
        (true, 5) | (true, 1) => Some(s::P_Y),
        (true, 7) => Some(s::P_Z),
        (true, 3) => stereo.then_some(s::P_OSPREAD),
        _ => None,
    }
}

fn aux_buses(app: &App) -> Vec<usize> {
    app.auxes.iter().map(|a| a.bus).collect()
}

fn send_of(app: &App, t: usize, slot: u8) -> Option<crate::app::SendSlot> {
    app.sends.get(&t).and_then(|l| l.get(slot as usize)).copied()
}

fn eq_of(app: &App, t: usize) -> crate::eq::Params {
    app.eqs.get(&t).copied().unwrap_or_default()
}

/// The panner's puck x / y (−1…1) of a surround strip, from its angle.
fn puck(app: &App, t: usize) -> (f32, f32) {
    let a = app.sur.pan(t).angle.to_radians();
    (a.sin(), a.cos())
}

fn log_norm(v: f32, lo: f32, hi: f32) -> f32 {
    ((v.max(lo).ln() - lo.ln()) / (hi.ln() - lo.ln())).clamp(0.0, 1.0)
}

/// A parameter's value 0–1 (the ring).
pub fn norm(app: &App, e: &Enc) -> f32 {
    match e.act {
        Act::Surround(i) => {
            let out = crate::mixstate::output_of(app, e.t);
            let Some(p) = surround_param(out == crate::audio::Out::Object, i, crate::surround::strip_stereo(app, e.t), app.sur.format.has_height()) else { return 0.0 };
            match (p, out) {
                (crate::surround::P_X, crate::audio::Out::Surround) => (puck(app, e.t).0 + 1.0) / 2.0,
                (crate::surround::P_Y, crate::audio::Out::Surround) => (puck(app, e.t).1 + 1.0) / 2.0,
                _ => crate::surround::param_value(app, e.t, p) / 127.0,
            }
        }
        Act::Eq(b, p) => {
            let eq = eq_of(app, e.t);
            let band = eq.bands[b.min(7)];
            match p {
                0 => log_norm(band.freq, 20.0, 20000.0),
                1 if b == 0 || b == 7 => (band.gain / 8.0).clamp(0.0, 1.0),
                1 => ((band.gain + 24.0) / 48.0).clamp(0.0, 1.0),
                2 => log_norm(band.q, 0.1, 100.0),
                _ => (!band.on) as u8 as f32,
            }
        }
        Act::Send(slot, p) => match send_of(app, e.t, slot) {
            None => 0.0,
            Some(s) => match p {
                0 => aux_buses(app).iter().position(|b| *b == s.bus).map_or(0.0, |i| i as f32 / (aux_buses(app).len().max(2) - 1) as f32),
                1 => crate::automation::db_to_logic(s.level_db) / 127.0,
                2 => (position_of(app, e.t, slot) as f32) / 2.0,
                _ => muted(app, e.t, slot) as u8 as f32,
            },
        },
        Act::Automation => crate::surfaces::param_value(app, e.t, &StripParam::Automation),
        Act::Displayed => {
            let k = crate::automation::shown(app, e.t);
            if k.plugin.is_some() { 0.0 } else { crate::automation::current_value(app, e.t, k) / 127.0 }
        }
        Act::GroupSetting(i) => crate::surfgrp::setting_on(app, e.t, i) as u8 as f32,
        Act::Format | Act::Input | Act::Output | Act::Group => {
            let (cur, len) = choice(app, e);
            cur as f32 / (len.max(2) - 1) as f32
        }
    }
}

/// The strip's choice for Format / Input / Output / Group encoders: the current entry and how
/// many there are.
fn choice(app: &App, e: &Enc) -> (usize, usize) {
    match e.act {
        Act::Format => (crate::surround::strip_stereo(app, e.t) as usize, 2),
        Act::Input => {
            let l = input_list();
            (l.iter().position(|x| *x == app.mix.inputs.get(&e.t).copied().unwrap_or_default()).unwrap_or(0), l.len())
        }
        Act::Output => {
            let l = output_list();
            (l.iter().position(|x| *x == crate::mixstate::output_of(app, e.t)).unwrap_or(0), l.len())
        }
        Act::Group => (crate::mixext::groups_of(app, e.t).first().map_or(0, |g| g + 1), app.mix.groups.len() + 1),
        _ => (0, 1),
    }
}

/// The inputs a channel strip's encoder steps through: none, mono, stereo pairs, busses.
pub fn input_list() -> Vec<crate::mixstate::Input> {
    use crate::mixstate::Input;
    let mut v = vec![Input::None, Input::Mono0];
    v.extend((1..8).map(Input::Mono));
    v.extend((0..4).map(|k| Input::Stereo(2 * k)));
    v.extend((0..8).map(Input::Bus));
    v
}

/// The outputs a channel strip's encoder steps through: Stereo Out, Surround, none, busses.
pub fn output_list() -> Vec<crate::audio::Out> {
    use crate::audio::Out;
    let mut v = vec![Out::Stereo, Out::Surround, Out::Off];
    v.extend((0..16).map(Out::Bus));
    v
}

/// Mono / Stereo for an audio track (its input is a single input or a pair); other strips have
/// no choice.
pub fn set_format(app: &mut App, t: usize, stereo: bool) {
    use crate::mixstate::Input;
    let audio = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|x| x.kind == lg_core::TrackKind::Audio);
    if !audio || crate::surround::strip_stereo(app, t) == stereo {
        return;
    }
    let new = match (app.mix.inputs.get(&t).copied().unwrap_or_default(), stereo) {
        (Input::Mono0, true) => Input::Stereo(0),
        (Input::Mono(k), true) => Input::Stereo(k),
        (Input::Stereo(0), false) => Input::Mono0,
        (Input::Stereo(k), false) => Input::Mono(k),
        (x, _) => x,
    };
    crate::mixstate::checkpoint(app, "Format");
    app.mix.inputs.insert(t, new);
    app.dirty = true;
}

/// The strip's choice `i` of a Format / Input / Output / Group encoder.
fn set_choice(app: &mut App, e: &Enc, i: usize) {
    match e.act {
        Act::Format => set_format(app, e.t, i >= 1),
        Act::Input => {
            if let Some(x) = input_list().get(i).copied() {
                crate::mixstate::checkpoint(app, "Input");
                app.mix.inputs.insert(e.t, x);
                app.dirty = true;
            }
        }
        Act::Output => {
            if let Some(o) = output_list().get(i).copied() {
                if o != crate::mixstate::output_of(app, e.t) {
                    crate::mixstate::set_output(app, e.t, o);
                }
            }
        }
        Act::Group => {
            if i <= app.mix.groups.len() && crate::mixext::groups_of(app, e.t).first().map_or(0, |g| g + 1) != i {
                crate::mixstate::checkpoint(app, "Group");
                // (no group, or this one alone: several groups are the Mixer's)
                crate::mixext::set_groups(app, e.t, &if i == 0 { Vec::new() } else { vec![i - 1] });
            }
        }
        _ => {}
    }
}

/// The text of the choice a Format / Input / Output / Group encoder shows.
fn choice_text(app: &App, e: &Enc) -> String {
    use crate::mixstate::Input;
    use crate::mixext::{io_label, Io};
    match e.act {
        Act::Format => if crate::surround::strip_stereo(app, e.t) { "Stereo" } else { "Mono" }.into(),
        Act::Input => match app.mix.inputs.get(&e.t).copied().unwrap_or_default() {
            Input::None => "No Input".into(),
            Input::Mono0 => io_label(app, Io::Input(0), false),
            Input::Mono(k) => io_label(app, Io::Input(k), false),
            Input::Stereo(k) => format!("{}-{}", k + 1, k + 2),
            Input::Bus(b) => io_label(app, Io::Bus(b), false),
        },
        Act::Output => crate::mixstate::out_label(crate::mixstate::output_of(app, e.t)),
        _ => crate::mixext::group_label(app, e.t).unwrap_or_else(|| "-".into()),
    }
}

/// Pre (0), Post (1) or Post Pan (2) of a send.
pub fn position_of(app: &App, t: usize, slot: u8) -> usize {
    match send_of(app, t, slot) {
        Some(s) if s.pre => 0,
        _ if crate::tm::strip(app, t).send(slot as usize).post_pan => 2,
        _ => 1,
    }
}

pub fn muted(app: &App, t: usize, slot: u8) -> bool {
    app.hub.surf.ext.send_mute.contains_key(&(t, slot))
}

/// The ring mode (Mackie) and value an encoder shows.
pub fn ring(app: &App, e: &Enc) -> (u8, f32) {
    let v = norm(app, e);
    match e.act {
        Act::Surround(0) | Act::Surround(4) | Act::Surround(5) => (0, v),
        Act::Eq(_, 0) | Act::Eq(_, 2) | Act::Eq(_, 1) => (if matches!(e.act, Act::Eq(_, 1)) { 1 } else { 0 }, v),
        Act::Eq(_, _) | Act::Send(_, 0) | Act::Send(_, 2) | Act::Send(_, 3) | Act::Automation => (0, v),
        _ => (2, v),
    }
}

/// The parameter's name in a display cell.
pub fn label(app: &App, e: &Enc) -> String {
    let s = match e.act {
        Act::Surround(i) => ["Angle", "Divers", "LFE", "Spread", "X", "Y", "Center", "Elev"][i.min(7)].to_string(),
        Act::Eq(b, p) => format!("{}{}", b + 1, ["Freq", "Gain", "Q", "Byp"][p.min(3)]),
        Act::Send(slot, p) => format!("S{}{}", slot + 1, ["Dest", "Level", "Pos", "Mute"][p.min(3)]),
        Act::Automation => "Auto".into(),
        Act::Displayed => crate::automation::key_name(app, e.t, crate::automation::shown(app, e.t)),
        Act::Format => "Format".into(),
        Act::Input => "Input".into(),
        Act::Output => "Output".into(),
        Act::Group => "Group".into(),
        Act::GroupSetting(i) => crate::surfgrp::setting_label(i),
    };
    crate::surfpref::short_name(&s)
}

/// The parameter's value as the display shows it.
pub fn text(app: &App, e: &Enc) -> String {
    match e.act {
        Act::Surround(i) => {
            let out = crate::mixstate::output_of(app, e.t);
            let Some(p) = surround_param(out == crate::audio::Out::Object, i, crate::surround::strip_stereo(app, e.t), app.sur.format.has_height()) else { return String::new() };
            let pan = app.sur.pan(e.t);
            match (p, out) {
                (crate::surround::P_ANGLE, _) => format!("{:.0}", pan.angle),
                (crate::surround::P_DIVERSITY, _) => format!("{:.2}", pan.diversity),
                (crate::surround::P_ELEVATION, _) => format!("{:.0}", pan.elevation),
                (crate::surround::P_SPREAD, _) => format!("{:.0}", pan.spread),
                (crate::surround::P_LFE, _) => crate::surfpref::value_text(pan.lfe_db, lg_dsp::Unit::Db, false),
                (crate::surround::P_CENTER, _) => crate::surfpref::value_text(pan.center_db, lg_dsp::Unit::Db, false),
                _ => format!("{:.2}", norm(app, e) * 2.0 - 1.0),
            }
        }
        Act::Eq(b, p) => {
            let band = eq_of(app, e.t).bands[b.min(7)];
            let units = app.logic_settings.on(crate::surfpref::UNITS_PLUGIN);
            match p {
                0 => crate::surfpref::value_text(band.freq, lg_dsp::Unit::Hz, units),
                1 if b == 0 || b == 7 => format!("{:.0}", band.gain),
                1 => crate::surfpref::value_text(band.gain, lg_dsp::Unit::Db, units),
                2 => format!("{:.2}", band.q),
                _ => if band.on { "On".into() } else { "Bypass".into() },
            }
        }
        Act::Send(slot, p) => match send_of(app, e.t, slot) {
            None => String::new(),
            Some(s) => match p {
                0 => app.auxes.iter().find(|a| a.bus == s.bus).map_or("-".into(), |a| a.name.clone()),
                1 => crate::surfpref::value_text(s.level_db, lg_dsp::Unit::Db, app.logic_settings.on(crate::surfpref::UNITS_STRIP)),
                2 => cs::SEND_POSITIONS[position_of(app, e.t, slot)].to_string(),
                _ => if muted(app, e.t, slot) { "Mute".into() } else { "On".into() },
            },
        },
        Act::Automation => crate::automation::mode(app, e.t).name().to_string(),
        Act::Displayed => {
            let k = crate::automation::shown(app, e.t);
            crate::automation::key_label(app, e.t, k, crate::automation::current_value(app, e.t, k))
        }
        Act::Format | Act::Input | Act::Output | Act::Group => choice_text(app, e),
        Act::GroupSetting(i) => if crate::surfgrp::setting_on(app, e.t, i) { "On" } else { "Off" }.into(),
    }
}

/// Sets a surround panner parameter from 0–1 (X / Y on a surround panner move its puck).
pub fn set_surround(app: &mut App, s: usize, p: u8, u: f32) {
    use crate::surround as sr;
    let u = u.clamp(0.0, 1.0);
    if crate::mixstate::output_of(app, s) == crate::audio::Out::Object {
        let mut o = app.sur.object(s);
        match p {
            sr::P_X => o.x = u * 2.0 - 1.0,
            sr::P_Y => o.y = u * 2.0 - 1.0,
            sr::P_Z => o.z = u,
            sr::P_SIZE => o.size = u,
            sr::P_OSPREAD => o.spread = u,
            _ => return,
        }
        app.sur.objects.insert(s, o);
    } else {
        let mut pan = app.sur.pan(s);
        match p {
            sr::P_ANGLE => pan.angle = u * 360.0 - 180.0,
            sr::P_DIVERSITY => pan.diversity = u,
            sr::P_ELEVATION => pan.elevation = u * 90.0,
            sr::P_LFE => pan.lfe_db = u * 88.0 - 82.0,
            sr::P_CENTER => pan.center_db = u * 88.0 - 82.0,
            sr::P_SPREAD => pan.spread = u * 360.0 - 180.0,
            sr::P_X | sr::P_Y => {
                let (x, y) = puck(app, s);
                let v = u * 2.0 - 1.0;
                let (x, y) = if p == sr::P_X { (v, y) } else { (x, v) };
                pan.angle = x.atan2(y).to_degrees();
            }
            _ => return,
        }
        app.sur.pans.insert(s, pan);
    }
    crate::surround_ui::push(app, s);
    let params: Vec<u8> = match p {
        sr::P_X | sr::P_Y if crate::mixstate::output_of(app, s) != crate::audio::Out::Object => vec![sr::P_ANGLE],
        x => vec![x],
    };
    sr::record(app, s, &params);
}

fn edit_eq(app: &mut App, t: usize, f: impl FnOnce(&mut crate::eq::Params)) {
    let mut p = eq_of(app, t);
    f(&mut p);
    app.eqs.insert(t, p);
    if let Ok(mut e) = app.engine.lock() {
        if let Some(tr) = e.tracks.get_mut(t) {
            tr.eq = Some(p);
        }
    }
    app.dirty = true;
}

/// Sets an encoder's parameter to 0–1 (absolute).
pub fn set_norm(app: &mut App, e: &Enc, u: f32) {
    let u = u.clamp(0.0, 1.0);
    match e.act {
        Act::Surround(i) => {
            let out = crate::mixstate::output_of(app, e.t);
            if let Some(p) = surround_param(out == crate::audio::Out::Object, i, crate::surround::strip_stereo(app, e.t), app.sur.format.has_height()) {
                set_surround(app, e.t, p, u);
            }
        }
        Act::Eq(b, p) => edit_eq(app, e.t, |eq| {
            let band = &mut eq.bands[b.min(7)];
            match p {
                0 => band.freq = (20f32.ln() + u * (20000f32.ln() - 20f32.ln())).exp(),
                1 if b == 0 || b == 7 => band.gain = (u * 8.0).round(),
                1 => band.gain = u * 48.0 - 24.0,
                2 => band.q = (0.1f32.ln() + u * (100f32.ln() - 0.1f32.ln())).exp(),
                _ => band.on = u < 0.5,
            }
        }),
        Act::Send(slot, p) => {
            let t = e.t;
            let Some(cur) = send_of(app, t, slot) else { return };
            match p {
                0 => {
                    let b = aux_buses(app);
                    if let Some(bus) = b.get(((u * (b.len().max(1) - 1) as f32).round() as usize).min(b.len().saturating_sub(1))).copied() {
                        set_send(app, t, slot, |s| s.bus = bus);
                    }
                }
                1 => set_send(app, t, slot, |s| s.level_db = crate::automation::logic_to_db(u * 127.0).min(6.0)),
                2 => set_position(app, t, slot, ((u * 2.0).round() as usize).min(2)),
                _ => set_mute(app, t, slot, u >= 0.5, cur),
            }
        }
        Act::Automation => crate::surfaces::set_param(app, e.t, &StripParam::Automation, u),
        Act::Displayed => {
            let k = crate::automation::shown(app, e.t);
            if k.plugin.is_some() {
                return;
            }
            match k.param {
                crate::automation::VOLUME => crate::surfaces::set_param(app, e.t, &StripParam::Volume, u),
                crate::automation::PAN => crate::surfaces::set_param(app, e.t, &StripParam::Pan, u),
                crate::automation::MUTE => crate::surfaces::set_param(app, e.t, &StripParam::Mute, u),
                crate::automation::SOLO => crate::surfaces::set_param(app, e.t, &StripParam::Solo, u),
                p => set_surround(app, e.t, p, u),
            }
        }
        Act::Format | Act::Input | Act::Output | Act::Group => {
            let (_, len) = choice(app, e);
            set_choice(app, e, (u * (len.max(2) - 1) as f32).round() as usize);
        }
        Act::GroupSetting(i) => crate::surfgrp::set_setting(app, e.t, i, u >= 0.5),
    }
}

fn set_send(app: &mut App, t: usize, slot: u8, f: impl FnOnce(&mut crate::app::SendSlot)) {
    if let Some(s) = app.sends.get_mut(&t).and_then(|l| l.get_mut(slot as usize)) {
        f(s);
        app.dirty = true;
        app.load_engine();
    }
}

fn set_position(app: &mut App, t: usize, slot: u8, pos: usize) {
    // (Post Pan is the strip's own send setting, as the send menu's Post Pan)
    crate::tm::edit_strip(app, t, |x| x.send_mut(slot as usize).post_pan = pos == 2);
    set_send(app, t, slot, |s| s.pre = pos == 0);
}

/// A send's Mute: the level goes silent and comes back as it was.
fn set_mute(app: &mut App, t: usize, slot: u8, on: bool, cur: crate::app::SendSlot) {
    if on && !muted(app, t, slot) {
        app.hub.surf.ext.send_mute.insert((t, slot), cur.level_db);
        set_send(app, t, slot, |s| s.level_db = -96.0);
    } else if !on {
        if let Some(l) = app.hub.surf.ext.send_mute.remove(&(t, slot)) {
            set_send(app, t, slot, |s| s.level_db = l);
        }
    }
}

/// An encoder turned `n` clicks.
pub fn turn(app: &mut App, e: &Enc, n: i32) {
    let res = app.logic_settings.get("Control Surfaces / General / Resolution of Relative Controls:").parse::<f32>().unwrap_or(128.0).max(1.0);
    let cur = norm(app, e);
    let nv = match e.act {
        // menus and switches: a click a step
        Act::Send(_, 0) => {
            let len = aux_buses(app).len().max(2) as f32 - 1.0;
            cur + n.signum() as f32 / len
        }
        Act::Send(_, 2) => cur + n.signum() as f32 / 2.0,
        Act::Send(_, 3) | Act::Eq(_, 3) | Act::GroupSetting(_) => {
            if n > 0 { 1.0 } else { 0.0 }
        }
        Act::Automation => cur + n.signum() as f32 / 4.0,
        Act::Format | Act::Input | Act::Output | Act::Group => cur + n.signum() as f32 / (choice(app, e).1.max(2) - 1) as f32,
        Act::Eq(b, 1) if b == 0 || b == 7 => cur + n.signum() as f32 / 8.0,
        Act::Displayed if matches!(crate::automation::shown(app, e.t).param, crate::automation::MUTE | crate::automation::SOLO) => {
            if n > 0 { 1.0 } else { 0.0 }
        }
        _ => cur + n as f32 / res,
    };
    set_norm(app, e, nv);
    let (name, val) = (label(app, e), text(app, e));
    crate::surfpref::help_tag(&app.logic_settings, &name, &val, std::time::Instant::now());
}

/// An encoder pushed: the parameter back to its default (EQ bypass: toggled).
pub fn reset(app: &mut App, e: &Enc) {
    match e.act {
        Act::Surround(0) | Act::Surround(1) => set_norm(app, e, if matches!(e.act, Act::Surround(0)) { 0.5 } else { 0.0 }),
        Act::Surround(_) => {}
        Act::Eq(b, p) => {
            let d = crate::eq::Params::default().bands[b.min(7)];
            edit_eq(app, e.t, |eq| {
                let band = &mut eq.bands[b.min(7)];
                match p {
                    0 => band.freq = d.freq,
                    1 => band.gain = d.gain,
                    2 => band.q = d.q,
                    _ => band.on = !band.on,
                }
            });
        }
        Act::Send(slot, 1) => set_send(app, e.t, slot, |s| s.level_db = -f32::EPSILON.min(0.0)),
        Act::Send(slot, 3) => {
            if let Some(cur) = send_of(app, e.t, slot) {
                set_mute(app, e.t, slot, !muted(app, e.t, slot), cur);
            }
        }
        _ => {}
    }
}

/// Bank / Channel buttons in a mode with its own paging: the Channel Strip views page their 32
/// parameters (by the encoders, or by one); across channels Channel ◀ ▶ pick the EQ band / send
/// slot. True when taken.
pub fn bank(app: &mut App, d: usize, left: bool, by_one: bool) -> bool {
    let row = app.hub.surf.devices[d].row;
    let mode = app.hub.surf.groups[row].strip_param;
    if mode != MODE_EQ && mode != MODE_SEND {
        return false;
    }
    let dir = if left { -1 } else { 1 };
    if channel_view(app, row, mode) {
        let (_, n_enc) = crate::surfaces::encoders(app, d);
        let step = if by_one || app.hub.surf.groups[row].page_by_one { 1 } else { n_enc as i32 };
        let key = page_key(mode);
        let nv = (crate::surfext::gx(app, row, key) + dir * step).clamp(0, 32 - 1);
        crate::surfext::set_gx(app, row, key, nv);
        return true;
    }
    if by_one {
        if mode == MODE_EQ {
            let nv = (crate::surfext::gx(app, row, "EQ Band") + dir).clamp(1, 8);
            crate::surfext::set_gx(app, row, "EQ Band", nv);
        } else {
            let g = &mut app.hub.surf.groups[row];
            g.send_slot = (g.send_slot + dir).clamp(1, 8);
        }
        return true;
    }
    false
}

// ---- Flip Group --------------------------------------------------------------------------------

/// The assignment as it acts now: while the group's Flip is on, an assignment in a flip group takes
/// the parameter of its partner (the other active assignment with that Flip Group number). On
/// devices Studio has no module for (learned assignments) the pair must be one absolute control
/// (fader) and one relative (encoder).
pub fn flipped(app: &App, i: usize) -> Option<Assignment> {
    let list = &app.hub.surf.assign.list;
    let a = list.get(i)?;
    if a.flip_group == 0 || app.hub.surf.groups.first().is_none_or(|g| g.flip == 0 || g.flip == 3) || !app.hub.surf.assign.is_active(i) {
        return None;
    }
    let absolute = |a: &Assignment| matches!(a.value_mode, ValueMode::Direct | ValueMode::Scaled);
    let j = (0..list.len()).find(|&j| j != i && list[j].flip_group == a.flip_group && app.hub.surf.assign.is_active(j) && absolute(&list[j]) != absolute(a))?;
    let mut b = a.clone();
    b.class = list[j].class.clone();
    Some(b)
}

// ---- Touch / Release ---------------------------------------------------------------------------

/// A Touch/Release message from a control: an assignment's touch pattern matches (a non-zero value:
/// touched). Applies only to Channel Strip assignments of automatable parameters. Returns true when
/// the message was a touch message.
pub fn touch_in(app: &mut App, port: &str, bytes: &[u8]) -> bool {
    let mut hit = false;
    for i in 0..app.hub.surf.assign.list.len() {
        let a = &app.hub.surf.assign.list[i];
        if a.touch.is_empty() || !app.hub.surf.assign.is_active(i) || !touch_applies(a) || (!a.port.is_empty() && a.port != port) {
            continue;
        }
        if let Some((v, _)) = cs::match_msg(&a.touch, bytes) {
            let on = v != 0;
            if on {
                app.hub.surf.ext.touching.insert(i);
            } else {
                app.hub.surf.ext.touching.remove(&i);
            }
            hit = true;
        }
    }
    hit
}

/// Touch/Release belongs to the Channel Strip class and automatable parameters.
pub fn touch_applies(a: &Assignment) -> bool {
    matches!(&a.class, Class::Strip { param: StripParam::Volume | StripParam::Pan | StripParam::Send(_) | StripParam::Plugin(_, _), .. })
}

/// A control moved a channel parameter: it goes into the track's automation as the automation mode
/// says (the automation recorder checks Touch / Latch / Write and playback). `touched`: the control
/// is touched (for a learned assignment without a Touch/Release message: always, as it moves);
/// in Touch mode only a touched control writes.
pub fn record_param(app: &mut App, t: usize, param: &StripParam, touched: bool) {
    if crate::automation::mode(app, t) == crate::automation::AutoMode::Touch && !touched {
        return;
    }
    let v = crate::surfaces::param_value(app, t, param);
    let (lane, v) = match param {
        StripParam::Volume => (crate::automation::VOLUME, crate::automation::db_to_logic(crate::automation::logic_to_db(v * 127.0))),
        StripParam::Pan => (crate::automation::PAN, v * 127.0),
        _ => return,
    };
    crate::automation::record(app, t, lane, v);
}

/// A learned Channel Strip assignment ran: its parameter is recorded (see record_param).
pub fn record_move(app: &mut App, i: usize, t: usize, param: &StripParam) {
    let has_touch = app.hub.surf.assign.list.get(i).is_some_and(|a| !a.touch.is_empty());
    let touched = !has_touch || app.hub.surf.ext.touching.contains(&i);
    record_param(app, t, param, touched);
}

// ---- Text Feedback -----------------------------------------------------------------------------

/// The text version of an assignment's value for a Mackie display: (device output port, LCD offset
/// of the cell, text). The cell is the lower row under the assignment's fader-bank strip.
pub fn text_feedback(app: &App, a: &Assignment, v: f32) -> Option<(String, u8, String, bool)> {
    if !a.text_feedback {
        return None;
    }
    let dev = app.hub.surf.devices.iter().find(|d| !d.out_port.is_empty() && d.in_port == a.port && matches!(d.model, Model::MackieControl | Model::MackieExtender))?;
    let cell = match &a.class {
        Class::Strip { strip: Strip::FaderBank(k), .. } => (*k).clamp(0, 7) as u8,
        _ => 0,
    };
    let s = match &a.class {
        Class::Strip { param: StripParam::Volume, .. } => crate::surfpref::value_text(crate::automation::logic_to_db(v * 127.0), lg_dsp::Unit::Db, false),
        Class::Strip { param: StripParam::Pan, .. } => format!("{:+.0}", (v * 2.0 - 1.0) * 64.0),
        _ => format!("{:.0}", v * 100.0),
    };
    Some((dev.out_port.clone(), 56 + cell * 7, cs::lcd_cell(&s), dev.model == Model::MackieExtender))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surfaces::{Device, Model};
    use lg_core::ctrlsurf::parse_msg;

    fn setup() -> (App, egui::Context) {
        let mut app = crate::tm::test_app();
        let ctx = egui::Context::default();
        let dev = Device { model: Model::MackieControl, in_port: "mcu-in".into(), out_port: "mcu-out".into(), row: 0, col: 0, color: 0, version: String::new(), transport_click: false, touchless: false, backlight_min: 0, serial: String::new(), touch_sens: 3, light: Default::default() };
        app.hub.surf.devices = vec![dev];
        app.hub.surf.groups = vec![Default::default()];
        crate::surfaces::test_prepare(&mut app);
        app.logic_settings.0.insert(crate::surfpref::PICKUP.into(), "0".into());
        (app, ctx)
    }

    #[test]
    fn surround_params_by_strip() {
        use crate::surround as s;
        assert_eq!(surround_param(false, 0, false, false), Some(s::P_ANGLE));
        assert_eq!(surround_param(false, 3, false, false), None);
        assert_eq!(surround_param(false, 3, true, false), Some(s::P_SPREAD));
        assert_eq!(surround_param(false, 7, false, false), None);
        assert_eq!(surround_param(true, 5, false, false), Some(s::P_Y));
    }

    #[test]
    fn eq_mode_edits_band_parameters() {
        let (mut app, ctx) = setup();
        app.selected_track = Some(0);
        // the EQ button: the selected channel's 32 parameters (band 1 freq, gain, Q, bypass, band 2 …)
        crate::surfaces::mcu_press(&mut app, &ctx, 0, cs::mcu::ASSIGN_EQ);
        assert_eq!(app.hub.surf.groups[0].strip_param, MODE_EQ);
        assert!(channel_view(&app, 0, MODE_EQ));
        let e = enc(&app, 0, 4).unwrap();
        assert_eq!(e.act, Act::Eq(1, 0));
        let f0 = eq_of(&app, 0).bands[1].freq;
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10 + 4, 0x01 | 0x00]);
        assert!(eq_of(&app, 0).bands[1].freq > f0, "turning up raises the band's frequency");
        // the second page starts at parameter 8 (band 3)
        crate::surfext::set_gx(&mut app, 0, "All EQs Parameter Page", 8);
        assert_eq!(enc(&app, 0, 0).unwrap().act, Act::Eq(2, 0));
        // pressing the button again: across channels, band and parameter from the group
        crate::surfaces::mcu_press(&mut app, &ctx, 0, cs::mcu::ASSIGN_EQ);
        assert!(!channel_view(&app, 0, MODE_EQ));
        crate::surfext::set_gx(&mut app, 0, "EQ Band", 3);
        crate::surfext::set_gx(&mut app, 0, "EQ Parameter", 2);
        assert_eq!(enc(&app, 0, 0).unwrap().act, Act::Eq(2, 2));
        let q0 = eq_of(&app, 0).bands[2].q;
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x41]);
        assert!(eq_of(&app, 0).bands[2].q < q0, "turning down lowers Q");
        // Bypass: up bypasses the band
        crate::surfext::set_gx(&mut app, 0, "EQ Parameter", 3);
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x01]);
        assert!(!eq_of(&app, 0).bands[2].on);
        assert_eq!(text(&app, &enc(&app, 0, 0).unwrap()), "Bypass");
    }

    #[test]
    fn send_mode_parameters() {
        let (mut app, ctx) = setup();
        app.auxes.push(crate::app::AuxStrip { name: "Reverb".into(), bus: 1, volume_db: 0.0, pan: 0.0, mute: false, solo: false, inserts: Vec::new(), output: crate::audio::Out::Stereo });
        app.sends.insert(0, vec![crate::app::SendSlot { bus: 1, level_db: -6.0, pre: false }]);
        app.selected_track = Some(0);
        crate::surfaces::mcu_press(&mut app, &ctx, 0, cs::mcu::ASSIGN_SEND);
        assert_eq!(app.hub.surf.groups[0].strip_param, MODE_SEND);
        // Level (default): the V-Pot moves the send level
        let before = app.sends[&0][0].level_db;
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x05]);
        assert!(app.sends[&0][0].level_db > before);
        // Position: Pre / Post / Post Pan
        crate::surfext::set_gx(&mut app, 0, "Send Parameter", 2);
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x41]);
        assert!(app.sends[&0][0].pre);
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x01]);
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x01]);
        assert_eq!(position_of(&app, 0, 0), 2);
        assert_eq!(text(&app, &enc(&app, 0, 0).unwrap()), "Post Pan");
        app.load_engine();
        assert!(app.engine.lock().unwrap().ext.tracks[0].sends[0].post_pan, "reaches the engine");
        // Mute: silent, and back at the old level
        crate::surfext::set_gx(&mut app, 0, "Send Parameter", 3);
        let lvl = app.sends[&0][0].level_db;
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x01]);
        assert!(app.sends[&0][0].level_db <= -90.0);
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x41]);
        assert_eq!(app.sends[&0][0].level_db, lvl);
        // Channel Strip view: eight sends times four parameters, slot 1's Level is parameter 2
        crate::surfaces::mcu_press(&mut app, &ctx, 0, cs::mcu::ASSIGN_SEND);
        assert!(channel_view(&app, 0, MODE_SEND));
        assert_eq!(enc(&app, 0, 1).unwrap().act, Act::Send(0, 1));
        assert_eq!(enc(&app, 0, 7).unwrap().act, Act::Send(1, 3));
        crate::surfext::set_gx(&mut app, 0, "All Sends Parameter Page", 28);
        assert_eq!(enc(&app, 0, 3).unwrap().act, Act::Send(7, 3));
        assert!(enc(&app, 0, 4).is_none());
    }

    #[test]
    fn surround_parameter_on_surround_strips() {
        let (mut app, ctx) = setup();
        app.mix.outputs.insert(0, crate::audio::Out::Surround);
        app.hub.surf.groups[0].strip_param = 1;
        assert_eq!(enc(&app, 0, 0).unwrap().act, Act::Surround(0));
        let a0 = app.sur.pan(0).angle;
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x10]);
        assert_ne!(app.sur.pan(0).angle, a0, "Angle");
        crate::surfext::set_gx(&mut app, 0, "Surround Parameter", 1);
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x10]);
        assert!(app.sur.pan(0).diversity > 0.0, "Diversity");
        crate::surfext::set_gx(&mut app, 0, "Surround Parameter", 2);
        let lfe = app.sur.pan(0).lfe_db;
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x10]);
        assert_ne!(app.sur.pan(0).lfe_db, lfe, "LFE");
        // a stereo-output strip keeps the plain Pan
        assert!(enc(&app, 0, 1).is_none() || crate::mixstate::output_of(&app, 1) == crate::audio::Out::Surround);
    }

    #[test]
    fn automation_and_displayed_parameter() {
        let (mut app, ctx) = setup();
        assert!(set_cs_param(&mut app, 0, 5));
        assert_eq!(app.hub.surf.groups[0].strip_param, MODE_AUTO);
        app.auto_mode.insert(0, crate::automation::AutoMode::Read);
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x01]);
        assert_eq!(app.auto_mode[&0], crate::automation::AutoMode::Touch);
        // Displayed Par.: the encoder sets the parameter shown in the Tracks window
        assert!(set_cs_param(&mut app, 0, 7));
        crate::automation::show_key(&mut app, 0, crate::automation::Key::channel(crate::automation::PAN));
        let pan = app.project.as_ref().unwrap().tracks[0].pan;
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x20]);
        assert!(app.project.as_ref().unwrap().tracks[0].pan > pan);
        assert!(!set_cs_param(&mut app, 0, 8), "past the list: nothing");
    }

    #[test]
    fn flip_group_swaps_fader_and_encoder() {
        let (mut app, ctx) = setup();
        let mut fader = Assignment::learned("pad", parse_msg("B0 07 Lo7"), Class::Strip { strip: Strip::Index(0), param: StripParam::Volume });
        fader.value_mode = ValueMode::Direct;
        fader.flip_group = 3;
        let mut knob = Assignment::learned("pad", parse_msg("B0 0A Lo7"), Class::Strip { strip: Strip::Index(0), param: StripParam::Pan });
        knob.value_mode = ValueMode::Relative;
        knob.flip_group = 3;
        app.hub.surf.assign.list = vec![fader, knob];
        let pan0 = app.project.as_ref().unwrap().tracks[0].pan;
        let vol0 = app.project.as_ref().unwrap().tracks[0].volume_db;
        // not flipped: the fader sets the volume
        crate::surfaces::assignments_test(&mut app, &ctx, "pad", &[0xB0, 0x07, 100]);
        assert_ne!(app.project.as_ref().unwrap().tracks[0].volume_db, vol0);
        // flipped: the fader moves the pan
        app.hub.surf.groups[0].flip = 1;
        let pan1 = app.project.as_ref().unwrap().tracks[0].pan;
        crate::surfaces::assignments_test(&mut app, &ctx, "pad", &[0xB0, 0x07, 20]);
        assert_ne!(app.project.as_ref().unwrap().tracks[0].pan, pan1);
        let _ = pan0;
        // two absolute controls aren't a flip pair
        app.hub.surf.assign.list[1].value_mode = ValueMode::Direct;
        assert!(flipped(&app, 0).is_none());
    }

    #[test]
    fn touch_release_writes_automation_and_text_feedback() {
        let (mut app, ctx) = setup();
        let mut fader = Assignment::learned("pad", parse_msg("B0 07 Lo7"), Class::Strip { strip: Strip::Index(0), param: StripParam::Volume });
        fader.value_mode = ValueMode::Direct;
        fader.touch = parse_msg("90 60 Lo7");
        fader.text_feedback = true;
        app.hub.surf.assign.list = vec![fader];
        app.auto_mode.insert(0, crate::automation::AutoMode::Touch);
        app.play_stop();
        // moved without a touch: Touch mode writes nothing
        crate::surfaces::assignments_test(&mut app, &ctx, "pad", &[0xB0, 0x07, 100]);
        assert!(crate::automation::lane_of(&app, 0, crate::automation::Key::channel(crate::automation::VOLUME)).is_none_or(|l| l.points.is_empty()));
        // touched: it writes
        assert!(touch_in(&mut app, "pad", &[0x90, 0x60, 127]));
        crate::surfaces::assignments_test(&mut app, &ctx, "pad", &[0xB0, 0x07, 90]);
        assert!(crate::automation::lane_of(&app, 0, crate::automation::Key::channel(crate::automation::VOLUME)).is_some_and(|l| !l.points.is_empty()));
        // released
        assert!(touch_in(&mut app, "pad", &[0x90, 0x60, 0]));
        assert!(app.hub.surf.ext.touching.is_empty());
        app.stop();
        // Text Feedback goes to a Mackie display only
        let a = app.hub.surf.assign.list[0].clone();
        assert!(text_feedback(&app, &a, 0.5).is_none());
        let mut b = a;
        b.port = "mcu-in".into();
        let (port, off, txt, _) = text_feedback(&app, &b, 0.7).unwrap();
        assert_eq!((port.as_str(), off), ("mcu-out", 56));
        assert_eq!(txt.trim().is_empty(), false);
    }

    #[test]
    fn split_mode_sections() {
        let (mut app, _ctx) = setup();
        app.selected_track = Some(0);
        app.hub.surf.groups[0].strip_param = crate::surfpref::MODE_INSTRUMENT;
        assert_eq!(crate::surfpref::part_at(&app, 0, 5).unwrap().n, 8);
        crate::surfext::set_gx(&mut app, 0, "Split: no. of upper parameters", 3);
        let up = crate::surfpref::part_at(&app, 0, 2).unwrap();
        assert_eq!((up.rel, up.n), (2, 3));
        let low = crate::surfpref::part_at(&app, 0, 3).unwrap();
        assert_eq!((low.rel, low.n, low.key), (0, 5, "Plug-in Param Page (Split Lower)"));
        crate::surfext::set_gx(&mut app, 0, "Insert Type (Split Lower)", 1);
        assert_eq!(crate::surfpref::part_at(&app, 0, 4).unwrap().key, "Inst Param Page (Split Lower)");
        crate::surfext::set_gx(&mut app, 0, "Split: no. of upper parameters", 0);
        assert_eq!(crate::surfpref::part_at(&app, 0, 4).unwrap().n, 8);
    }

    #[test]
    fn format_input_output_and_group_encoders() {
        use crate::mixstate::Input;
        let (mut app, ctx) = setup();
        let t = 0;
        let audio = app.project.as_ref().unwrap().tracks.iter().position(|x| x.kind == lg_core::TrackKind::Audio);
        // each Channel Strip Parameter entry is carried out now
        for idx in 0..8 {
            assert!(set_cs_param(&mut app, 0, idx), "{idx}");
        }
        // Output: a click steps to the next output (Stereo Out -> Surround), the display names it
        assert!(set_cs_param(&mut app, 0, 4));
        app.mix.outputs.insert(t, crate::audio::Out::Stereo);
        assert_eq!(enc(&app, 0, 0).unwrap().act, Act::Output);
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x01]);
        assert_eq!(crate::mixstate::output_of(&app, t), crate::audio::Out::Surround);
        assert_eq!(text(&app, &enc(&app, 0, 0).unwrap()), "Surround");
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x41]);
        assert_eq!(crate::mixstate::output_of(&app, t), crate::audio::Out::Stereo);
        // Input: steps along none, Input 1, 2 ...
        assert!(set_cs_param(&mut app, 0, 3));
        app.mix.inputs.insert(t, Input::None);
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x01]);
        assert_eq!(app.mix.inputs[&t], Input::Mono0);
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x01]);
        assert_eq!(app.mix.inputs[&t], Input::Mono(1));
        // Group: none or one group
        assert!(set_cs_param(&mut app, 0, 6));
        app.mix.groups.push(crate::mixstate::Group::new());
        app.mix.group_of.remove(&t);
        assert_eq!(text(&app, &enc(&app, 0, 0).unwrap()), "-");
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x01]);
        assert_eq!(app.mix.group_of.get(&t), Some(&0));
        crate::surfaces::mcu_in_test(&mut app, &ctx, 0, &[0xB0, 0x10, 0x41]);
        assert!(app.mix.group_of.get(&t).is_none());
        // Format: an audio strip toggles mono and stereo
        if let Some(a) = audio {
            assert!(set_cs_param(&mut app, 0, 2));
            app.mix.inputs.insert(a, Input::Mono0);
            let e = Enc { t: a, act: Act::Format };
            assert_eq!(text(&app, &e), "Mono");
            turn(&mut app, &e, 1);
            assert_eq!(text(&app, &e), "Stereo");
            assert_eq!(app.mix.inputs[&a], Input::Stereo(0));
            turn(&mut app, &e, -1);
            assert_eq!(app.mix.inputs[&a], Input::Mono0);
        }
    }
}
