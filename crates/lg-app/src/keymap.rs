//! Logic Pro's key commands (U.S. preset, data/keys.txt from the research's key-commands.txt):
//! a key press runs the command Logic binds to it in the focused area (the Piano Roll, the
//! Mixer or the tracks), then the window-wide groups. Commands Studio has are run by their
//! Logic names (App::key_command); the others do nothing yet, as unassigned keys do.
//!
//! On Linux and Windows ⌘ is Ctrl, ⌥ is Alt, ⇧ is Shift, and Logic's ⌃ is Ctrl too, so a
//! Logic key that needs ⌃ and ⌘ together, or one that differs from another only by ⌃ vs ⌘,
//! would land on the same Linux keys. THE SUBSTITUTION RULE (the user, 2026-11-17: "for cmd and
//! control together just sub for some double modifier key so ctrl and alt"), applied by
//! `resolve` to every key set (the U.S. defaults and the Key Commands window's sets alike):
//! - keys without ⌃ keep the plain mapping (⌘→Ctrl, ⌥→Alt, ⇧→Shift);
//! - a ⌃ key takes the first free press of: Ctrl+[Alt]+[Shift] as written (only when it has no
//!   ⌘: ⌃ alone is Ctrl), then Ctrl+Alt+[Shift] (⌃ becomes the Ctrl+Alt double modifier), then
//!   Ctrl+Alt+Shift. "Free" = no other key in the same group, or in a group active at the same
//!   time, already presses it (window/editor groups may share a key with the window-wide groups:
//!   the focused one wins, as Logic's own U.S. set does). ⌘ keys keep their Ctrl press over ⌃
//!   ones (the more common command: ⌘` Cycle Through Windows over ⌃` Scroll in Play), and
//!   commands Studio runs choose before ones it doesn't yet;
//! - a key with no free press left (97 of Logic's ⌃ keys in the U.S. set: Studio has only Ctrl,
//!   Alt and Shift to press, Super never reaches the app) takes THE LEAD KEY (the user,
//!   2026-11-17): press Ctrl+Space ("Control Key (Lead)", assignable in the Key Commands
//!   window), release, then the key with the modifiers it has besides ⌃ (⌃⌥⌘X: Ctrl+Space,
//!   Ctrl+Alt+X); a hint shows while the lead key waits (leadkey.rs). Lead presses have their
//!   own namespace (taken there: + Alt, then + Alt + Shift, as above);
//! Shown text (menus, Key Commands window, help tags) shows the substituted Linux keys
//! (`display_keys`, `display_for`). Pointer gestures with Control-Command use the same rule
//! (`pointer_press`). The Tool Menu's letters apply only while the T menu is open.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use egui::{Key, Modifiers};

#[derive(Clone, Debug)]
pub struct Binding {
    pub area: String,
    pub command: String,
    pub key: Key,
    /// Ctrl is held for it on Linux (Logic's ⌘, or a ⌃ by the substitution rule).
    pub cmd: bool,
    pub alt: bool,
    pub shift: bool,
    /// Logic binds it with ⌃ (Control).
    pub ctrl: bool,
    /// The Logic key spec it came from ("⌃⌘F").
    pub spec: String,
    /// Pressed after the lead key (Ctrl+Space, then this press): a key with no free press.
    pub lead: bool,
}

impl Binding {
    /// A press of `key` with `p` runs it (by key label: a symbol's own Shift doesn't count).
    pub fn presses(&self, key: Key, p: Press) -> bool {
        self.key == key && self.cmd == p.ctrl && self.alt == p.alt && (self.shift == p.shift || shift_free(key))
    }
}

/// Symbols that need Shift on some layouts and not on others ("+" is Shift+= on a U.S. keyboard,
/// Shift+4 on a Turkish one, a key of its own on a German one): bound and matched by their label,
/// whether Shift was held or not (issue 5).
pub fn shift_free(key: Key) -> bool {
    matches!(key, Key::Plus | Key::Colon | Key::Pipe | Key::Questionmark | Key::Exclamationmark | Key::OpenCurlyBracket | Key::CloseCurlyBracket)
}

/// Some key command (in any area, or the interface size's Ctrl and "+") is on this press.
pub fn is_bound(key: Key, m: Modifiers) -> bool {
    let p = Press::of(m);
    (key == Key::Plus && p.ctrl && !p.alt) || bindings().iter().any(|b| b.presses(key, p))
}

/// Studio's lead key command: pressed and released, the next press is a lead binding's.
pub const LEAD: &str = "Control Key (Lead)";

/// A Linux key press's modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Press {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Press {
    pub fn of(m: Modifiers) -> Press {
        Press { ctrl: m.command || m.ctrl, alt: m.alt, shift: m.shift }
    }

    /// "Ctrl+Alt+" (empty for none).
    pub fn prefix(self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("Ctrl+");
        }
        if self.alt {
            s.push_str("Alt+");
        }
        if self.shift {
            s.push_str("Shift+");
        }
        s
    }
}

/// The presses a Logic modifier set may take, in the rule's order (see the file's doc).
pub fn candidates(cmd: bool, ctrl: bool, alt: bool, shift: bool) -> Vec<Press> {
    let straight = Press { ctrl: cmd || ctrl, alt, shift };
    if !ctrl {
        return vec![straight];
    }
    let mut v = Vec::new();
    if !cmd {
        v.push(straight);
    }
    for p in [Press { ctrl: true, alt: true, shift }, Press { ctrl: true, alt: true, shift: true }] {
        if !v.contains(&p) {
            v.push(p);
        }
    }
    v
}

/// The press for a pointer gesture's Logic modifiers ("Control-Command", "Control-Option-Command")
/// in a place where `taken` (Logic modifier names of that place's other gestures) are in use:
/// the same rule as the keys. Control-Option is Logic's Zoom tool in every editor, so there a
/// Control-Command drag is Ctrl+Alt+Shift.
pub fn pointer_press(logic: &str, taken: &[&str]) -> Press {
    let parse = |s: &str| (s.contains("Command"), s.contains("Control"), s.contains("Option"), s.contains("Shift"));
    let used: Vec<Press> = taken.iter().map(|t| {
        let (c, k, a, s) = parse(t);
        candidates(c, k, a, s)[0]
    }).collect();
    let (c, k, a, s) = parse(logic);
    let all = candidates(c, k, a, s);
    all.iter().copied().find(|p| !used.contains(p)).unwrap_or(*all.last().unwrap())
}

/// The modifiers held are exactly `p`.
pub fn held(m: Modifiers, p: Press) -> bool {
    Press::of(m) == p
}

/// Logic's window-wide groups: one of them may not share a press with another active at the
/// same time. (The others belong to one window or editor, whose own keys win while it's focused.)
const GENERAL: &[&str] = &["Global Commands", "Various Windows", "Various Editors", "Main Window Tracks and Various Editors", "Views Showing Time Ruler", "Views Showing Automation", "Windows Showing Audio Files", "Main Window Tracks"];

const FOCUSES: &[Focus] = &[Focus::Tracks, Focus::PianoRoll, Focus::Mixer, Focus::Browser, Focus::Score, Focus::StepSeq, Focus::StepEditor, Focus::EventList];

