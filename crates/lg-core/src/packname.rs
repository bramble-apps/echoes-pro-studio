//! What a sample pack's file and folder names say about a sound: tempo, key, major or minor,
//! loop or one-shot, and the instrument ("Acme Audio - Orchid Various Drum Loop 2 - 97 BPM.wav",
//! "Snare - Wanted (A#).wav", "PAD Suffer (C).wav", folders "Drum Loops", "808s & Basses").
//! Pure text in, text out, so it is tested here; the Browser falls back to audio analysis for
//! whatever the names leave out.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Loop,
    OneShot,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub bpm: Option<f64>,
    /// Key root: "A", "A#", "B♭".
    pub key: Option<String>,
    pub minor: bool,
    pub kind: Option<Kind>,
    /// Instrument tags (display names), from the folders and the file name.
    pub tags: Vec<&'static str>,
}

/// Junk that ships inside zips and Mac folders: never imported.
pub fn is_junk(rel: &str) -> bool {
    rel.split(['/', '\\']).any(|c| c == "__MACOSX" || c == ".DS_Store" || c == "Thumbs.db" || c == "desktop.ini" || c.starts_with("._") || (c.starts_with('.') && c != "." && c != ".."))
}

/// The pack's name from the top folder of its files (or the zip's / folder's own name).
pub fn pack_name(top: &str) -> String {
    let t = top.trim().trim_end_matches(".zip").trim_end_matches(".ZIP").trim();
    let n = t.chars().filter(|c| !matches!(c, '/' | '\\' | '\0' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect::<String>().trim().trim_start_matches('.').trim().to_string();
    if n.is_empty() { "Sound Pack".into() } else { n }
}

fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_whitespace() || matches!(c, '-' | '_' | '–' | '—' | ',' | '[' | ']') {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else if c == '(' || c == ')' {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            out.push(c.to_string());
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A root with its mode word: ("A#", Some(true)) for "A#m"; (root, None) for a bare root.
fn root_token(t: &str) -> Option<(String, Option<bool>)> {
    let mut ch = t.chars();
    let r = ch.next().filter(|c| ('A'..='G').contains(c))?;
    let rest: String = ch.collect();
    let (acc, tail) = match rest.chars().next() {
        Some('#') | Some('♯') => ("#", &rest[rest.chars().next()?.len_utf8()..]),
        Some('b') | Some('♭') if rest.chars().count() == 1 || rest.chars().nth(1).is_some_and(|c| c == 'm' || c == 'M') => ("♭", &rest[rest.chars().next()?.len_utf8()..]),
        _ => ("", &rest[..]),
    };
    let mode = match tail {
        "" => None,
        "m" | "min" | "Min" | "minor" | "Minor" => Some(true),
        "maj" | "Maj" | "major" | "Major" | "M" => Some(false),
        _ => return None,
    };
    Some((format!("{r}{acc}"), mode))
}

fn mode_word(t: &str) -> Option<bool> {
    match t.to_ascii_lowercase().as_str() {
        "min" | "minor" => Some(true),
        "maj" | "major" => Some(false),
        _ => None,
    }
}

/// The tempo: the number before "BPM" ("97 BPM", "97BPM", "BPM 97").
pub fn bpm(name: &str) -> Option<f64> {
    let t = tokens(name);
    for (i, w) in t.iter().enumerate() {
        let l = w.to_ascii_lowercase();
        if l == "bpm" {
            if i > 0 && let Ok(n) = t[i - 1].parse::<f64>() && (30.0..=400.0).contains(&n) {
                return Some(n);
            }
            if let Some(n) = t.get(i + 1).and_then(|x| x.parse::<f64>().ok()).filter(|n| (30.0..=400.0).contains(n)) {
                return Some(n);
            }
        } else if let Some(num) = l.strip_suffix("bpm") && let Ok(n) = num.parse::<f64>() && (30.0..=400.0).contains(&n) {
            return Some(n);
        }
    }
    None
}

/// The key: "(A#)", "A Min", "110 BPM A Min", "Am". Where several, the last one. A bare letter
/// counts only in brackets, after BPM, or beside Min/Maj (so "A Beautiful Day" is no key).
pub fn key(name: &str) -> Option<(String, bool)> {
    let t = tokens(name);
    let mut best = None;
    let mut depth = 0;
    for (i, w) in t.iter().enumerate() {
        if w == "(" {
            depth += 1;
            continue;
        }
        if w == ")" {
            depth = (depth - 1).max(0);
            continue;
        }
        let Some((root, mode)) = root_token(w) else { continue };
        let next_mode = t.get(i + 1).and_then(|n| mode_word(n));
        let after_bpm = i > 0 && t[i - 1].eq_ignore_ascii_case("bpm");
        let minor = match (mode, next_mode) {
            (Some(m), _) => m,
            (None, Some(m)) => m,
            (None, None) => {
                if depth > 0 || after_bpm || (w.len() > 1 && i + 1 == t.len()) {
                    false
                } else {
                    continue;
                }
            }
        };
        // ("Am" / "Bm" inside a sentence is a word only when it is a bare, unbracketed token)
        if mode.is_some() && w.len() == 2 && depth == 0 && !after_bpm && next_mode.is_none() && i + 1 != t.len() {
            continue;
        }
        best = Some((root, minor));
    }
    best
}

/// Loop or one-shot from the folder names ("Drum Loops", "One Shots") or the file name.
pub fn kind(folders: &[&str], stem: &str) -> Option<Kind> {
    let has = |s: &str, f: &dyn Fn(&str) -> bool| tokens(s).iter().any(|w| f(&w.to_ascii_lowercase()));
    let is_loop = |w: &str| w == "loop" || w == "loops";
    let is_shot = |w: &str| w == "oneshot" || w == "oneshots";
    for f in folders.iter().rev() {
        let l = f.to_ascii_lowercase().replace("one shot", "oneshot").replace("one-shot", "oneshot");
        if has(&l, &is_shot) {
            return Some(Kind::OneShot);
        }
        if has(&l, &is_loop) {
            return Some(Kind::Loop);
        }
    }
    if has(stem, &is_loop) || bpm(stem).is_some() {
        return Some(Kind::Loop);
    }
    // ("Snare - Wanted (A#)", "808 Standard (C)": a key in brackets and no tempo is a hit)
    if stem.trim_end().ends_with(')') && key(stem).is_some() {
        return Some(Kind::OneShot);
    }
    None
}

const WORDS: &[(&str, &[&str])] = &[
    ("kick", &["Drums", "Kick"]), ("snare", &["Drums", "Snare"]), ("hihat", &["Drums", "Hi-Hat"]), ("hat", &["Drums", "Hi-Hat"]),
    ("clap", &["Drums", "Clap"]), ("crash", &["Drums", "Cymbal"]), ("cymbal", &["Drums", "Cymbal"]), ("ride", &["Drums", "Cymbal"]),
    ("tom", &["Drums", "Tom"]), ("drum", &["Drums"]), ("snap", &["Percussion"]), ("shaker", &["Percussion", "Shaker"]),
    ("perc", &["Percussion"]), ("percussion", &["Percussion"]), ("808", &["Bass", "Electronic"]), ("bass", &["Bass"]),
    ("reese", &["Bass", "Synthesizer"]), ("sub", &["Bass"]), ("pad", &["Synthesizer", "Pad"]), ("lead", &["Synthesizer", "Lead"]),
    ("pluck", &["Synthesizer", "Plucked"]), ("synth", &["Synthesizer"]), ("guitar", &["Guitar"]), ("piano", &["Keyboards", "Piano"]),
    ("keys", &["Keyboards"]), ("bell", &["Mallets", "Bells"]), ("vocal", &["Vocals"]), ("vox", &["Vocals"]), ("choir", &["Vocals"]),
    ("fx", &["Sound Effects"]), ("riser", &["Sound Effects"]), ("impact", &["Sound Effects"]), ("sweep", &["Sound Effects"]),
    ("atmosphere", &["Sound Effects"]), ("noise", &["Sound Effects"]), ("reverse", &["Sound Effects"]),
];

/// Instrument tags from the folder names, then the file name.
pub fn instrument_tags(folders: &[&str], stem: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let mut add = |text: &str| {
        for w in tokens(&text.replace('&', " ")) {
            let l = w.to_ascii_lowercase();
            let l = l.trim_end_matches(|c: char| c.is_ascii_digit());
            let hit = WORDS.iter().find(|(k, _)| *k == l || (l.len() > 2 && l.ends_with('s') && *k == &l[..l.len() - 1]) || (l.ends_with("es") && *k == &l[..l.len() - 2]));
            if let Some((_, tags)) = hit {
                for t in *tags {
                    if !out.contains(t) {
                        out.push(t);
                    }
                }
            }
        }
    };
    // (the file name's own words win over the folder's: they come first)
    add(stem);
    for f in folders.iter().rev() {
        add(f);
    }
    out
}

/// Everything the names say. `folders`: the folder names between the pack and the file.
pub fn parse(stem: &str, folders: &[&str]) -> Parsed {
    let k = key(stem);
    Parsed { bpm: bpm(stem), minor: k.as_ref().is_some_and(|k| k.1), key: k.map(|k| k.0), kind: kind(folders, stem), tags: instrument_tags(folders, stem) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_named_like_commercial_packs() {
        let p = parse("Acme Audio - Orchid Various Drum Loop 2 - 97 BPM", &["Drum Loops"]);
        assert_eq!((p.bpm, p.key.clone(), p.kind), (Some(97.0), None, Some(Kind::Loop)));
        assert!(p.tags.contains(&"Drums"));
        let p = parse("Acme Audio - No Doubt - 110 BPM A Min", &["Melody Loops"]);
        assert_eq!((p.bpm, p.key.as_deref(), p.minor), (Some(110.0), Some("A"), true));
        let p = parse("Acme Audio - When I Think About You - 126 BPM F# Min", &["Melody Loops"]);
        assert_eq!((p.bpm, p.key.as_deref(), p.minor), (Some(126.0), Some("F#"), true));
        let p = parse("Acme Audio - Atmosphere - 94 BPM C Min", &["FX"]);
        assert_eq!((p.kind, p.key.as_deref(), p.minor), (Some(Kind::Loop), Some("C"), true));
    }

    #[test]
    fn one_shots_with_a_key_in_brackets() {
        let p = parse("Snare - Wanted (A#)", &["One Shots"]);
        assert_eq!((p.bpm, p.key.as_deref(), p.minor, p.kind), (None, Some("A#"), false, Some(Kind::OneShot)));
        assert!(p.tags.contains(&"Snare"));
        let p = parse("PAD Suffer (C)", &["One Shots"]);
        assert_eq!((p.key.as_deref(), p.kind), (Some("C"), Some(Kind::OneShot)));
        assert!(p.tags.contains(&"Pad"));
        let p = parse("Kick - Tight (Gm)", &["Drum One Shots"]);
        assert_eq!((p.key.as_deref(), p.minor), (Some("G"), true));
        let p = parse("808 Standard (Bb)", &["808s & Basses"]);
        assert_eq!(p.key.as_deref(), Some("B♭"));
        assert!(p.tags.contains(&"Bass"));
    }

    #[test]
    fn words_are_not_keys() {
        assert_eq!(key("A Beautiful Day"), None);
        assert_eq!(key("Am I Dreaming"), None);
        assert_eq!(key("Reverse Crash 1"), None);
        assert_eq!(key("Hihat Loop - 76 BPM"), None);
        assert_eq!(kind(&["FX"], "Reverse Crash 1"), None);
    }

    #[test]
    fn folder_decides_kind() {
        assert_eq!(kind(&["Vocal Loops"], "Blue Eyes"), Some(Kind::Loop));
        assert_eq!(kind(&["One Shots"], "Thing"), Some(Kind::OneShot));
        assert_eq!(kind(&["Drum One Shots"], "Thing - 90 BPM"), Some(Kind::OneShot));
        assert_eq!(kind(&["Hihat Loops"], "x"), Some(Kind::Loop));
        assert_eq!(kind(&["808s & Basses"], "Orchid 808 Standard (C)"), Some(Kind::OneShot));
    }

    #[test]
    fn junk_and_names() {
        assert!(is_junk("__MACOSX/a/._b.wav"));
        assert!(is_junk("Pack/Drums/.DS_Store"));
        assert!(is_junk("Pack/._x.wav"));
        assert!(!is_junk("Pack/Drum Loops/a.wav"));
        assert_eq!(pack_name("Acme Audio - Orchid Sample Pack"), "Acme Audio - Orchid Sample Pack");
        assert_eq!(pack_name("Foo Pack.zip"), "Foo Pack");
        assert!(!pack_name("../evil/..").contains('/') && !pack_name("../evil/..").starts_with('.'));
    }

    #[test]
    fn instruments() {
        assert_eq!(instrument_tags(&["Hihat Loops"], "Hihat Loop - 76 BPM"), vec!["Drums", "Hi-Hat"]);
        assert!(instrument_tags(&["808s & Basses"], "REESE Whale (C)").contains(&"Bass"));
        assert!(instrument_tags(&["Vocal Loops"], "Blue Eyes Vocal - 98 BPM A Min").contains(&"Vocals"));
    }
}
