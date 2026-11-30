//! More Environment behaviour: Import's Assign by Identical, Icon/Name and Port/MIDI Channel
//! matching, the project's single master channel strip, an alias's Share Name / Share Size, the
//! Bank Message choices (with the custom list's transmission order) and moving a selected group
//! of faders (proportional, Option: linear, Option-Shift: all the same).

use crate::environment::{Env, Ev, Id, Kind, Obj};

/// Import ▸ Assign by …
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Assign {
    /// Same type, icon, name, port and MIDI channel; an object with the same Unique ID first.
    Identical,
    /// Like Assign by Name (80 % similar names), but the icons must match too.
    IconName,
    /// Same port and channel; else Port 0 (Off) with the same channel; else the same channel.
    PortChannel,
}

/// Name similarity (0–1): shared characters in order (Assign by Name's 80 percent).
pub fn similar(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.to_lowercase().chars().collect(), b.to_lowercase().chars().collect());
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    // longest common subsequence
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 0..a.len() {
        for j in 0..b.len() {
            d[i + 1][j + 1] = if a[i] == b[j] { d[i][j] + 1 } else { d[i][j + 1].max(d[i + 1][j]) };
        }
    }
    d[a.len()][b.len()] as f32 / a.len().max(b.len()) as f32
}

/// The source object each destination object gets (destination id → source id).
pub fn assign(dst: &Env, src: &Env, how: Assign) -> Vec<(Id, Id)> {
    let mut out = Vec::new();
    for o in &dst.objects {
        let same = |s: &&Obj| s.kind == o.kind;
        let pick = match how {
            Assign::Identical => {
                let ident = |s: &&Obj| same(s) && s.icon == o.icon && s.name == o.name && s.port == o.port && s.p("ch") == o.p("ch");
                src.obj(o.id).filter(|s| ident(s)).or_else(|| src.objects.iter().find(ident))
            }
            Assign::IconName => src.objects.iter().find(|s| same(s) && s.icon == o.icon && similar(&s.name, &o.name) >= 0.8),
            Assign::PortChannel => {
                let ch = |s: &&Obj| same(s) && s.p("ch") == o.p("ch");
                src.objects.iter().find(|s| ch(s) && s.port == o.port).or_else(|| src.objects.iter().find(|s| ch(s) && s.port.is_empty())).or_else(|| src.objects.iter().find(ch))
            }
        };
        if let Some(s) = pick {
            out.push((o.id, s.id));
        }
    }
    out
}

/// The channel strip type index of Master (environment::STRIP_TYPES).
pub const MASTER: i32 = 6;

/// Sets a channel strip object's type; only one master strip can exist in a project, so a second
/// one is refused (false).
pub fn set_strip_type(env: &mut Env, id: Id, ty: i32) -> bool {
    if ty == MASTER && env.objects.iter().any(|o| o.id != id && o.kind == Kind::ChannelStrip && o.p("type") == MASTER) {
        return false;
    }
    match env.obj_mut(id) {
        Some(o) if o.kind == Kind::ChannelStrip => {
            o.set("type", ty);
            true
        }
        _ => false,
    }
}

/// How an alias is shown: with Share Name / Share Size on it takes its original's name / size,
/// off it keeps its own (so it can be renamed and resized).
pub fn alias_shown(env: &Env, o: &Obj) -> Obj {
    let mut a = o.clone();
    if o.kind != Kind::Alias {
        return a;
    }
    if let Some(orig) = env.obj(o.p("ref") as Id) {
        if o.on("sname") {
            a.name = orig.name.clone();
        }
        if o.on("ssize") {
            a.w = orig.w;
            a.h = orig.h;
        }
    }
    a
}

/// The Bank Message pop-up: controller 32, controller 0, presets for common synths, custom.
pub const BANK_MSGS: &[&str] = &["Control 32", "Control 0", "Roland GS (Control 0 = bank, 32 = 0)", "Yamaha XG (Control 0 = 0, 32 = bank)", "Korg (Control 0 = 0, 32 = bank, Program)", "Custom"];

/// A bank's messages, per the Bank Message choice. The custom list (lines
/// "bank[(letter)]<TAB>status<TAB>d1<TAB>d2") is used when Custom is chosen or the bank has
/// entries; a letter in parentheses beside the bank number sets the transmission order.
pub fn bank_events(o: &Obj, bank: i32, ch: u8) -> Vec<Ev> {
    let seq = bank_sequence(o, bank, ch);
    if !seq.is_empty() || o.p("bankmsg") == 5 {
        return seq.into_iter().filter_map(|m| if let BankMsg::Event(e) = m { Some(e) } else { None }).collect();
    }
    let b = bank.clamp(0, 127) as u8;
    let cc = |n: u8, v: u8| Ev::new(0xB0, ch, n, v);
    match o.p("bankmsg") {
        0 => vec![cc(32, b)],
        2 => vec![cc(0, b), cc(32, 0)],
        3 | 4 => vec![cc(0, 0), cc(32, b)],
        _ => vec![cc(0, b)],
    }
}