/// Two groups' keys must differ: the same group, or two window-wide groups active together.
pub fn shares(a: &str, b: &str) -> bool {
    a == b || (GENERAL.contains(&a) && GENERAL.contains(&b) && FOCUSES.iter().any(|f| areas(*f).contains(&a) && areas(*f).contains(&b)))
}

/// macOS's own window keys that Logic's Window menu shows (⌘` Cycle Through Windows): always
/// bound, as on the Mac, unless the set already uses that spec.
const SYSTEM: &[(&str, &str, &str)] = &[
    ("Global Commands", "Cycle Through Windows", "⌘`"),
    ("Global Commands", "Cycle Through Windows (counter-clockwise)", "⇧⌘`"),
    // (Bramble: the interface size, on presses Logic leaves free; Ctrl and the "+" key itself, on
    // any keyboard layout, also makes it larger: uiscale.rs)
    ("Global Commands", "Increase Interface Size", "⇧⌘="),
    ("Global Commands", "Decrease Interface Size", "⇧⌘-"),
    ("Global Commands", "Default Interface Size", "⇧⌘0"),
];

/// Logic's keypad keys that have a main-keyboard twin on the same character (keypad 1–9 Go to
/// Marker Number, keypad . Pause, keypad / Toggle Replace; the main row's 1–9 recall
/// Screensets, . is Forward, / Go to Position). A PC keyboard's keypad sends the same key as
/// the main row, so one press ran whichever command came first: the main row's command keeps
/// the press and these move to the lead key (issue 5).
fn keypad_twin(command: &str) -> bool {
    matches!(command, "Pause" | "Toggle Replace") || command.strip_prefix("Go to Marker Number ").is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
}

/// A command Studio runs (so it picks its substitute key before the ones it doesn't yet).
fn studio_runs(c: &str) -> bool {
    crate::menus::handled(c) || crate::menus::IMPLEMENTED.contains(&c) || crate::audioedit::COMMANDS.contains(&c) || crate::recording::COMMANDS.contains(&c) || crate::takes::COMMANDS.contains(&c)
}

/// The Linux key press of each (area, command, Logic spec) of a key set, by the substitution
/// rule; None: a key Studio can't press (keypad-only) or a ⌃ key with no free press left.
pub fn resolve(entries: &[(&str, &str, &str)]) -> Vec<Option<(Key, Press)>> {
    resolve_lead(entries).into_iter().map(|r| r.filter(|r| !r.2).map(|r| (r.0, r.1))).collect()
}

/// `resolve`, with the keys left without a press given one after the lead key (true).
pub fn resolve_lead(entries: &[(&str, &str, &str)]) -> Vec<Option<(Key, Press, bool)>> {
    let parsed: Vec<_> = entries.iter().map(|e| parse_logic(e.2)).collect();
    let mut out: Vec<Option<(Key, Press, bool)>> = vec![None; entries.len()];
    // (key, press) → the groups using it
    let mut used: HashMap<(Key, Press), Vec<(&str, &str)>> = HashMap::new();
    // the order: commands Studio runs first, their keys without ⌃ before their ⌃ ones (fewest
    // modifiers first); then the same for commands Studio doesn't run yet (a key that does
    // nothing yet never takes a press from one that works). Logic's own keys may share a
    // press with the same spec (Logic's U.S. set does: the keypad's . and the main .); a
    // substitute never shares.
    let mut order: Vec<usize> = (0..entries.len()).filter(|&i| parsed[i].is_some()).collect();
    order.sort_by_key(|&i| {
        let (_, cmd, alt, shift, ctrl) = parsed[i].unwrap();
        (keypad_twin(entries[i].1), !studio_runs(entries[i].1), ctrl, cmd, alt, shift, i)
    });
    for &i in &order {
        let (key, cmd, alt, shift, ctrl) = parsed[i].unwrap();
        let (area, spec) = (entries[i].0, entries[i].2);
        let twin = keypad_twin(entries[i].1);
        let free = |p: &Press| used.get(&(key, *p)).is_none_or(|g| g.iter().all(|(a, s)| !shares(a, area) || (!ctrl && !twin && *s == spec)));
        if let Some(p) = candidates(cmd, ctrl, alt, shift).into_iter().find(free) {
            out[i] = Some((key, p, false));
            used.entry((key, p)).or_default().push((area, spec));
        }
    }
    // the lead key's own presses, for the keys left over (in the same order)
    let mut lead: HashMap<(Key, Press), Vec<&str>> = HashMap::new();
    for &i in &order {
        if out[i].is_some() || entries[i].1 == LEAD {
            continue;
        }
        let (key, cmd, alt, shift, _) = parsed[i].unwrap();
        let area = entries[i].0;
        let straight = Press { ctrl: cmd, alt, shift };
        let mut cands = vec![straight];
        for p in [Press { alt: true, ..straight }, Press { alt: true, shift: true, ..straight }] {
            if !cands.contains(&p) {
                cands.push(p);
            }
        }
        if let Some(p) = cands.into_iter().find(|p| lead.get(&(key, *p)).is_none_or(|g| g.iter().all(|a| !shares(a, area)))) {
            out[i] = Some((key, p, true));
            lead.entry((key, p)).or_default().push(area);
        }
    }
    out
}

fn key_of(c: char) -> Option<Key> {
    Some(match c {
        'A'..='Z' => Key::from_name(&c.to_string())?,
        '0' => Key::Num0,
        '1' => Key::Num1,
        '2' => Key::Num2,
        '3' => Key::Num3,
        '4' => Key::Num4,
        '5' => Key::Num5,
        '6' => Key::Num6,
        '7' => Key::Num7,
        '8' => Key::Num8,
        '9' => Key::Num9,
        ',' => Key::Comma,
        '.' => Key::Period,
        '/' => Key::Slash,
        ';' => Key::Semicolon,
        '=' => Key::Equals,
        '-' => Key::Minus,
        // (keys a non-U.S. keyboard has on their own: Learn by Key Label takes them)
        '+' => Key::Plus,
        ':' => Key::Colon,
        '|' => Key::Pipe,
        '?' => Key::Questionmark,
        '!' => Key::Exclamationmark,
        '{' => Key::OpenCurlyBracket,
        '}' => Key::CloseCurlyBracket,
        '[' => Key::OpenBracket,
        ']' => Key::CloseBracket,
        '\\' => Key::Backslash,
        '`' => Key::Backtick,
        '\'' => Key::Quote,
        '˽' => Key::Space,
        '↩' => Key::Enter,
        '⌫' => Key::Backspace,
        '⌦' => Key::Delete,
        '←' => Key::ArrowLeft,
        '→' => Key::ArrowRight,
        '↑' => Key::ArrowUp,
        '↓' => Key::ArrowDown,
        '⇥' => Key::Tab,
        '⤒' => Key::Home,
        '⤓' => Key::End,
        '⇞' => Key::PageUp,
        '⇟' => Key::PageDown,
        _ => return None,
    })
}

