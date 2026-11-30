//! A Drummer's Session Player preset (the editor's preset pop-up; N6x -> N62, Half-pipe ->
//! Echo Park). A preset sets the generator's parameters together; Logic then regenerates the
//! region. Studio keeps the region's notes (its own pattern isn't Logic's) and writes what N62
//! writes for the preset:
//!
//! - the region's generator memento (GenM kind 0x17, u32 @12 = its sequence >> 16): the preset's
//!   names ("Name", "PresetIdentifier" `<name>.dpst`, "UniqueIdentifier" and
//!   "PresetUniqueIdentifier" `<character> - <name>.dpst`), each parameter's value (the top-level
//!   copy and the preset's "Parameters": Logic writes the same numbers in both), and the editor
//!   values in "regionStartParams", "regionEndParams" and "lastGenerateMappedEditorValues"
//!   (`key=n<length>,<text>` tokens: Logic's rounded copies, not always the parameter's: Echo
//!   Park's systemVariation token is 2 with systemVariation1 1);
//! - GenM id 0's track state "parametersWhereChangedAfterCharacterRecall": true.
//!
//! The values are Logic's own: all 414 presets (260 Acoustic, 115 Electronic, 39 Percussion
//! drummer presets) from `data/drummer-presets.tsv` (made by `tool/make_drummer_presets.py` from
//! the .dpst presets: one line per preset, `character<TAB>name<TAB>key=value;...`, floats to 6
//! places); Half-pipe, Echo Park and AM Gold keep the exact full-precision numbers and editor
//! values of Logic's own saves (N6x, N62, N63). The editor tokens of the others are derived the
//! same way (rounded to 2 places; systemVariation / rightHandArticulation the largest of the three). Not written (Logic's regeneration):
//! "humanizeEndStatus", "previousRegionInfo", the notes, the seeds.

use crate::chunks::Chunk;
use crate::writeback::{before_of, current, last, Edits};
use crate::Project;

pub struct Preset {
    pub name: String,
    /// The drummer's CharacterIdentifier ("Acoustic Drummer - Pop Rock").
    pub character: String,
    /// The preset's parameters as Logic writes their numbers.
    params: Vec<(String, String)>,
    /// The editor values (`n` tokens) Logic writes with it.
    tokens: Vec<(String, String)>,
}

/// Logic's own saves (exact numbers): (character, name, params, tokens).
type Exact = (&'static str, &'static str, &'static [(&'static str, &'static str)], &'static [(&'static str, &'static str)]);