/// One message of a custom bank list: a short event or a SysEx message (F0 ... F7).
#[derive(Clone, Debug, PartialEq)]
pub enum BankMsg {
    Event(Ev),
    SysEx(Vec<u8>),
}

/// A SysEx message typed as hex bytes ("F0 43 10 .. F7"); F0 / F7 are added when missing.
pub fn parse_sysex_hex(t: &str) -> Option<Vec<u8>> {
    let mut v: Vec<u8> = Vec::new();
    for w in t.split(|c: char| c.is_whitespace() || c == ',') .filter(|w| !w.is_empty()) {
        let w = w.trim_start_matches("0x");
        let b = u8::from_str_radix(w, 16).ok()?;
        v.push(b);
    }
    if v.is_empty() {
        return None;
    }
    if v[0] != 0xF0 {
        v.insert(0, 0xF0);
    }
    if *v.last().unwrap() != 0xF7 {
        v.push(0xF7);
    }
    // (only the first and last bytes may have the top bit set)
    if v[1..v.len() - 1].iter().any(|b| *b > 0x7F) || v.len() < 2 {
        return None;
    }
    Some(v)
}

pub fn sysex_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
}

/// The custom list of a bank, in letter order: events and SysEx rows ("bank<TAB>F0<TAB>hex bytes").
pub fn bank_sequence(o: &Obj, bank: i32, ch: u8) -> Vec<BankMsg> {
    let mut custom: Vec<(char, BankMsg)> = o.texts.get("banks").map(|t| t.lines().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        let head = f.first()?.trim();
        let (num, letter) = match head.split_once('(') {
            Some((n, rest)) => (n.trim(), rest.trim_end_matches(')').chars().next().unwrap_or(' ')),
            None => (head.trim_end_matches(|c: char| c.is_alphabetic()), ' '),
        };
        if num.parse::<i32>().ok()? != bank {
            return None;
        }
        let st = u8::from_str_radix(f.get(1)?.trim_start_matches("0x"), 16).ok()?;
        let m = if st == 0xF0 {
            BankMsg::SysEx(parse_sysex_hex(f.get(2)?)?)
        } else {
            BankMsg::Event(Ev::new(st & 0xF0, ch, f.get(2)?.parse().ok()?, f.get(3)?.parse().ok()?))
        };
        Some((letter.to_ascii_lowercase(), m))
    }).collect()).unwrap_or_default();
    custom.sort_by_key(|(l, _)| *l);
    custom.into_iter().map(|(_, m)| m).collect()
}

/// The SysEx messages of the current bank (sent before the Program Change on a bank change).
pub fn bank_sysex(o: &Obj, bank: i32) -> Vec<Vec<u8>> {
    bank_sequence(o, bank, 0).into_iter().filter_map(|m| if let BankMsg::SysEx(b) = m { Some(b) } else { None }).collect()
}

/// Moving one of several selected faders: plain proportional (relative positions kept), Option
/// linear (absolute differences kept), Option-Shift all to the same value. `faders` are
/// (min, max, value); returns the new values, the dragged one (`idx`) at `new`.
pub fn group_move(faders: &[(i32, i32, i32)], idx: usize, new: i32, option: bool, shift: bool) -> Vec<i32> {
    let Some(&(_, _, old)) = faders.get(idx) else { return Vec::new() };
    faders.iter().enumerate().map(|(i, &(lo, hi, v))| {
        let (lo, hi) = (lo.min(hi), hi.max(lo));
        let nv = if i == idx {
            new
        } else if option && shift {
            new
        } else if option {
            v + (new - old)
        } else if old - lo == 0 {
            v + (new - old)
        } else {
            lo + ((v - lo) as f64 * (new - lo) as f64 / (old - lo) as f64).round() as i32
        };
        nv.clamp(lo, hi)
    }).collect()
}

// ---- instrument objects: Staff Style, multi-instrument names in the track list ------------------

/// The General MIDI drum kits (the program that starts each) on channel 10.
pub const GM_DRUM_KITS: [(usize, &str); 9] = [(0, "Standard Kit"), (8, "Room Kit"), (16, "Power Kit"), (24, "Electronic Kit"), (25, "TR-808 Kit"), (32, "Jazz Kit"), (40, "Brush Kit"), (48, "Orchestra Kit"), (56, "SFX Kit")];

/// The drum kit a program number (0-127) selects on channel 10: the nearest kit at or below it.
pub fn gm_drum_kit_name(prog: usize) -> &'static str {
    GM_DRUM_KITS.iter().rev().find(|k| k.0 <= prog).map_or("Standard Kit", |k| k.1)
}