/// A key spec as Logic writes it ("⌥⇧K", "⌘←", "˽"): the key and its modifiers (⌃ counts as
/// Ctrl, as ⌘ does). None: a key Studio can't press (keypad-only keys such as ⌅, or none).
pub fn parse_spec(spec: &str) -> Option<(Key, bool, bool, bool, bool)> {
    let (key, cmd, alt, shift, ctrl) = parse_logic(spec)?;
    Some((key, cmd || ctrl, alt, shift, ctrl))
}

/// A key spec's key and Logic modifiers as written: (key, ⌘, ⌥, ⇧, ⌃).
pub fn parse_logic(spec: &str) -> Option<(Key, bool, bool, bool, bool)> {
    let rest: String = spec.chars().filter(|c| !"⌘⌥⇧⌃".contains(*c)).collect();
    let mut chars = rest.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return None };
    let key = key_of(c)?;
    Some((key, spec.contains('⌘'), spec.contains('⌥'), spec.contains('⇧'), spec.contains('⌃')))
}

/// The Linux keys a Logic spec of a command stand for in the key set in use, as shown ("" when
/// that ⌃ key has no Linux key): what the menus and the Key Commands window show.
pub fn display_for(command: &str, spec: &str) -> String {
    let lead = || lead_bindings().iter().find(|b| b.command == command && b.spec == spec);
    if !spec.contains('⌃') {
        // (a key whose press a ⌃ key took: after the lead key)
        return match lead() {
            Some(b) => lead_shown(shown_press(Press { ctrl: b.cmd, alt: b.alt, shift: b.shift }, spec)),
            None => display_keys(spec),
        };
    }
    match bindings().iter().find(|b| b.command == command && b.spec == spec).or_else(lead) {
        Some(b) if b.lead => lead_shown(shown_press(Press { ctrl: b.cmd, alt: b.alt, shift: b.shift }, spec)),
        Some(b) => shown_press(Press { ctrl: b.cmd, alt: b.alt, shift: b.shift }, spec),
        // (not pressable in the set in use: the U.S. defaults' substitute, or none)
        None => display_keys(spec),
    }
}

/// "Ctrl+Space, Ctrl+Alt+X": a lead binding's press after the lead key in use.
fn lead_shown(press: String) -> String {
    match lead_key() {
        Some((k, p)) => format!("{}{}, {press}", p.prefix(), shown_key(k)),
        None => String::new(),
    }
}

fn shown_key(k: Key) -> String {
    match k {
        Key::Space => "Space".into(),
        Key::Enter => "Enter".into(),
        Key::Tab => "Tab".into(),
        Key::Backspace => "Backspace".into(),
        Key::Delete => "Delete".into(),
        k => spec_of(k, Modifiers::NONE).map(|s| display_keys(&s)).unwrap_or_else(|| k.name().to_string()),
    }
}

/// The lead key's press in the set in use (None: the Key Commands window left it unassigned).
pub fn lead_key() -> Option<(Key, Press)> {
    bindings().iter().find(|b| b.command == LEAD).map(|b| (b.key, Press { ctrl: b.cmd, alt: b.alt, shift: b.shift }))
}

/// A key spec's press in the U.S. defaults, when every command bound to it there gets the
/// same one (true: after the lead key): Some(None) when it has no Linux key.
fn defaults_spec(spec: &str) -> Option<Option<(Press, bool)>> {
    static T: OnceLock<HashMap<String, Option<Option<(Press, bool)>>>> = OnceLock::new();
    let t = T.get_or_init(|| {
        let entries: Vec<(String, String, String)> = default_entries();
        let refs: Vec<(&str, &str, &str)> = entries.iter().map(|e| (e.0.as_str(), e.1.as_str(), e.2.as_str())).collect();
        let res = resolve_lead(&refs);
        let mut m: HashMap<String, Option<Option<(Press, bool)>>> = HashMap::new();
        for (e, r) in entries.iter().zip(res) {
            if !e.2.contains('⌃') {
                continue;
            }
            let p = r.map(|r| (r.1, r.2));
            m.entry(e.2.clone()).and_modify(|x| if *x != Some(p) { *x = None }).or_insert(Some(p));
        }
        m
    });
    t.get(spec).copied().flatten()
}

/// The Linux press a spec stands for (a ⌃ spec: the U.S. set's substitute; None: not pressable).
pub fn press_of(spec: &str) -> Option<(Key, Press)> {
    let (key, cmd, alt, shift, ctrl) = parse_logic(spec)?;
    if !ctrl {
        return Some((key, Press { ctrl: cmd, alt, shift }));
    }
    match defaults_spec(spec) {
        // (a lead press is not this press: it follows the lead key)
        Some(p) => p.filter(|p| !p.1).map(|p| (key, p.0)),
        None => Some((key, candidates(cmd, ctrl, alt, shift)[0])),
    }
}

fn shown_press(p: Press, spec: &str) -> String {
    let k: String = spec.chars().filter(|c| !"⌘⌥⇧⌃".contains(*c)).collect();
    let name = match k.as_str() {
        "⌫" => "Backspace".to_string(),
        "⌦" => "Delete".into(),
        "↩" => "Enter".into(),
        "˽" => "Space".into(),
        "⇥" => "Tab".into(),
        _ => k,
    };
    format!("{}{name}", p.prefix())
}

