//! Hydrogen import (File ▸ Import ▸ Hydrogen Song or Drum Kit…, Import…, or a file dropped on
//! the Tracks area): Hydrogen is the free drum machine most Linux musicians have used.
//! - A drum kit (`.h2drumkit`, a tar or tar.gz archive, or a kit folder's `drumkit.xml`): a new
//!   Drum Machine Designer track with a pad per kit piece. An archive is unpacked to
//!   ~/.local/share/bramble-studio/hydrogen-kits/ first, so the pads keep their samples.
//! - A song (`.h2song`): the same kind of track with the song's kit, and one MIDI region with the
//!   song's pattern sequence played out, at the playhead's bar; an empty project takes its tempo.
//!
//! Each kit piece plays on its Hydrogen MIDI note (Instrument ▸ MIDI out note), else General MIDI
//! order from C1 (36), as Hydrogen sends them. A piece with velocity layers gets its loudest
//! layer's sample. Hydrogen counts 48 ticks to a quarter note.

use std::path::{Path, PathBuf};

use crate::app::App;

pub const EXTENSIONS: &[&str] = &["h2song", "h2drumkit"];
const H2_PPQ: u32 = 48;

/// An XML element: its name, text and children (attributes aren't used by Hydrogen's files).
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub text: String,
    pub children: Vec<Node>,
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }
    fn text_of(&self, name: &str) -> Option<&str> {
        self.child(name).map(|c| c.text.trim())
    }
    fn num(&self, name: &str) -> Option<f64> {
        self.text_of(name)?.parse().ok()
    }
}

pub fn parse_xml(text: &str) -> Option<Node> {
    use quick_xml::events::Event;
    let mut r = quick_xml::Reader::from_str(text);
    let mut stack: Vec<Node> = vec![Node::default()];
    loop {
        match r.read_event().ok()? {
            Event::Start(e) => stack.push(Node { name: e.local_name().as_ref().to_string(), ..Default::default() }),
            Event::Empty(e) => {
                let n = Node { name: e.local_name().as_ref().to_string(), ..Default::default() };
                stack.last_mut()?.children.push(n);
            }
            Event::Text(t) => {
                let s: &str = &t;
                let s = quick_xml::escape::unescape(s).map(|c| c.into_owned()).unwrap_or_else(|_| s.to_string());
                stack.last_mut()?.text += &s;
            }
            Event::CData(t) => stack.last_mut()?.text += &t,
            Event::GeneralRef(e) => {
                let s = match e.resolve_char_ref() {
                    Ok(Some(c)) => c.to_string(),
                    _ => quick_xml::escape::unescape(&format!("&{};", &*e)).map(|c| c.into_owned()).unwrap_or_default(),
                };
                stack.last_mut()?.text += &s;
            }
            Event::End(_) => {
                let n = stack.pop()?;
                stack.last_mut()?.children.push(n);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    stack.pop()?.children.into_iter().next()
}

/// One kit piece: Hydrogen's id, name, MIDI note and the sample it plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub id: i64,
    pub name: String,
    pub note: u8,
    pub file: Option<PathBuf>,
}

/// The sample a piece plays: its loudest velocity layer (Hydrogen 0.9.7+ puts the layers in an
/// `instrumentComponent`; older files have them, or a lone `filename`, on the instrument).
fn sample_of(inst: &Node, kit_dir: Option<&Path>) -> Option<PathBuf> {
    let mut layers: Vec<&Node> = inst.all("layer").collect();
    for c in inst.all("instrumentComponent") {
        layers.extend(c.all("layer"));
    }
    let name = layers.iter().max_by(|a, b| a.num("max").unwrap_or(1.0).total_cmp(&b.num("max").unwrap_or(1.0))).and_then(|l| l.text_of("filename")).or_else(|| inst.text_of("filename")).filter(|s| !s.is_empty())?;
    let p = PathBuf::from(name);
    if p.is_absolute() {
        return Some(p);
    }
    Some(kit_dir.map_or(p.clone(), |d| d.join(&p)))
}

/// The pieces of an `instrumentList`, each on its own note.
fn pieces(list: &Node, kit_dir: &dyn Fn(&Node) -> Option<PathBuf>) -> Vec<Piece> {
    let mut used = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for (i, inst) in list.all("instrument").enumerate() {
        let want = inst.num("midiOutNote").map(|n| n as i64).filter(|n| (0..128).contains(n)).unwrap_or(36 + i as i64).clamp(0, 127) as u8;
        // (two pieces on one note: the next free one)
        let mut note = want;
        while used.contains(&note) && note < 127 {
            note += 1;
        }
        used.insert(note);
        let dir = kit_dir(inst);
        out.push(Piece { id: inst.num("id").map_or(i as i64, |n| n as i64), name: inst.text_of("name").unwrap_or("").to_string(), note, file: sample_of(inst, dir.as_deref()) });
    }
    out
}

/// A drum kit read from its `drumkit.xml`.
#[derive(Clone, Debug)]
pub struct Kit {
    pub name: String,
    pub pieces: Vec<Piece>,
}

pub fn read_kit(xml: &Path) -> Result<Kit, String> {
    let text = std::fs::read_to_string(xml).map_err(|e| e.to_string())?;
    let root = parse_xml(&text).ok_or("not an XML file")?;
    if root.name != "drumkit_info" {
        return Err("not a Hydrogen drum kit (no drumkit_info)".into());
    }
    let dir = xml.parent().map(Path::to_path_buf);
    let list = root.child("instrumentList").ok_or("the kit lists no instruments")?;
    Ok(Kit { name: root.text_of("name").unwrap_or("Hydrogen Kit").to_string(), pieces: pieces(list, &|_| dir.clone()) })
}

/// Where Hydrogen keeps installed kits, to find a song's kit by name.
fn kit_folders() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        v.push(h.join(".hydrogen/data/drumkits"));
        v.push(h.join(".local/share/hydrogen/drumkits"));
    }
    v.push(crate::soundlib::user_dir("hydrogen-kits"));
    v.extend(["/usr/share/hydrogen/data/drumkits", "/usr/local/share/hydrogen/data/drumkits"].map(PathBuf::from));
    v
}