const EXACT: &[Exact] = &[
    // (N6x)
    ("Acoustic Drummer - Pop Rock", "Half-pipe", &[("humanize", "22"), ("fillsComp", "57"), ("HalfTimeDoubleTime", "0"), ("rightHandArticulation2", "0"), ("kickEnabled", "1"), ("accentVariation", "5"), ("rComp", "40.790332823991776"), ("manualModeStepsCount", "0"), ("ghostNotes", "22.072589874267578"), ("snareArticulation", "0"), ("systemVariation1", "2"), ("brushSweepEnabled", "0"), ("swingType", "0"), ("dynamics", "59"), ("systemVariation2", "1"), ("rightHandArticulation1", "2"), ("accentsFromChords", "1"), ("snareEnabled", "1"), ("ManualModeNominator", "0"), ("systemVariation3", "2"), ("pushPull", "5.9137286561908198"), ("ManualModeBarsCount", "0"), ("swing", "0"), ("systemsEnabled", "1"), ("ParameterSetVersion", "2"), ("fillsAmount", "35.292966438062265"), ("ManualModeDenominator", "0"), ("kitpieceFocus", "1"), ("rightHandArticulation3", "0"), ("percStyle", "0"), ("intensity", "86.839225769042969")], &[("fillsLength", "57"), ("pushPull", "5.91"), ("swingType", "0"), ("fillsComp", "57"), ("int", "86.84"), ("kitpieceFocus", "1"), ("percStyle", "0"), ("humanize", "22"), ("complexity", "40.79"), ("rightHandArticulation", "2"), ("intensity", "86.84"), ("systemVariation", "2"), ("dynamics", "59"), ("accentVariation", "5"), ("swingAmount", "0"), ("swing", "0"), ("rComp", "40.79"), ("ghostNotes", "22.07"), ("fillsAmount", "35.29"), ("snareArticulation", "0")]),
    // (N62)
    ("Acoustic Drummer - Pop Rock", "Echo Park", &[("humanize", "25"), ("fillsComp", "23"), ("HalfTimeDoubleTime", "0"), ("rightHandArticulation2", "0"), ("kickEnabled", "1"), ("accentVariation", "6"), ("rComp", "94.83261114358902"), ("manualModeStepsCount", "0"), ("ghostNotes", "0"), ("snareArticulation", "1"), ("systemVariation1", "1"), ("brushSweepEnabled", "0"), ("swingType", "0"), ("dynamics", "55"), ("systemVariation2", "1"), ("rightHandArticulation1", "0"), ("accentsFromChords", "1"), ("snareEnabled", "1"), ("ManualModeNominator", "0"), ("systemVariation3", "2"), ("pushPull", "5.9137286561908198"), ("ManualModeBarsCount", "0"), ("swing", "0"), ("systemsEnabled", "1"), ("ParameterSetVersion", "2"), ("fillsAmount", "18.665363812687421"), ("ManualModeDenominator", "0"), ("kitpieceFocus", "3"), ("rightHandArticulation3", "0"), ("percStyle", "0"), ("intensity", "91.077262878417969")], &[("fillsLength", "23"), ("pushPull", "5.91"), ("swingType", "0"), ("fillsComp", "23"), ("int", "91.08"), ("kitpieceFocus", "3"), ("percStyle", "0"), ("humanize", "25"), ("complexity", "94.83"), ("rightHandArticulation", "0"), ("intensity", "91.08"), ("systemVariation", "2"), ("dynamics", "55"), ("accentVariation", "6"), ("swingAmount", "0"), ("swing", "0"), ("rComp", "94.83"), ("ghostNotes", "0"), ("fillsAmount", "18.66"), ("snareArticulation", "1")]),
    // (N63)
    ("Acoustic Drummer - Retro Rock", "AM Gold", &[("humanize", "18"), ("fillsComp", "70"), ("HalfTimeDoubleTime", "0"), ("rightHandArticulation2", "0"), ("kickEnabled", "1"), ("accentVariation", "1"), ("rComp", "51.356521606445312"), ("manualModeStepsCount", "0"), ("ghostNotes", "39.115249633789062"), ("snareArticulation", "1"), ("systemVariation1", "3"), ("brushSweepEnabled", "0"), ("swingType", "0"), ("dynamics", "55"), ("systemVariation2", "2"), ("rightHandArticulation1", "3"), ("accentsFromChords", "1"), ("snareEnabled", "1"), ("ManualModeNominator", "0"), ("systemVariation3", "1"), ("pushPull", "5.9137286561908198"), ("ManualModeBarsCount", "0"), ("swing", "0"), ("systemsEnabled", "1"), ("ParameterSetVersion", "2"), ("fillsAmount", "18.647461708145912"), ("ManualModeDenominator", "0"), ("kitpieceFocus", "1"), ("rightHandArticulation3", "0"), ("percStyle", "0"), ("intensity", "83.208847045898438")], &[("fillsLength", "70"), ("pushPull", "5.91"), ("swingType", "0"), ("fillsComp", "70"), ("int", "83.21"), ("kitpieceFocus", "1"), ("percStyle", "0"), ("humanize", "18"), ("complexity", "51.36"), ("rightHandArticulation", "3"), ("intensity", "83.21"), ("systemVariation", "3"), ("dynamics", "55"), ("accentVariation", "1"), ("swingAmount", "0"), ("swing", "0"), ("rComp", "51.36"), ("ghostNotes", "39.12"), ("fillsAmount", "18.65"), ("snareArticulation", "1")]),
];