/// How Studio shows a Logic key spec or a line of help text on Linux (the same style as the
/// suite's other apps: "Ctrl+Alt+Shift+K"): ⌘ and ⌃ are the one Ctrl key, ⌥ is Alt, Shift stays.
/// Modifier glyph runs become "Ctrl+Alt+Shift+" in that order (the key's own name follows:
/// ⌫ Backspace, ⌦ Delete, ↩ Enter, ˽ Space, ⇥ Tab), and the words "Command-click",
/// "Option-drag", "Control-click" … become "Ctrl-click", "Alt-drag". Display only: the specs
/// themselves (what Key Commands stores and matches) stay Logic's glyphs.
pub fn display_keys(s: &str) -> String {
    let is_mod = |c: char| "⌘⌥⇧⌃".contains(c);
    let key_name = |c: char| match c {
        '⌫' => Some("Backspace"),
        '⌦' => Some("Delete"),
        '↩' => Some("Enter"),
        '˽' => Some("Space"),
        '⇥' => Some("Tab"),
        _ => None,
    };
    let mut out = String::with_capacity(s.len() + 8);
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if is_mod(c) {
            let mut j = i;
            while j < chars.len() && is_mod(chars[j]) {
                j += 1;
            }
            let run: String = chars[i..j].iter().collect();
            if run.contains('⌃') && j < chars.len() && !chars[j].is_whitespace() {
                // a ⌃ key: its substitute by the rule (the U.S. set's), or nothing when it has
                // no Linux key
                let spec: String = run.chars().chain(std::iter::once(chars[j])).collect();
                let p = match defaults_spec(&spec) {
                    Some(Some(p)) => Some(p),
                    Some(None) => None,
                    None => Some((candidates(run.contains('⌘'), true, run.contains('⌥'), run.contains('⇧'))[0], false)),
                };
                match p {
                    Some((p, true)) => out.push_str(&lead_shown(shown_press(p, &spec))),
                    Some((p, false)) => out.push_str(&shown_press(p, &spec)),
                    None => {}
                }
                i = j + 1;
                continue;
            }
            if run.contains('⌘') || run.contains('⌃') {
                out.push_str("Ctrl+");
            }
            if run.contains('⌥') {
                out.push_str("Alt+");
            }
            if run.contains('⇧') {
                out.push_str("Shift+");
            }
            if let Some(n) = chars.get(j).and_then(|&k| key_name(k)) {
                out.push_str(n);
                j += 1;
            } else if j >= chars.len() || chars[j].is_whitespace() {
                // a bare modifier ("⌥"): no trailing plus
                out.pop();
            }
            i = j;
        } else if i == 0 && chars.len() == 1 && key_name(c).is_some() {
            out.push_str(key_name(c).unwrap());
            i += 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    for (from, to) in [
        // (pointer gestures in the editors, by the substitution rule: pointer_press)
        ("Control-Option-Command-", "Ctrl-Alt-Shift-"),
        ("Control-Command-", "Ctrl-Alt-Shift-"),
        ("Command-", "Ctrl-"),
        ("Option-", "Alt-"),
        ("Control-", "Ctrl-"),
        ("Hold Option", "Hold Alt"),
        ("Hold Command", "Hold Ctrl"),
        ("(Option:", "(Alt:"),
        ("Shift, Option and Ctrl", "Shift, Alt and Ctrl"),
    ] {
        if out.contains(from) {
            out = out.replace(from, to);
        }
    }
    out
}

/// The spec Logic shows for a key press (⌃⌥⇧⌘ order, as its Key Commands window).
pub fn spec_of(key: Key, m: Modifiers) -> Option<String> {
    let c = match key {
        Key::Num0 => '0',
        Key::Num1 => '1',
        Key::Num2 => '2',
        Key::Num3 => '3',
        Key::Num4 => '4',
        Key::Num5 => '5',
        Key::Num6 => '6',
        Key::Num7 => '7',
        Key::Num8 => '8',
        Key::Num9 => '9',
        Key::Comma => ',',
        Key::Period => '.',
        Key::Slash => '/',
        Key::Semicolon => ';',
        Key::Equals => '=',
        Key::Minus => '-',
        Key::Plus => '+',
        Key::Colon => ':',
        Key::Pipe => '|',
        Key::Questionmark => '?',
        Key::Exclamationmark => '!',
        Key::OpenCurlyBracket => '{',
        Key::CloseCurlyBracket => '}',
        Key::OpenBracket => '[',
        Key::CloseBracket => ']',
        Key::Backslash => '\\',
        Key::Backtick => '`',
        Key::Quote => '\'',
        Key::Space => '˽',
        Key::Enter => '↩',
        Key::Backspace => '⌫',
        Key::Delete => '⌦',
        Key::ArrowLeft => '←',
        Key::ArrowRight => '→',
        Key::ArrowUp => '↑',
        Key::ArrowDown => '↓',
        Key::Tab => '⇥',
        Key::Home => '⤒',
        Key::End => '⤓',
        Key::PageUp => '⇞',
        Key::PageDown => '⇟',
        k => {
            let n = k.name();
            let mut it = n.chars();
            match (it.next(), it.next()) {
                (Some(c), None) if c.is_ascii_alphabetic() => c.to_ascii_uppercase(),
                _ => return None,
            }
        }
    };
    let mut s = String::new();
    // (Ctrl is ⌘ here: Linux and Windows have no separate Command key)
    if m.alt {
        s.push('⌥');
    }
    if m.shift && !shift_free(key) {
        s.push('⇧');
    }
    if m.command || m.ctrl || m.mac_cmd {
        s.push('⌘');
    }
    s.push(c);
    Some(s)
}

/// Every Logic key command, assigned or not (data/commands.txt): (area, command, U.S. key).
pub fn all_commands() -> &'static [(String, String, String)] {
    static C: OnceLock<Vec<(String, String, String)>> = OnceLock::new();
    C.get_or_init(|| {
        include_str!("../data/commands.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with("None\t"))
            .filter_map(|l| {
                let mut it = l.split('\t');
                Some((it.next()?.to_string(), it.next()?.to_string(), it.next().unwrap_or("").trim().to_string()))
            })
            .collect()
    })
}

/// The bindings a set of (area, command, key spec) makes: specs Studio can't press are left out.
/// The Linux keys of each come from the substitution rule over the whole set (`resolve`).
pub fn bindings_of<'a>(assigned: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>) -> Vec<Binding> {
    let mut entries: Vec<(&str, &str, &str)> = assigned.into_iter().collect();
    for s in SYSTEM {
        if !entries.iter().any(|e| e.2 == s.2) {
            entries.push(*s);
        }
    }
    let mut out = Vec::new();
    for ((area, command, spec), r) in entries.iter().zip(resolve_lead(&entries)) {
        let Some((key, p, lead)) = r else { continue };
        out.push(Binding { area: area.to_string(), command: command.to_string(), key, cmd: p.ctrl, alt: p.alt, shift: p.shift, ctrl: spec.contains('⌃'), spec: spec.to_string(), lead });
    }
    out
}

fn default_entries() -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for line in include_str!("../data/keys.txt").lines() {
        if line.starts_with('#') {
            continue;
        }
        let mut it = line.split('\t');
        let (Some(area), Some(command), Some(spec)) = (it.next(), it.next(), it.next()) else { continue };
        out.push((area.to_string(), command.to_string(), spec.to_string()));
    }
    for s in SYSTEM {
        if !out.iter().any(|e| e.2 == s.2) {
            out.push((s.0.into(), s.1.into(), s.2.into()));
        }
    }
    out
}

fn parse() -> Vec<Binding> {
    let e = default_entries();
    bindings_of(e.iter().map(|e| (e.0.as_str(), e.1.as_str(), e.2.as_str())))
}

/// A set split into its direct presses and its lead presses.
fn split(b: Vec<Binding>) -> (&'static [Binding], &'static [Binding]) {
    let (lead, direct): (Vec<Binding>, Vec<Binding>) = b.into_iter().partition(|b| b.lead);
    (Box::leak(direct.into_boxed_slice()), Box::leak(lead.into_boxed_slice()))
}

fn default_split() -> (&'static [Binding], &'static [Binding]) {
    static B: OnceLock<(&'static [Binding], &'static [Binding])> = OnceLock::new();
    *B.get_or_init(|| split(parse()))
}

/// Logic's U.S. preset, as shipped (its direct presses; `default_leads`: the lead key's).
pub fn defaults() -> &'static [Binding] {
    default_split().0
}

pub fn default_leads() -> &'static [Binding] {
    default_split().1
}

/// The key command set in use (the Key Commands window edits it): the U.S. defaults until a set
/// is loaded or edited.
static CURRENT: RwLock<Option<(&'static [Binding], &'static [Binding])>> = RwLock::new(None);

/// The set in use's direct presses (what every key press is matched against).
pub fn bindings() -> &'static [Binding] {
    CURRENT.read().ok().and_then(|c| *c).map(|c| c.0).unwrap_or_else(defaults)
}