/// A song: name, tempo, kit pieces, patterns (name, length in Hydrogen ticks, notes as (tick,
/// piece id, velocity 0..1, length in ticks or -1)) and the sequence of pattern columns.
#[derive(Clone, Debug)]
pub struct Song {
    pub name: String,
    pub bpm: f64,
    pub pieces: Vec<Piece>,
    pub patterns: Vec<(String, u32, Vec<(u32, i64, f64, i64)>)>,
    pub sequence: Vec<Vec<String>>,
}

pub fn read_song(path: &Path) -> Result<Song, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let root = parse_xml(&text).ok_or("not an XML file")?;
    if root.name != "song" {
        return Err("not a Hydrogen song".into());
    }
    let song_dir = path.parent().map(Path::to_path_buf);
    let kit_named = |name: &str| kit_folders().into_iter().map(|d| d.join(name)).find(|d| d.is_dir());
    let list = root.child("instrumentList").ok_or("the song lists no instruments")?;
    let pieces = pieces(list, &|inst: &Node| {
        // (the piece's kit: by path, else by name in Hydrogen's kit folders, else beside the song)
        inst.text_of("drumkitPath").map(PathBuf::from).filter(|d| d.is_dir()).or_else(|| inst.text_of("drumkit").and_then(kit_named)).or_else(|| root.text_of("lastLoadedDrumkit").map(PathBuf::from).filter(|d| d.is_dir())).or_else(|| song_dir.clone())
    });
    let mut patterns = Vec::new();
    for p in root.child("patternList").map(|l| l.all("pattern").collect::<Vec<_>>()).unwrap_or_default() {
        let size = p.num("size").unwrap_or(192.0).max(1.0) as u32;
        let mut notes = Vec::new();
        for n in p.child("noteList").map(|l| l.all("note").collect::<Vec<_>>()).unwrap_or_default() {
            let (Some(pos), Some(inst)) = (n.num("position"), n.num("instrument")) else { continue };
            notes.push((pos as u32, inst as i64, n.num("velocity").unwrap_or(0.8).clamp(0.0, 1.0), n.num("length").map_or(-1, |l| l as i64)));
        }
        patterns.push((p.text_of("name").unwrap_or("").to_string(), size, notes));
    }
    let sequence: Vec<Vec<String>> = root.child("patternSequence").map(|s| s.all("group").map(|g| g.all("patternID").map(|x| x.text.trim().to_string()).collect()).collect()).unwrap_or_default();
    Ok(Song { name: root.text_of("name").filter(|s| !s.is_empty() && *s != "Untitled Song").map(str::to_string).unwrap_or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()), bpm: root.num("bpm").unwrap_or(120.0), pieces, patterns, sequence })
}