const DATA: &str = include_str!("../data/drummer-presets.tsv");

fn owned(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(k, x)| (k.to_string(), x.to_string())).collect()
}

/// A number as an editor token: 2 places, trailing zeros dropped.
fn token_num(x: f64) -> String {
    let s = format!("{x:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The editor tokens Logic writes for a parameter set (the keys of the saved ones).
fn derive_tokens(params: &[(String, String)]) -> Vec<(String, String)> {
    let get = |k: &str| params.iter().find(|x| x.0 == k).and_then(|x| x.1.parse::<f64>().ok());
    let max3 = |k: &str| (1..=3).filter_map(|i| get(&format!("{k}{i}"))).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
    let mut t = vec![];
    let mut put = |k: &str, v: Option<f64>| {
        if let Some(v) = v {
            t.push((k.to_string(), token_num(v)));
        }
    };
    for (k, from) in [("fillsLength", "fillsComp"), ("int", "intensity"), ("complexity", "rComp"), ("swingAmount", "swing")] {
        put(k, get(from));
    }
    for k in ["pushPull", "swingType", "fillsComp", "kitpieceFocus", "percStyle", "humanize", "intensity", "dynamics", "accentVariation", "swing", "rComp", "ghostNotes", "fillsAmount", "snareArticulation"] {
        put(k, get(k));
    }
    put("systemVariation", max3("systemVariation"));
    put("rightHandArticulation", max3("rightHandArticulation"));
    t
}

/// The preset made from the data (Logic's own exact numbers where its saves have them).
fn parse(line: &str) -> Option<Preset> {
    let mut f = line.split('\t');
    let (character, name, kv) = (f.next()?, f.next()?, f.next()?);
    if let Some(x) = EXACT.iter().find(|x| x.0 == character && x.1 == name) {
        return Some(Preset { name: name.into(), character: character.into(), params: owned(x.2), tokens: owned(x.3) });
    }
    let params: Vec<(String, String)> = kv.split(';').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let tokens = derive_tokens(&params);
    Some(Preset { name: name.into(), character: character.into(), params, tokens })
}

/// Every preset (drummer type by drummer, in Logic's order: by name).
pub fn presets() -> &'static [Preset] {
    static ALL: std::sync::OnceLock<Vec<Preset>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| DATA.lines().filter_map(parse).collect())
}

/// The presets of one drummer (its CharacterIdentifier), the pop-up's list.
pub fn presets_for(character: &str) -> impl Iterator<Item = &'static Preset> + '_ {
    presets().iter().filter(move |p| p.character == character)
}

impl Preset {
    /// A parameter's value as Logic writes it (e.g. "rComp" the complexity, 0..100).
    pub fn value(&self, key: &str) -> Option<f64> {
        self.params.iter().find(|x| x.0 == key).and_then(|x| x.1.parse().ok())
    }
}

/// A preset named `name` (any drummer's; see `preset_of`).
pub fn preset(name: &str) -> Option<&'static Preset> {
    presets().iter().find(|p| p.name == name)
}

/// The preset `name` of drummer `character`.
pub fn preset_of(character: &str, name: &str) -> Option<&'static Preset> {
    presets().iter().find(|p| p.name == name && p.character == character)
}

/// The memento's preset name ("PresetIdentifier": "<name>.dpst").
pub fn memento_preset(text: &str) -> Option<String> {
    let a = text.find("\"PresetIdentifier\":\"")? + 20;
    let e = text[a..].find(".dpst\"")?;
    Some(text[a..a + e].to_string())
}