/// The set in use's presses that follow the lead key.
pub fn lead_bindings() -> &'static [Binding] {
    CURRENT.read().ok().and_then(|c| *c).map(|c| c.1).unwrap_or_else(default_leads)
}

/// Makes `b` the set every key press reads. (Each set lives for the rest of the run: sets change
/// only when the Key Commands window edits or loads one.)
pub fn set_bindings(b: Vec<Binding>) {
    let s = split(b);
    if let Ok(mut c) = CURRENT.write() {
        *c = Some(s);
    }
}

/// Which areas' bindings apply, most specific first.
pub fn areas(focus: Focus) -> &'static [&'static str] {
    match focus {
        Focus::PianoRoll => &["Piano Roll", "Various Editors", "Main Window Tracks and Various Editors", "Views Showing Time Ruler", "Views Showing Automation", "Various Windows", "Global Commands"],
        Focus::Mixer => &["Mixer", "Various Windows", "Global Commands"],
        Focus::Browser => &["Browser", "Various Windows", "Global Commands"],
        Focus::Score => &["Score Editor", "Various Editors", "Main Window Tracks and Various Editors", "Views Showing Time Ruler", "Various Windows", "Global Commands"],
        Focus::StepSeq => &["Step Sequencer", "Various Windows", "Global Commands"],
        Focus::StepEditor => &["Step Editor", "Various Editors", "Main Window Tracks and Various Editors", "Views Showing Time Ruler", "Various Windows", "Global Commands"],
        Focus::EventList => &["Event Editor", "Various Editors", "Main Window Tracks and Various Editors", "Various Windows", "Global Commands"],
        Focus::Tracks => &["Main Window Tracks", "Main Window Tracks and Various Editors", "Views Showing Time Ruler", "Views Showing Automation", "Windows Showing Audio Files", "Various Windows", "Global Commands"],
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    Tracks,
    PianoRoll,
    Mixer,
    /// The pointer over the Browser: its own keys (↩ New Track with Selected Item…) first.
    Browser,
    /// The Score, the Step Sequencer, the Step Editor window and the Event List (List Editors).
    Score,
    StepSeq,
    StepEditor,
    EventList,
}

/// The Tool Menu's letter for a tool (T, then the letter).
pub fn tool_for(key: Key, shift: bool) -> Option<&'static str> {
    bindings().iter().find(|b| b.area == "Tool Menu" && b.key == key && (b.shift == shift || shift_free(key)) && !b.cmd && !b.alt).map(|b| b.command.as_str())
}

/// The commands bound to a press after the lead key, in the order they should be tried.
pub fn lead_commands_for(key: Key, m: Modifiers, focus: Focus) -> Vec<&'static str> {
    let p = Press::of(m);
    let mut out = Vec::new();
    for area in areas(focus) {
        for b in lead_bindings().iter().filter(|b| b.area == *area) {
            if b.presses(key, p) {
                out.push(b.command.as_str());
            }
        }
    }
    out
}

/// The window-wide groups an editor's tool keys win over (issue 5): the Piano Roll's P is the
/// Pencil there, not Show/Hide Piano Roll; its own groups (Q Quantize, A Show/Hide Automation)
/// still come first.
const OUTRANKED_BY_TOOLS: &[&str] = &["Various Windows", "Global Commands"];

/// The tools an editor with key focus picks by their Tool Menu letter alone, without T first
/// (issue 5: P Pencil, E Eraser, M Mute, R Marquee, S Solo… in the Piano Roll, as its Tool menu
/// shows them). T itself stays Show Tool Menu (T T: the Pointer).
pub fn editor_tools(focus: Focus) -> Vec<&'static str> {
    match focus {
        Focus::PianoRoll => crate::edit::Tool::PIANO_ROLL.iter().map(|t| t.name()).filter(|n| *n != "Pointer Tool").collect(),
        Focus::Score => crate::scoreattr::COMMANDS.iter().filter_map(|c| c.strip_prefix("Set ")).filter(|n| n.ends_with(" Tool") && *n != "Pointer Tool").collect(),
        _ => Vec::new(),
    }
}

/// The tool an editor's key picks (its Tool Menu letter, no Ctrl or Alt), if it has one.
pub fn editor_tool_for(key: Key, m: Modifiers, focus: Focus) -> Option<&'static str> {
    let p = Press::of(m);
    if p.ctrl || p.alt {
        return None;
    }
    let t = tool_for(key, p.shift)?;
    editor_tools(focus).contains(&t).then_some(t)
}

/// A Tool Menu command ("Pencil Tool"), as `commands_for` gives it for an editor's tool key.
pub fn is_tool(command: &str) -> bool {
    bindings().iter().any(|b| b.area == "Tool Menu" && b.command == command)
}

/// The commands bound to a key press, in the order they should be tried.
pub fn commands_for(key: Key, m: Modifiers, focus: Focus) -> Vec<&'static str> {
    // (each binding has its own Linux press: exact matches, most specific group first)
    let p = Press::of(m);
    let mut out = Vec::new();
    let mut tool = editor_tool_for(key, m, focus);
    for area in areas(focus) {
        if OUTRANKED_BY_TOOLS.contains(area)
            && let Some(t) = tool.take()
        {
            out.push(t);
        }
        for b in bindings().iter().filter(|b| b.area == *area) {
            if b.presses(key, p) {
                out.push(b.command.as_str());
            }
        }
    }
    out.extend(tool);
    // (an editor or the Mixer in the main window: the main window's own Show/Hide keys still
    // work when that area doesn't use the press, as the toolbar's buttons say: E closes the
    // Editors from the Piano Roll; issue 5)
    if out.is_empty() && focus != Focus::Tracks {
        out.extend(main_window_toggles(key, p));
    }
    out
}