/// The song's pattern sequence played out: (notes in Studio ticks from 0, total length). Each
/// column is as long as its longest pattern (Hydrogen's rule); an empty column a 4/4 bar.
pub fn song_notes(s: &Song) -> (Vec<lg_core::events::Note>, u32) {
    let k = lg_core::events::PPQ / H2_PPQ;
    let mut out = Vec::new();
    let mut at = 0u32;
    for col in &s.sequence {
        let pats: Vec<&(String, u32, Vec<(u32, i64, f64, i64)>)> = col.iter().filter_map(|n| s.patterns.iter().find(|p| &p.0 == n)).collect();
        let len = pats.iter().map(|p| p.1).max().unwrap_or(4 * H2_PPQ);
        for p in pats {
            for &(pos, id, vel, nlen) in &p.2 {
                // (Hydrogen plays a pattern's notes only within its own length)
                if pos >= p.1 || pos >= len {
                    continue;
                }
                let Some(piece) = s.pieces.iter().find(|x| x.id == id) else { continue };
                let ticks = if nlen > 0 { nlen as u32 * k } else { k * H2_PPQ / 4 };
                out.push(lg_core::events::Note { channel: 9, pitch: piece.note, velocity: ((vel * 127.0).round() as u8).max(1), pos: at + pos * k, len: ticks, muted: false });
            }
        }
        at += len * k;
    }
    out.sort_by_key(|n| (n.pos, n.pitch));
    (out, at)
}

/// Unpacks an `.h2drumkit` (tar, gzip'd or not) into Bramble's Hydrogen kit folder; the
/// `drumkit.xml` inside.
fn unpack(path: &Path) -> Result<PathBuf, String> {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "kit".into());
    let dest = crate::soundlib::user_dir("hydrogen-kits").join(&stem);
    let _ = std::fs::create_dir_all(&dest);
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let gz = data.starts_with(&[0x1f, 0x8b]);
    let res = if gz { tar::Archive::new(flate2::read::GzDecoder::new(&data[..])).unpack(&dest) } else { tar::Archive::new(&data[..]).unpack(&dest) };
    res.map_err(|e| format!("couldn't unpack the kit: {e}"))?;
    find_kit_xml(&dest, 0).ok_or_else(|| "no drumkit.xml in the archive".into())
}

fn find_kit_xml(dir: &Path, depth: u32) -> Option<PathBuf> {
    let x = dir.join("drumkit.xml");
    if x.is_file() {
        return Some(x);
    }
    if depth > 3 {
        return None;
    }
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).find_map(|p| find_kit_xml(&p, depth + 1))
}

/// Is this a file the Hydrogen import takes?
pub fn wants(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    EXTENSIONS.contains(&ext.as_str()) || path.file_name().is_some_and(|n| n == "drumkit.xml")
}