/// Every `"key":<number>` in `text` with `value`.
fn set_number(text: &str, key: &str, value: &str) -> String {
    let pat = format!("\"{key}\":");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(a) = rest.find(&pat) {
        let v = a + pat.len();
        let n = rest[v..].find(|c: char| !(c.is_ascii_digit() || "+-.eE".contains(c))).unwrap_or(rest.len() - v);
        out.push_str(&rest[..v]);
        if n > 0 {
            out.push_str(value);
        }
        rest = &rest[v + n..];
    }
    out.push_str(rest);
    out
}

/// A `key=<type><length>,<text>…` token string with the `n` tokens in `tokens` replaced.
fn set_tokens(s: &str, tokens: &[(String, String)]) -> Option<String> {
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        let e = i + s[i..].find('=')?;
        let key = &s[i..e];
        let ty = s.get(e + 1..e + 2)?;
        let digits = s[e + 2..].find(|c: char| !c.is_ascii_digit())?;
        let len: usize = s[e + 2..e + 2 + digits].parse().ok()?;
        let v = e + 3 + digits;
        s.get(v..v + len)?;
        match tokens.iter().find(|t| t.0 == key).filter(|_| ty == "n") {
            Some((_, new)) => out.push_str(&format!("{key}=n{},{new}", new.len())),
            None => out.push_str(&s[i..v + len]),
        }
        i = v + len;
    }
    Some(out)
}

/// The JSON string value of `key` in `text`: its span (no escapes in these).
fn string_span(text: &str, key: &str) -> Option<(usize, usize)> {
    let a = text.find(&format!("\"{key}\":\""))? + key.len() + 4;
    Some((a, a + text[a..].find('"')?))
}

/// A region memento with preset `was` -> `now` (see the module notes); None if a part isn't found.
pub fn memento_preset_set(text: &str, was: &str, now: &Preset) -> Option<String> {
    let mut t = text.replace(&format!(" - {was}.dpst\""), &format!(" - {}.dpst\"", now.name)).replace(&format!("\"PresetIdentifier\":\"{was}.dpst\""), &format!("\"PresetIdentifier\":\"{}.dpst\"", now.name)).replace(&format!("\"Name\":\"{was}\""), &format!("\"Name\":\"{}\"", now.name));
    for (k, v) in &now.params {
        t = set_number(&t, k, v);
    }
    for key in ["regionStartParams", "regionEndParams", "lastGenerateMappedEditorValues"] {
        let (a, e) = string_span(&t, key)?;
        let s = set_tokens(&t[a..e], &now.tokens)?;
        t.replace_range(a..e, &s);
    }
    Some(t)
}

pub(crate) fn read(live: &[&Chunk], p: &mut Project) {
    for t in p.tracks.iter_mut().filter(|t| t.kind == crate::TrackKind::Drummer) {
        let Some(seq) = t.regions.iter().find_map(|r| r.source.and_then(|s| s.seq)) else { continue };
        let text = live.iter().filter(|c| is_memento(c.payload, seq)).last().and_then(|c| crate::morewrites::genm_text(c.payload));
        t.extra.drummer_preset = text.and_then(memento_preset);
    }
}

fn is_memento(pl: &[u8], seq: u32) -> bool {
    pl.len() > 0x24 && pl[8] == 0x17 && u32::from_le_bytes(pl[12..16].try_into().unwrap()) == seq >> 16
}