/// The main window's Show/Hide commands (its "Main Window Tracks" group) bound to a press.
fn main_window_toggles(key: Key, p: Press) -> impl Iterator<Item = &'static str> {
    bindings().iter().filter(move |b| b.area == "Main Window Tracks" && b.command.starts_with("Show/Hide ") && b.presses(key, p)).map(|b| b.command.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_keys_are_linux_labels() {
        assert_eq!(display_keys("⌥⌘N"), "Ctrl+Alt+N");
        assert_eq!(display_keys("⇧⌘Z"), "Ctrl+Shift+Z");
        assert_eq!(display_keys("⌥⇧⌘⌫"), "Ctrl+Alt+Shift+Backspace");
        assert_eq!(display_keys("⌘←"), "Ctrl+←");
        assert_eq!(display_keys("⌥"), "Alt");
        assert_eq!(display_keys("A"), "A");
        assert_eq!(display_keys("Command-click Tool"), "Ctrl-click Tool");
        assert_eq!(display_keys("Option-drag to copy; Control-click"), "Alt-drag to copy; Ctrl-click");
        assert_eq!(display_keys("Hold Option for Curved Editing"), "Hold Alt for Curved Editing");
        assert_eq!(display_keys("Control-Command-drag a note"), "Ctrl-Alt-Shift-drag a note");
        // every menu shortcut and every key spec of the key command list, as shown
        let mut all: Vec<String> = Vec::new();
        fn walk(items: &[crate::menus::Item], out: &mut Vec<String>) {
            for it in items {
                out.push(display_keys(&it.shortcut));
                walk(&it.children, out);
            }
        }
        walk(crate::menus::menus(), &mut all);
        for l in include_str!("../data/keys.txt").lines().chain(include_str!("../data/commands.txt").lines()) {
            if let Some(k) = l.split('\t').nth(2) {
                all.push(display_keys(k));
            }
        }
        for s in &all {
            for bad in ['⌘', '⌥', '⌃', '⇧'] {
                assert!(!s.contains(bad), "{s:?} still shows {bad}");
            }
            assert!(!s.contains("Command-") && !s.contains("Option-"), "{s:?}");
        }
        assert!(all.iter().any(|s| s.contains("Ctrl+")), "the scan saw no shortcuts at all");
    }

    #[test]
    fn logic_keys_map_to_commands() {
        assert!(bindings().len() > 500, "{}", bindings().len());
        let none = Modifiers::NONE;
        assert_eq!(commands_for(Key::Space, none, Focus::Tracks).first(), Some(&"Play or Stop"));
        assert_eq!(commands_for(Key::X, none, Focus::Tracks).first(), Some(&"Show/Hide Mixer"));
        assert!(commands_for(Key::C, none, Focus::Tracks).contains(&"Toggle Cycle Mode"));
        assert!(commands_for(Key::K, none, Focus::Tracks).contains(&"Toggle Metronome Click"));
        // ⌘← in the tracks: zoom out
        assert!(commands_for(Key::ArrowLeft, Modifiers::COMMAND, Focus::Tracks).contains(&"Zoom Horizontal Out"));
        // ← selects the previous region in the tracks, the previous channel strip in the Mixer
        assert!(commands_for(Key::ArrowLeft, none, Focus::Mixer).contains(&"Select Previous (Left) Channel Strip"));
        // a ⌃ binding never runs on the bare key: ⌫ alone is Edit ▸ Delete (focus.rs), not
        // ⌃⌫ Delete Redundant Automation Points; Ctrl+⌫ is ⌘⌫ (Delete Track) alone
        assert!(commands_for(Key::Backspace, none, Focus::Tracks).is_empty());
        assert!(commands_for(Key::Backspace, none, Focus::PianoRoll).is_empty());
        let ctrl = Modifiers::COMMAND | Modifiers::CTRL;
        let c = commands_for(Key::Backspace, ctrl, Focus::Tracks);
        assert_eq!(c, vec!["Delete Track"]);
    }

    fn mods(b: &Binding) -> Modifiers {
        Modifiers { alt: b.alt, shift: b.shift, ctrl: b.cmd, command: b.cmd, mac_cmd: false }
    }

    /// The substitution rule: ⌃ with ⌘ (or a ⌃ key whose Ctrl press is taken) becomes
    /// Ctrl+Alt, then Ctrl+Alt+Shift; ⌘ keys keep Ctrl.
    #[test]
    fn substitution_rule() {
        let p = |c, a, s| Press { ctrl: c, alt: a, shift: s };
        assert_eq!(candidates(true, true, false, false), vec![p(true, true, false), p(true, true, true)]);
        assert_eq!(candidates(false, true, false, false), vec![p(true, false, false), p(true, true, false), p(true, true, true)]);
        assert_eq!(candidates(true, true, true, false), vec![p(true, true, false), p(true, true, true)]);
        assert_eq!(candidates(true, false, true, true), vec![p(true, true, true)]);
        // a set of its own: ⌃⌘X → Ctrl+Alt+X; with ⌥⌘X in the same group → Ctrl+Alt+Shift+X;
        // ⌃X next to ⌘X → Ctrl+Alt+X; a window group may share a key with a window-wide one
        let r = resolve(&[("Main Window Tracks", "A", "⌃⌘X"), ("Main Window Tracks", "B", "⌥⌘X"), ("Main Window Tracks", "C", "⌘Y"), ("Main Window Tracks", "D", "⌃Y"), ("Mixer", "E", "⌃⌘Q"), ("Global Commands", "F", "⌥⌘Q")]);
        assert_eq!(r[0], Some((Key::X, p(true, true, true))));
        assert_eq!(r[1], Some((Key::X, p(true, true, false))));
        assert_eq!(r[2], Some((Key::Y, p(true, false, false))));
        assert_eq!(r[3], Some((Key::Y, p(true, true, false))));
        assert_eq!(r[4], Some((Key::Q, p(true, true, false))));
        // Cycle Through Windows keeps ⌘` (Ctrl+`); ⌃` Scroll in Play takes Ctrl+Alt+`
        let cyc = bindings().iter().find(|b| b.command == "Cycle Through Windows" && b.spec == "⌘`").unwrap();
        assert!(cyc.cmd && !cyc.alt && !cyc.shift);
        assert_eq!(display_for("Scroll in Play", "⌃`"), "Ctrl+Alt+`");
        assert_eq!(display_for("Cycle Through Windows", "⌘`"), "Ctrl+`");
        assert!(commands_for(Key::Backtick, Modifiers::COMMAND | Modifiers::CTRL, Focus::Tracks).contains(&"Cycle Through Windows"));
        assert!(commands_for(Key::Backtick, Modifiers::COMMAND | Modifiers::CTRL | Modifiers::SHIFT, Focus::Tracks).contains(&"Cycle Through Windows (counter-clockwise)"));
        assert!(commands_for(Key::Backtick, Modifiers::COMMAND | Modifiers::CTRL | Modifiers::ALT, Focus::Tracks).contains(&"Scroll in Play"));
        // pointer gestures: Control-Option is the Zoom tool in the editors
        assert_eq!(pointer_press("Control-Command", &["Control-Option"]), p(true, true, true));
        assert_eq!(pointer_press("Control-Command", &["Command", "Option", "Option-Shift"]), p(true, true, false));
        assert_eq!(pointer_press("Control-Option-Command", &["Control-Option"]), p(true, true, true));
    }

    /// (a listing for the parity audit: every U.S. key, its Linux keys and whether Studio runs it)
    #[test]
    #[ignore]
    fn dump_keys() {
        let mut out = String::new();
        for e in default_entries() {
            out.push_str(&format!("{}\t{}\t{}\t{}\t{}\n", e.0, e.1, e.2, display_for(&e.1, &e.2), studio_runs(&e.1)));
        }
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/s12/keys-dump.tsv"), out).unwrap();
    }

    /// The U.S. set on Linux: no two keys of groups active together share a press (Logic's own
    /// shared specs aside), every ⌃ key that got a press runs its command from it, and the
    /// shown text is that press.
    #[test]
    fn default_set_has_no_duplicate_presses() {
        let b = defaults();
        let mut changed = 0;
        let mut none: Vec<String> = Vec::new();
        for e in default_entries() {
            if e.2.contains('⌃') && parse_logic(&e.2).is_some() {
                match b.iter().find(|x| x.command == e.1 && x.spec == e.2) {
                    Some(x) if (x.cmd, x.alt, x.shift) != (true, e.2.contains('⌥'), e.2.contains('⇧')) || e.2.contains('⌘') => changed += 1,
                    Some(_) => {}
                    None => none.push(format!("{} {}{}", e.2, e.1, if studio_runs(&e.1) { " (RUNS)" } else { "" })),
                }
            } else if parse_logic(&e.2).is_some() && !b.iter().any(|x| x.command == e.1 && x.spec == e.2) {
                none.push(format!("plain {} {}{}", e.2, e.1, if studio_runs(&e.1) { " (RUNS)" } else { "" }));
            }
        }
        eprintln!("⌃ keys substituted: {changed}; without a Linux key: {} {:?}", none.len(), none);
        for (i, x) in b.iter().enumerate() {
            for y in &b[i + 1..] {
                if x.key == y.key && (x.cmd, x.alt, x.shift) == (y.cmd, y.alt, y.shift) && shares(&x.area, &y.area) {
                    assert!(!x.ctrl && !y.ctrl && x.spec == y.spec, "{} {} / {} {} share {:?}", x.spec, x.command, y.spec, y.command, x.key);
                }
            }
        }
        for x in b.iter().filter(|x| x.ctrl) {
            let shown = display_for(&x.command, &x.spec);
            assert!(!shown.contains('⌃') && !shown.contains('⌘'), "{shown}");
            assert!(shown.starts_with(&Press { ctrl: x.cmd, alt: x.alt, shift: x.shift }.prefix()), "{} {} → {shown}", x.spec, x.command);
            for f in FOCUSES {
                if areas(*f).contains(&x.area.as_str()) {
                    assert!(commands_for(x.key, mods(x), *f).contains(&x.command.as_str()), "{} {} not run from {shown} in {f:?}", x.spec, x.command);
                }
            }
        }
        // ⌃⌘ keys all became a double modifier: none is plain Ctrl
        for x in b.iter().filter(|x| x.ctrl && x.spec.contains('⌘')) {
            assert!(x.cmd && x.alt, "{} {}", x.spec, x.command);
        }
    }
}