/// A new Drum Machine Designer track with the pieces on pads (and a region of `notes`, when
/// there are any, at `at`). The new track's index.
fn add_track(app: &mut App, name: &str, pieces: &[Piece], notes: Vec<lg_core::events::Note>, length: u32, at: u32) -> Option<usize> {
    let pads: Vec<(u8, PathBuf)> = pieces.iter().filter_map(|p| p.file.clone().filter(|f| f.is_file()).map(|f| (p.note, f))).collect();
    let p = app.project.as_mut()?;
    let row = p.tracks.len() as u32 + 1;
    let mut regions = Vec::new();
    if !notes.is_empty() {
        let notes = notes.into_iter().map(|mut n| {
            n.pos += at;
            n
        }).collect();
        regions.push(lg_core::Region { name: name.to_string(), start: at, length: length.max(1), notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
    }
    p.tracks.push(lg_core::Track { name: name.to_string(), kind: lg_core::TrackKind::Instrument, channel: 0, row, regions, volume_db: 0.0, pan: 0.0, mute: false, solo: false, plugins: Vec::new(), automation: Vec::new(), extra: Default::default() });
    let t = p.tracks.len() - 1;
    let mut next = p.tracks.iter().map(|t| t.extra.id).max().unwrap_or(0);
    lg_core::arrange::assign_ids(&mut p.tracks, &mut next);
    app.programs.push(0);
    app.instrument_choice.insert(t, crate::soundlib::sampler_choice("Drum Machine Designer", &pads));
    Some(t)
}

/// Imports a Hydrogen song or kit; false when it isn't one.
pub fn import(app: &mut App, path: &Path) -> bool {
    if !wants(path) {
        return false;
    }
    let bar = app.bar_ticks();
    let at = ((app.position() as u32) / bar) * bar;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "h2song" {
        let s = match read_song(path) {
            Ok(s) => s,
            Err(e) => {
                app.tell(format!("Couldn't read that Hydrogen song: {e}"));
                return true;
            }
        };
        let (notes, length) = song_notes(&s);
        let missing = s.pieces.iter().filter(|p| p.file.as_ref().is_none_or(|f| !f.is_file())).count();
        // (an empty project takes the song's tempo)
        let empty = app.project.as_ref().is_some_and(|p| p.tracks.iter().all(|t| t.regions.is_empty()));
        app.checkpoint("Import Hydrogen Song");
        if empty {
            if let Some(p) = app.project.as_mut() {
                p.tempo = s.bpm;
                p.tempo_map = vec![(0, s.bpm)];
            }
        }
        let Some(t) = add_track(app, &s.name, &s.pieces, notes, length.div_ceil(bar).max(1) * bar, at) else { return true };
        app.selected_track = Some(t);
        app.after_edit();
        app.load_engine();
        app.tell(if missing > 0 { format!("Imported “{}”: {missing} of {} kit pieces have no sample here (install its kit in Hydrogen, or import the .h2drumkit)", s.name, s.pieces.len()) } else { format!("Imported “{}”", s.name) });
        return true;
    }
    let xml = if ext == "h2drumkit" {
        match unpack(path) {
            Ok(x) => x,
            Err(e) => {
                app.tell(e);
                return true;
            }
        }
    } else {
        path.to_path_buf()
    };
    match read_kit(&xml) {
        Ok(k) => {
            app.checkpoint("Import Hydrogen Drum Kit");
            let Some(t) = add_track(app, &k.name, &k.pieces, Vec::new(), 0, at) else { return true };
            app.selected_track = Some(t);
            app.after_edit();
            app.load_engine();
            app.tell(format!("Imported the “{}” kit: {} pads", k.name, k.pieces.iter().filter(|p| p.file.as_ref().is_some_and(|f| f.is_file())).count()));
        }
        Err(e) => app.tell(format!("Couldn't read that Hydrogen kit: {e}")),
    }
    true
}

/// File ▸ Import ▸ Hydrogen Song or Drum Kit…
pub fn import_dialog(app: &mut App) {
    if let Some(f) = kn_ui::files::FileDialog::new().set_title("Import Hydrogen Song or Drum Kit").add_filter("Hydrogen songs and kits", &["h2song", "h2drumkit", "xml"]).pick_file() {
        if !import(app, &f) {
            app.tell("That isn't a Hydrogen song (.h2song) or kit (.h2drumkit, drumkit.xml)");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bramble-h2-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn wav(p: &Path) {
        // a short, valid 16-bit mono WAV
        let n = 64u32;
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + n * 2).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(44100u32.to_le_bytes());
        b.extend((44100u32 * 2).to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend((n * 2).to_le_bytes());
        b.extend(std::iter::repeat_n(0u8, n as usize * 2));
        std::fs::write(p, b).unwrap();
    }

    const KIT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<drumkit_info xmlns="http://www.hydrogen-music.org/drumkit">
 <name>Test Kit &amp; Co</name>
 <author>Bramble</author>
 <instrumentList>
  <instrument><id>0</id><name>Kick</name><midiOutNote>36</midiOutNote>
   <instrumentComponent><component_id>0</component_id>
    <layer><filename>kick_soft.wav</filename><min>0</min><max>0.5</max></layer>
    <layer><filename>kick_hard.wav</filename><min>0.5</min><max>1</max></layer>
   </instrumentComponent>
  </instrument>
  <instrument><id>1</id><name>Snare</name><midiOutNote>38</midiOutNote>
   <layer><filename>snare.wav</filename><min>0</min><max>1</max></layer>
  </instrument>
  <instrument><id>2</id><name>Hat</name>
   <filename>hat.wav</filename>
  </instrument>
 </instrumentList>
</drumkit_info>"#;

    #[test]
    fn a_kit_reads_its_pieces_notes_and_loudest_layers() {
        let d = dir("kit");
        std::fs::write(d.join("drumkit.xml"), KIT).unwrap();
        let k = read_kit(&d.join("drumkit.xml")).unwrap();
        assert_eq!(k.name, "Test Kit & Co");
        assert_eq!(k.pieces.iter().map(|p| (p.name.as_str(), p.note)).collect::<Vec<_>>(), [("Kick", 36), ("Snare", 38), ("Hat", 38 + 1)]);
        assert_eq!(k.pieces[0].file.as_deref(), Some(d.join("kick_hard.wav").as_path()));
        assert_eq!(k.pieces[2].file.as_deref(), Some(d.join("hat.wav").as_path()));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_song_plays_its_pattern_sequence() {
        let d = dir("song");
        let song = r#"<?xml version="1.0" encoding="UTF-8"?>
<song><version>1.2.3</version><bpm>96</bpm><name>Groove</name>
 <instrumentList>
  <instrument><id>0</id><name>Kick</name><midiOutNote>36</midiOutNote><layer><filename>k.wav</filename><max>1</max></layer></instrument>
  <instrument><id>1</id><name>Snare</name><midiOutNote>38</midiOutNote><layer><filename>s.wav</filename><max>1</max></layer></instrument>
 </instrumentList>
 <patternList>
  <pattern><name>Beat</name><size>192</size><noteList>
   <note><position>0</position><velocity>1</velocity><instrument>0</instrument><length>-1</length></note>
   <note><position>48</position><velocity>0.5</velocity><instrument>1</instrument><length>-1</length></note>
  </noteList></pattern>
  <pattern><name>Half</name><size>96</size><noteList>
   <note><position>0</position><velocity>0.8</velocity><instrument>1</instrument><length>-1</length></note>
   <note><position>100</position><velocity>0.8</velocity><instrument>1</instrument><length>-1</length></note>
  </noteList></pattern>
 </patternList>
 <patternSequence>
  <group><patternID>Beat</patternID></group>
  <group><patternID>Half</patternID></group>
  <group><patternID>Beat</patternID><patternID>Half</patternID></group>
 </patternSequence>
</song>"#;
        std::fs::write(d.join("g.h2song"), song).unwrap();
        let s = read_song(&d.join("g.h2song")).unwrap();
        assert_eq!((s.name.as_str(), s.bpm, s.patterns.len(), s.sequence.len()), ("Groove", 96.0, 2, 3));
        let (notes, len) = song_notes(&s);
        let q = lg_core::events::PPQ;
        // columns: a bar (4 quarters), half a bar (2), a bar (the longest pattern in it)
        assert_eq!(len, 10 * q);
        let got: Vec<(u32, u8, u8)> = notes.iter().map(|n| (n.pos, n.pitch, n.velocity)).collect();
        // (the Half pattern's note past its own length is dropped)
        assert_eq!(got, [(0, 36, 127), (q, 38, 64), (4 * q, 38, 102), (6 * q, 36, 127), (6 * q, 38, 102), (7 * q, 38, 64)]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn importing_a_kit_archive_and_a_song_makes_drum_machine_tracks() {
        let d = dir("import");
        // an .h2drumkit: a gzip'd tar with the kit in a folder
        let kit = d.join("Kit Folder");
        std::fs::create_dir_all(&kit).unwrap();
        std::fs::write(kit.join("drumkit.xml"), KIT).unwrap();
        for f in ["kick_hard.wav", "kick_soft.wav", "snare.wav", "hat.wav"] {
            wav(&kit.join(f));
        }
        let archive = d.join("TestKit.h2drumkit");
        {
            let gz = flate2::write::GzEncoder::new(std::fs::File::create(&archive).unwrap(), flate2::Compression::fast());
            let mut t = tar::Builder::new(gz);
            t.append_dir_all("Test Kit", &kit).unwrap();
            t.into_inner().unwrap().finish().unwrap();
        }
        // SAFETY: the test owns this process's XDG_DATA_HOME for the kit folder
        unsafe { std::env::set_var("XDG_DATA_HOME", d.join("data")) };
        let mut app = crate::tm::test_app();
        let n = app.project.as_ref().unwrap().tracks.len();
        assert!(import(&mut app, &archive));
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.tracks.len(), n + 1);
        assert_eq!(p.tracks[n].name, "Test Kit & Co");
        let choice = app.instrument_choice.get(&n).cloned().unwrap();
        assert_eq!(crate::soundlib::plugin_of(&choice), "Drum Machine Designer");
        let pads = crate::soundlib::pads_of(&choice);
        assert_eq!(pads.iter().map(|p| p.0).collect::<Vec<_>>(), [36, 38, 39]);
        assert!(pads.iter().all(|p| p.1.starts_with(d.join("data/bramble-studio/hydrogen-kits")) && p.1.is_file()));
        // a song using the kit by folder: a region of its sequence on a new track
        let song = format!(r#"<song><bpm>100</bpm><name>Song</name><instrumentList><instrument><id>0</id><name>Kick</name><drumkitPath>{}</drumkitPath><midiOutNote>36</midiOutNote><layer><filename>kick_hard.wav</filename><max>1</max></layer></instrument></instrumentList><patternList><pattern><name>A</name><size>192</size><noteList><note><position>0</position><velocity>1</velocity><instrument>0</instrument></note></noteList></pattern></patternList><patternSequence><group><patternID>A</patternID></group><group><patternID>A</patternID></group></patternSequence></song>"#, kit.display());
        std::fs::write(d.join("s.h2song"), song).unwrap();
        assert!(import(&mut app, &d.join("s.h2song")));
        let p = app.project.as_ref().unwrap();
        let t = &p.tracks[n + 1];
        assert_eq!((t.name.as_str(), t.regions.len(), t.regions[0].notes.len()), ("Song", 1, 2));
        assert!(!import(&mut app, &d.join("other.wav")), "not Hydrogen");
        let _ = std::fs::remove_dir_all(d);
    }
}
