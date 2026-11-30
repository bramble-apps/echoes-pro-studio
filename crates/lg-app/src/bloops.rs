//! Bramble Loops: the free loop library (Groove MIDI drum loops, Sonic Pi, Freesound CC0 / CC-BY
//! loops, Tidal Clean-Samples one-shots), installed with the instruments in `<sounds>/loops`
//! (crates/lg-sounds/fetch.sh; audio as Ogg Vorbis). `$BRAMBLE_LOOPS` (or
//! `~/.local/share/bramble-studio/loops`) can add a further folder with its own index.
//! Each folder has a `loops.tsv` index (file, name, kind, bpm, key, bars, tags, pack, source)
//! that gives the Browser its tempo, key, length and tags without opening the files.

use crate::soundlib::{self as sl, Item, Kind, LoopType, GENRES, INSTRUMENTS, PAIRS};
use std::path::{Path, PathBuf};

/// The folders that hold a loop index, the sound library's first.
pub fn dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(r) = lg_sounds::root() {
        v.push(r.join("loops"));
    }
    if let Some(d) = std::env::var_os("BRAMBLE_LOOPS").filter(|d| !d.is_empty()) {
        v.push(PathBuf::from(d));
    } else if let Some(d) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))) {
        v.push(d.join("bramble-studio/loops"));
    }
    v.retain(|d| d.join("loops.tsv").is_file());
    v.dedup();
    v
}

/// Every loop and one-shot of the installed Bramble Loops.
pub fn items() -> Vec<Item> {
    dirs().iter().flat_map(|d| std::fs::read_to_string(d.join("loops.tsv")).map(|t| parse(d, &t)).unwrap_or_default()).collect()
}

/// A key cell ("F#", "Am") as (root, minor).
pub fn parse_key(k: &str) -> Option<(String, bool)> {
    let k = k.trim();
    let mut c = k.chars();
    let first = c.next().filter(|f| ('A'..='G').contains(f))?;
    let mut root = first.to_string();
    let rest = c.as_str();
    let rest = match rest.chars().next() {
        Some(a @ ('#' | 'b')) => {
            root.push(a);
            &rest[1..]
        }
        _ => rest,
    };
    match rest {
        "" => Some((root, false)),
        "m" | "min" | " minor" => Some((root, true)),
        " major" | "maj" => Some((root, false)),
        _ => None,
    }
}

/// The Browser's tags for an index row's tag list (`;`-separated words) and name: exact tag
/// names first (an instrument's family tag too), then what the words suggest.
pub fn tags_for(list: &str, name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |t: &str, out: &mut Vec<String>| {
        if !out.iter().any(|x| x == t) && !sl::pair_of(t).is_some_and(|p| out.iter().any(|x| x == p)) {
            out.push(t.to_string());
        }
    };
    for w in list.split(';').map(str::trim).filter(|w| !w.is_empty()) {
        if let Some((m, _)) = INSTRUMENTS.iter().find(|(m, subs)| *m == w || subs.contains(&w)) {
            add(m, &mut out);
            if *m != w {
                add(w, &mut out);
            }
        } else if GENRES.iter().any(|(g, _)| *g == w) || PAIRS.iter().any(|(a, b)| *a == w || *b == w) {
            add(w, &mut out);
        }
    }
    for t in sl::infer_tags(&format!("{} {name}", list.replace(';', " "))) {
        add(&t, &mut out);
    }
    out
}