/// Writes a changed Session Player preset (N62).
pub(crate) fn pass(p: &Project, before: &Project, chunks: &[Chunk], e: &mut Edits, left: &mut Vec<String>) {
    for t in &p.tracks {
        let Some(b) = before_of(before, t) else { continue };
        let (Some(now), Some(was)) = (&t.extra.drummer_preset, &before.tracks[b].extra.drummer_preset) else { continue };
        if now == was {
            continue;
        }
        if preset(now).is_none() {
            left.push(format!("Session Player preset “{now}” of “{}” (its values aren't known)", t.name));
            continue;
        }
        let mut done = false;
        for seq in t.regions.iter().filter_map(|r| r.source.and_then(|s| s.seq)) {
            let Some(g) = last(chunks, "GenM", |c| is_memento(c.payload, seq)) else { continue };
            let pl = current(e, chunks, g).to_vec();
            // the drummer's own preset of that name (the memento's "<character> - <was>.dpst")
            let text = crate::morewrites::genm_text(&pl);
            let new = text.and_then(|x| presets().iter().find(|p| p.name == *now && x.contains(&format!("{} - {was}.dpst\"", p.character)))).or_else(|| preset(now));
            if let Some(text) = text.zip(new).and_then(|(x, new)| memento_preset_set(x, was, new)) {
                e.payload.insert(g, crate::morewrites::genm_with_text(&pl, &text));
                done = true;
            }
        }
        if let Some(i) = last(chunks, "GenM", |c| c.id == 0).filter(|_| done) {
            let pl = current(e, chunks, i).to_vec();
            if let Some(text) = crate::morewrites::genm_text(&pl) {
                let text = text.replacen("\"parametersWhereChangedAfterCharacterRecall\":false", "\"parametersWhereChangedAfterCharacterRecall\":true", 1);
                e.payload.insert(i, crate::morewrites::genm_with_text(&pl, &text));
            }
        }
        if !done {
            left.push(format!("Session Player preset of “{}”", t.name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generic(line_of: &Exact) -> Preset {
        let l = DATA.lines().find(|l| l.starts_with(&format!("{}\t{}\t", line_of.0, line_of.1))).unwrap();
        let (_, kv) = l.rsplit_once('\t').unwrap();
        let params: Vec<(String, String)> = kv.split(';').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let tokens = derive_tokens(&params);
        Preset { name: line_of.1.into(), character: line_of.0.into(), params, tokens }
    }

    #[test]
    fn all_presets_there() {
        let all = presets();
        assert_eq!(all.len(), 414);
        let n = |p: &str| all.iter().filter(|x| x.character.starts_with(p)).count();
        assert_eq!((n("Acoustic Drummer"), n("Electronic Drummer"), n("Percussion v2")), (260, 115, 39));
        assert!(presets_for("Acoustic Drummer - Pop Rock").count() >= 10);
        assert_eq!(preset_of("Acoustic Drummer - Retro Rock", "AM Gold").unwrap().value("rComp"), Some(51.356521606445312));
    }

    #[test]
    fn data_matches_the_three_saved_presets() {
        for x in EXACT {
            let g = generic(x);
            // same parameters; integers identical, floats to the data's 6 places
            let mut a: Vec<_> = g.params.clone();
            let mut b = owned(x.2);
            a.sort();
            b.sort();
            assert_eq!(a.len(), b.len(), "{}", x.1);
            for ((ka, va), (kb, vb)) in a.iter().zip(&b) {
                assert_eq!(ka, kb);
                let (fa, fb): (f64, f64) = (va.parse().unwrap(), vb.parse().unwrap());
                assert!((fa - fb).abs() < 1e-6, "{} {ka}: {va} vs {vb}", x.1);
                if !vb.contains('.') {
                    assert_eq!(va, vb);
                }
            }
            // the derived editor tokens: same keys, the same text (Echo Park's fillsAmount, 18.66 where
            // 18.665364 rounds to 18.67, and its systemVariation 2, are Logic's own rounding)
            let mut ta = g.tokens.clone();
            let mut tb = owned(x.3);
            ta.sort();
            tb.sort();
            assert_eq!(ta.len(), tb.len());
            for ((ka, va), (kb, vb)) in ta.iter().zip(&tb) {
                assert_eq!(ka, kb);
                let (fa, fb): (f64, f64) = (va.parse().unwrap(), vb.parse().unwrap());
                assert!((fa - fb).abs() < 0.0101, "{} {ka}: {va} vs {vb}", x.1);
            }
        }
    }
}