/// The staff style an instrument object's Staff Style choice names (None: Auto, which the Score
/// picks from the notes' pitch range). The names are the Score's styles.
pub fn staff_style_of_choice(choice: i32) -> Option<&'static str> {
    match choice {
        1 => Some("Treble"),
        2 => Some("Bass"),
        3 => Some("Piano"),
        4 => Some("# Drums"),
        5 => Some("Guitar"),
        _ => None,
    }
}

/// The Staff Style a track's own parameter names (its pop-up's text; None: Auto).
pub fn staff_style_of_track(text: &str) -> Option<&'static str> {
    match text {
        "Treble" => Some("Treble"),
        "Bass" => Some("Bass"),
        "Piano" => Some("Piano"),
        "Lead Sheet" => Some("Lead Sheet"),
        "Guitar" => Some("Guitar"),
        "Drums" => Some("# Drums"),
        _ => None,
    }
}

impl Obj {
    /// A multi-instrument program's name as its window and the track list show it: on
    /// subchannel 10 with "Use GM Drum Program Names for Channel 10" the GM drum kit's name.
    pub fn sub_program_name(&self, sub: u8, bank: usize, prog: usize) -> String {
        if sub == 10 && self.kind == Kind::MultiInstrument && self.on("gmdrums") {
            return gm_drum_kit_name(prog).to_string();
        }
        self.program_name(bank, prog)
    }