/// The items of one index (`dir` holds the files it names).
pub fn parse(dir: &Path, text: &str) -> Vec<Item> {
    let mut lines = text.lines();
    let Some(head) = lines.next() else { return Vec::new() };
    let col: Vec<&str> = head.split('\t').collect();
    let at = |name: &str| col.iter().position(|c| *c == name);
    let (Some(fi), Some(ni)) = (at("file"), at("name")) else { return Vec::new() };
    let (ki, bi, kyi, bai, ti, pi) = (at("kind"), at("bpm"), at("key"), at("bars"), at("tags"), at("pack"));
    let mut out = Vec::new();
    for l in lines {
        let c: Vec<&str> = l.split('\t').collect();
        let get = |i: Option<usize>| i.and_then(|i| c.get(i)).copied().unwrap_or("").trim();
        let file = get(Some(fi));
        if file.is_empty() || file.contains("..") {
            continue;
        }
        let path = dir.join(file);
        let name = get(Some(ni)).to_string();
        let midi = sl::is_midi(&path);
        let oneshot = get(ki) == "oneshot";
        let tags = tags_for(get(ti), &name);
        let key = if oneshot { None } else { parse_key(get(kyi)) };
        let pack = get(pi);
        let mut it = Item {
            id: path.display().to_string(),
            category: tags.iter().find(|t| INSTRUMENTS.iter().any(|(m, _)| m == *t)).cloned().unwrap_or_default(),
            name,
            kind: if oneshot { Kind::OneShot } else { Kind::Loop },
            loop_type: if midi { LoopType::Midi } else { LoopType::Audio },
            path: Some(path),
            tags,
            groups: Vec::new(),
            pack: if pack.is_empty() { "Bramble Loops".into() } else { pack.to_string() },
            user: false,
            bpm: if oneshot { None } else { get(bi).parse::<f64>().ok().filter(|b| (30.0..=300.0).contains(b)) },
            minor: key.as_ref().is_some_and(|k| k.1),
            key: key.map(|k| k.0),
            bars: if oneshot { None } else { get(bai).parse::<u32>().ok().filter(|&b| b > 0) },
            seconds: None,
            location: None,
        };
        sl::fill_groups(&mut it);
        out.push(it);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = "file\tname\tkind\tbpm\tkey\tbars\ttags\tpack\tsource\n\
groove/funk/Funk_Beat_01.mid\tFunk Beat 01 (Drummer 1)\tloop\t92\t\t4\tDrums;Drum Kit;Acoustic;Funk;Part;Grooving\tGroove MIDI\tGroove MIDI Dataset\n\
freesound/Bass/Deep_1.flac\tDeep Bass 1\tloop\t124\tF#m\t2\tBass;House;Techno;dark\tFreesound Loops\tFreesound 1 by x (CC-BY 3.0)\n\
samples/Ukulele/u1.flac\tUkulele u1\toneshot\t\t\t\tGuitar;Acoustic Guitar;Acoustic;Single\tTidal Clean Samples\tx (CC0 1.0)\n\
../evil.flac\tEvil\tloop\t120\t\t\t\t\t\n";

    #[test]
    fn index_rows_become_tagged_loops() {
        let v = parse(Path::new("/l"), INDEX);
        assert_eq!(v.len(), 3);
        let g = &v[0];
        assert_eq!((g.kind, g.loop_type, g.bpm, g.bars, g.key.as_deref()), (Kind::Loop, LoopType::Midi, Some(92.0), Some(4), None));
        assert_eq!(g.type_tag(), "MIDI Loop");
        for t in ["Drums", "Drum Kit", "Acoustic", "Funk", "Part", "Grooving"] {
            assert!(g.tags.iter().any(|x| x == t), "{t} in {:?}", g.tags);
        }
        assert_eq!((g.category.as_str(), g.pack.as_str()), ("Drums", "Groove MIDI"));
        assert!(g.groups.contains(&("Tempo".into(), "Medium".into())) && g.groups.contains(&("Length".into(), "4 Bars".into())));
        let b = &v[1];
        assert_eq!((b.loop_type, b.key.as_deref(), b.minor, b.category.as_str()), (LoopType::Audio, Some("F#"), true, "Bass"));
        assert!(b.tags.iter().any(|t| t == "House") && b.tags.iter().any(|t| t == "Techno"));
        assert!(b.groups.contains(&("Tonality".into(), "Minor".into())));
        let u = &v[2];
        assert_eq!((u.kind, u.bpm, u.category.as_str()), (Kind::OneShot, None, "Guitar"));
        assert_eq!(u.type_tag(), "One-Shot");
        assert_eq!(u.path.as_deref(), Some(Path::new("/l/samples/Ukulele/u1.flac")));
    }

    #[test]
    fn keys_parse() {
        assert_eq!(parse_key("C"), Some(("C".into(), false)));
        assert_eq!(parse_key("Bbm"), Some(("Bb".into(), true)));
        assert_eq!(parse_key("G minor"), Some(("G".into(), true)));
        assert_eq!(parse_key(""), None);
        assert_eq!(parse_key("H"), None);
    }
}