/// Issue 5: every shortcut, checked for presses that run the wrong command.
#[cfg(test)]
mod conflict_tests {
    use super::*;
    use std::collections::HashMap;

    fn press_of_binding(b: &Binding) -> Modifiers {
        Modifiers { alt: b.alt, ctrl: b.cmd, shift: b.shift, mac_cmd: false, command: b.cmd }
    }

    #[test]
    fn no_press_runs_two_commands_of_one_group() {
        let mut seen: HashMap<(String, Key, bool, bool, bool), Vec<String>> = HashMap::new();
        for b in bindings() {
            seen.entry((b.area.clone(), b.key, b.cmd, b.alt, b.shift)).or_default().push(b.command.clone());
        }
        let mut bad: Vec<String> = seen.into_iter().filter(|(_, v)| v.len() > 1).map(|(k, v)| format!("{} {:?} ctrl={} alt={} shift={}: {v:?}", k.0, k.1, k.2, k.3, k.4)).collect();
        bad.sort();
        assert!(bad.is_empty(), "{} presses with two commands in one group:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn every_working_key_reaches_its_command_in_every_area_it_belongs_to() {
        // the first command Studio runs for a press is the binding's own, or one of a group
        // more specific to that area (a Piano Roll key over a global one), never another
        // window-wide group's
        let mut bad = Vec::new();
        for &f in FOCUSES {
            let list = areas(f);
            for b in bindings().iter().filter(|b| list.contains(&b.area.as_str()) && studio_runs(&b.command)) {
                let cmds = commands_for(b.key, press_of_binding(b), f);
                let Some(first) = cmds.iter().find(|c| studio_runs(c)) else { continue };
                if *first == b.command {
                    continue;
                }
                let fb = bindings().iter().find(|x| x.command == *first && list.contains(&x.area.as_str()));
                let first_area = fb.map(|x| x.area.as_str()).unwrap_or("");
                let specific = !GENERAL.contains(&first_area) && GENERAL.contains(&b.area.as_str());
                let earlier = list.iter().position(|a| *a == first_area) < list.iter().position(|a| *a == b.area);
                // (Logic's own pairs on one key: the more specific one runs, or passes the key
                // on when it has nothing to do — Increase Last Clicked Parameter with nothing
                // clicked lets = Skip Cycle; settings8.rs)
                let logic_pair = fb.is_some_and(|x| x.spec == b.spec);
                if !((specific || logic_pair) && earlier) {
                    bad.push(format!("{f:?}: {} ({}) runs {first} ({first_area})", b.command, b.spec));
                }
            }
        }
        bad.sort();
        bad.dedup();
        assert!(bad.is_empty(), "{} keys shadowed:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn main_window_toggles_work_from_the_editors() {
        let none = Modifiers::NONE;
        for f in [Focus::Tracks, Focus::StepSeq, Focus::EventList, Focus::Mixer] {
            assert!(commands_for(Key::E, none, f).contains(&"Show/Hide Editor"), "E in {f:?}");
            assert!(commands_for(Key::P, none, f).contains(&"Show/Hide Piano Roll"), "P in {f:?}");
        }
        for f in [Focus::Tracks, Focus::PianoRoll, Focus::Score, Focus::StepSeq, Focus::EventList, Focus::Mixer] {
            assert!(commands_for(Key::X, none, f).contains(&"Show/Hide Mixer"), "X in {f:?}");
        }
        // (the Piano Roll's and the Score's E and P are their tools: issue 5, 0.1.9)
        for f in [Focus::PianoRoll, Focus::Score] {
            assert_eq!(commands_for(Key::E, none, f).first(), Some(&"Eraser Tool"), "E in {f:?}");
            assert_eq!(commands_for(Key::P, none, f).first(), Some(&"Pencil Tool"), "P in {f:?}");
        }
        // (the Piano Roll's own keys still win there)
        assert_eq!(commands_for(Key::T, none, Focus::PianoRoll).first(), Some(&"Show Tool Menu"));
    }

    #[test]
    fn keypad_twins_leave_the_main_row_to_its_command() {
        let none = Modifiers::NONE;
        assert_eq!(commands_for(Key::Num1, none, Focus::Tracks), vec!["Recall Screenset 1"]);
        assert_eq!(commands_for(Key::Period, none, Focus::Tracks), vec!["Forward"]);
        assert_eq!(commands_for(Key::Slash, none, Focus::Tracks), vec!["Go to Position…"]);
        // and the keypad's commands are still there, after the lead key
        for c in ["Go to Marker Number 1", "Pause", "Toggle Replace"] {
            assert!(lead_bindings().iter().any(|b| b.command == c), "{c} has a lead-key press");
        }
    }

    #[test]
    fn tool_menu_letters_are_unique_and_match_the_menu() {
        let mut seen: HashMap<(Key, bool), &str> = HashMap::new();
        for b in bindings().iter().filter(|b| b.area == "Tool Menu") {
            if let Some(o) = seen.insert((b.key, b.shift), &b.command) {
                panic!("{:?} picks both {o} and {}", b.key, b.command);
            }
        }
        use crate::edit::Tool;
        for t in Tool::PIANO_ROLL.iter().chain(Tool::TRACKS.iter()) {
            let k = t.key();
            if k.is_empty() || k == "T" {
                continue;
            }
            let (shift, letter) = match k.strip_prefix("Shift+") { Some(l) => (true, l), None => (false, k) };
            let key = Key::from_name(letter).unwrap();
            assert!(tool_for(key, shift).is_some(), "the menu shows {k} for {t:?} but the key picks nothing");
        }
    }

    /// Issue 5 (0.1.9, the reporter asked for this test): for each area with key focus, the
    /// command a key runs. In the Piano Roll (and the Score) the Tool menu's letters pick the
    /// tool; the editor's own keys (Q Quantize) and the transport stay; the Tracks area keeps
    /// Logic's window-wide keys.
    #[test]
    fn each_area_runs_its_own_command_for_a_key() {
        let none = Modifiers::NONE;
        let shift = Modifiers::SHIFT;
        let ctrl = Modifiers::COMMAND;
        let table: &[(Focus, Key, Modifiers, &str)] = &[
            // the Piano Roll: its tools
            (Focus::PianoRoll, Key::P, none, "Pencil Tool"),
            (Focus::PianoRoll, Key::E, none, "Eraser Tool"),
            (Focus::PianoRoll, Key::M, none, "Mute Tool"),
            (Focus::PianoRoll, Key::R, none, "Marquee Tool"),
            (Focus::PianoRoll, Key::S, none, "Solo Tool"),
            (Focus::PianoRoll, Key::I, none, "Scissors Tool"),
            (Focus::PianoRoll, Key::J, none, "Join Tool"),
            (Focus::PianoRoll, Key::F, none, "Finger Tool"),
            (Focus::PianoRoll, Key::V, none, "Velocity Tool"),
            (Focus::PianoRoll, Key::Y, none, "Zoom Tool"),
            (Focus::PianoRoll, Key::B, none, "Brush Tool"),
            (Focus::PianoRoll, Key::U, none, "Automation Select Tool"),
            // … T the Tool menu (T again: the Pointer), its own and the transport keys
            (Focus::PianoRoll, Key::T, none, "Show Tool Menu"),
            (Focus::PianoRoll, Key::Q, none, "Quantize Selected Regions/Cells/Events"),
            (Focus::PianoRoll, Key::A, none, "Show/Hide Automation"),
            (Focus::PianoRoll, Key::Space, none, "Play or Stop"),
            (Focus::PianoRoll, Key::K, none, "Toggle Metronome Click"),
            (Focus::PianoRoll, Key::C, none, "Toggle Cycle Mode"),
            (Focus::PianoRoll, Key::X, none, "Show/Hide Mixer"),
            // the Score: its tools too (no Marquee there: R records)
            (Focus::Score, Key::P, none, "Pencil Tool"),
            (Focus::Score, Key::E, none, "Eraser Tool"),
            (Focus::Score, Key::S, none, "Solo Tool"),
            (Focus::Score, Key::R, none, "Record"),
            (Focus::Score, Key::T, none, "Show Tool Menu"),
            // the Tracks area: Logic's window-wide keys
            (Focus::Tracks, Key::P, none, "Show/Hide Piano Roll"),
            (Focus::Tracks, Key::E, none, "Show/Hide Editor"),
            (Focus::Tracks, Key::M, none, "Toggle Channel Strip Mute"),
            (Focus::Tracks, Key::R, none, "Record"),
            (Focus::Tracks, Key::S, none, "Toggle Channel Strip Solo"),
            (Focus::Tracks, Key::T, none, "Show Tool Menu"),
            (Focus::Tracks, Key::Space, none, "Play or Stop"),
            // the Mixer, the Step Sequencer and the Event List: no tool letters
            (Focus::Mixer, Key::R, none, "Record"),
            (Focus::Mixer, Key::P, none, "Show/Hide Piano Roll"),
            (Focus::StepSeq, Key::E, none, "Show/Hide Editor"),
            (Focus::EventList, Key::R, none, "Record"),
        ];
        let mut bad = Vec::new();
        for &(f, k, m, want) in table {
            let got = commands_for(k, m, f);
            if got.first() != Some(&want) {
                bad.push(format!("{f:?} {k:?} {m:?}: wants {want}, runs {got:?}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        // tool letters only alone: with Ctrl or Alt the press is the key command's
        for f in [Focus::PianoRoll, Focus::Score] {
            for k in [Key::P, Key::E, Key::M, Key::R, Key::S] {
                for m in [ctrl, Modifiers::ALT] {
                    assert!(commands_for(k, m, f).iter().all(|c| !is_tool(c)), "{f:?} {m:?} {k:?} picked a tool");
                }
            }
            // (Shift+T is the Text Tool's letter, Shift+M MIDI Thru: neither is a Piano Roll tool)
            assert!(commands_for(Key::M, shift, Focus::PianoRoll).iter().all(|c| !is_tool(c)));
        }
        // every Piano Roll tool with a letter is reachable by it alone
        for t in crate::edit::Tool::PIANO_ROLL {
            let k = t.key();
            if k.is_empty() || k == "T" {
                continue;
            }
            let key = Key::from_name(k).unwrap();
            let got = commands_for(key, none, Focus::PianoRoll);
            // (Q is the editor's own Quantize; the Quantize Tool stays T then Q)
            if t == crate::edit::Tool::Quantize {
                assert_eq!(got.first(), Some(&"Quantize Selected Regions/Cells/Events"));
                continue;
            }
            assert_eq!(got.first(), Some(&t.name()), "{k} in the Piano Roll");
        }
    }

    /// Non-U.S. layouts (issue 5): a symbol's key matches by its label, Shift or not ("+" is
    /// Shift+4 on a Turkish keyboard); learnt specs don't carry that Shift.
    #[test]
    fn symbols_match_by_label() {
        let b = Binding { area: "Global Commands".into(), command: "X".into(), key: Key::Plus, cmd: true, alt: false, shift: false, ctrl: false, spec: "⌘+".into(), lead: false };
        assert!(b.presses(Key::Plus, Press { ctrl: true, alt: false, shift: true }));
        assert!(b.presses(Key::Plus, Press { ctrl: true, alt: false, shift: false }));
        assert!(!b.presses(Key::Plus, Press { ctrl: false, alt: false, shift: true }));
        assert_eq!(spec_of(Key::Plus, Modifiers::COMMAND | Modifiers::SHIFT).as_deref(), Some("⌘+"));
        assert_eq!(spec_of(Key::Questionmark, Modifiers::SHIFT).as_deref(), Some("?"));
        // (letters keep their Shift)
        assert_eq!(spec_of(Key::K, Modifiers::SHIFT).as_deref(), Some("⇧K"));
        // Ctrl and "+" (any layout) is the interface size: a bound press
        assert!(is_bound(Key::Plus, Modifiers::COMMAND | Modifiers::SHIFT));
        assert!(is_bound(Key::Space, Modifiers::NONE));
    }
}