    /// The text a track routed to subchannel `sub` of this multi-instrument shows in the track
    /// list: the multi-instrument's name and the channel (the subchannel's Program box off), or
    /// its short name, the channel and the program name (on).
    pub fn track_list_name(&self, sub: u8) -> String {
        let key = |k: &str| format!("s{sub}.{k}");
        if self.on(&key("prog_on")) {
            let short = self.texts.get("short").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| self.name.chars().take(4).collect());
            format!("{short} {sub} {}", self.sub_program_name(sub, self.p(&key("bank")).max(0) as usize, self.p(&key("prog")).max(0) as usize))
        } else {
            format!("{} {sub}", self.name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bank_sysex_rows() {
        let mut o = Obj::new(1, Kind::Instrument, 2, 0.0, 0.0);
        o.texts.insert("banks".into(), "3\tF0\tF0 43 10 4C 00 F7\n3\tB0\t0\t5\n4\tF0\t7E 7F 09 01".into());
        assert_eq!(bank_sysex(&o, 3), vec![vec![0xF0, 0x43, 0x10, 0x4C, 0x00, 0xF7]]);
        assert_eq!(bank_sysex(&o, 4), vec![vec![0xF0, 0x7E, 0x7F, 0x09, 0x01, 0xF7]]);
        assert_eq!(bank_events(&o, 3, 0), vec![Ev::new(0xB0, 0, 0, 5)]);
        // a bank with only SysEx sends no default bank select
        assert!(bank_events(&o, 4, 0).is_empty());
        assert_eq!(parse_sysex_hex("F0 90 F7"), None);
        assert_eq!(sysex_hex(&[0xF0, 1, 0xF7]), "F0 01 F7");
    }

    #[test]
    fn assign_modes() {
        let mut dst = Env::new();
        let a = dst.add(Kind::Instrument, 3, 0.0, 0.0);
        dst.obj_mut(a).unwrap().name = "Synth".into();
        dst.obj_mut(a).unwrap().set("ch", 3);
        let mut src = Env::new();
        let b = src.add(Kind::Instrument, 3, 0.0, 0.0);
        src.obj_mut(b).unwrap().name = "Synth".into();
        src.obj_mut(b).unwrap().set("ch", 3);
        src.obj_mut(b).unwrap().port = "Port B".into();
        let c = src.add(Kind::Instrument, 3, 0.0, 0.0);
        src.obj_mut(c).unwrap().name = "Synth".into();
        src.obj_mut(c).unwrap().set("ch", 3);
        // identical: the port differs on the same id, the next one matches
        src.obj_mut(c).unwrap().port = "*".into();
        assert!(assign(&dst, &src, Assign::Identical).contains(&(a, c)));
        // icon/name: icons must match
        src.obj_mut(b).unwrap().icon = 5;
        assert!(assign(&dst, &src, Assign::IconName).contains(&(a, c)));
        src.obj_mut(c).unwrap().icon = 5;
        assert!(!assign(&dst, &src, Assign::IconName).iter().any(|x| x.0 == a));
        // port/channel: no "*" with ch 3 → Port Off with ch 3 → any ch 3
        src.obj_mut(c).unwrap().port = "Port C".into();
        assert!(assign(&dst, &src, Assign::PortChannel).contains(&(a, b)));
        src.obj_mut(c).unwrap().port = String::new();
        assert!(assign(&dst, &src, Assign::PortChannel).contains(&(a, c)));
    }

    #[test]
    fn strips_default_audio_and_one_master() {
        let mut e = Env::new();
        let s1 = e.add(Kind::ChannelStrip, 4, 0.0, 0.0);
        let s2 = e.add(Kind::ChannelStrip, 4, 0.0, 0.0);
        assert_eq!(e.obj(s1).unwrap().p("type"), 0);
        assert!(set_strip_type(&mut e, s1, MASTER));
        assert!(!set_strip_type(&mut e, s2, MASTER));
        assert_eq!(e.obj(s2).unwrap().p("type"), 0);
        assert!(set_strip_type(&mut e, s1, MASTER));
    }

    #[test]
    fn alias_shares_name_and_size() {
        let mut e = Env::new();
        let f = e.add(Kind::Fader, 2, 0.0, 0.0);
        e.obj_mut(f).unwrap().name = "Cutoff".into();
        e.obj_mut(f).unwrap().w = 77.0;
        let a = e.add(Kind::Alias, 2, 0.0, 0.0);
        e.obj_mut(a).unwrap().set("ref", f as i32);
        e.obj_mut(a).unwrap().name = "Mine".into();
        let s = alias_shown(&e, e.obj(a).unwrap());
        assert_eq!((s.name.as_str(), s.w), ("Cutoff", 77.0));
        e.obj_mut(a).unwrap().set("sname", 0);
        e.obj_mut(a).unwrap().set("ssize", 0);
        let s = alias_shown(&e, e.obj(a).unwrap());
        assert_eq!(s.name, "Mine");
        assert_ne!(s.w, 77.0);
    }

    #[test]
    fn bank_message_choices_and_order() {
        let mut e = Env::new();
        let m = e.add(Kind::MultiInstrument, 3, 0.0, 0.0);
        let o = e.obj_mut(m).unwrap();
        assert_eq!(bank_events(o, 2, 0), vec![Ev::new(0xB0, 0, 32, 2)]);
        o.set("bankmsg", 1);
        assert_eq!(bank_events(o, 2, 0), vec![Ev::new(0xB0, 0, 0, 2)]);
        o.set("bankmsg", 2);
        assert_eq!(bank_events(o, 2, 1), vec![Ev::new(0xB0, 1, 0, 2), Ev::new(0xB0, 1, 32, 0)]);
        o.texts.insert("banks".into(), "2(b)\tB0\t32\t9\n2(a)\tB0\t0\t1\n3\tB0\t0\t7".into());
        assert_eq!(bank_events(o, 2, 0), vec![Ev::new(0xB0, 0, 0, 1), Ev::new(0xB0, 0, 32, 9)]);
    }

    #[test]
    fn group_moves() {
        let f = [(0, 127, 40), (0, 127, 80), (0, 127, 20)];
        assert_eq!(group_move(&f, 0, 60, false, false), vec![60, 120, 30]);
        assert_eq!(group_move(&f, 0, 60, true, false), vec![60, 100, 40]);
        assert_eq!(group_move(&f, 0, 60, true, true), vec![60, 60, 60]);
        assert_eq!(group_move(&f, 1, 127, true, false), vec![87, 127, 67]);
    }

    #[test]
    fn multi_instrument_names_in_the_track_list() {
        let mut e = Env::new();
        let m = e.add(Kind::MultiInstrument, 3, 0.0, 0.0);
        let o = e.obj_mut(m).unwrap();
        o.name = "Rack".into();
        o.texts.insert("short".into(), "Rk".into());
        assert_eq!(o.track_list_name(3), "Rack 3");
        o.set("s3.prog_on", 1);
        o.set("s3.prog", 4);
        o.texts.insert("progs0".into(), (0..128).map(|k| format!("P{k}")).collect::<Vec<_>>().join("\n"));
        assert_eq!(o.track_list_name(3), "Rk 3 P4");
        // channel 10 names its programs as GM drum kits (unless the box is off)
        o.set("s10.prog_on", 1);
        o.set("s10.prog", 25);
        assert_eq!(o.track_list_name(10), "Rk 10 TR-808 Kit");
        assert_eq!(o.sub_program_name(10, 0, 3), "Standard Kit");
        assert_eq!(o.sub_program_name(9, 0, 3), "P3");
        o.set("gmdrums", 0);
        assert_eq!(o.sub_program_name(10, 0, 25), "P25");
    }

    #[test]
    fn staff_style_choices() {
        assert_eq!(staff_style_of_choice(0), None);
        assert_eq!(staff_style_of_choice(2), Some("Bass"));
        assert_eq!(staff_style_of_track("Drums"), Some("# Drums"));
        assert_eq!(staff_style_of_track("Auto"), None);
        let o = Obj::new(1, Kind::Instrument, 3, 0.0, 0.0);
        assert_eq!(o.p("staff"), 0, "Auto is the default");
    }
}
