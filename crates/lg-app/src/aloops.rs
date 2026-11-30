//! Apple Loops played as Logic plays them, from the user's own loop files (Studio ships none).
//!
//! - A loop's metadata (lg-audio apple_loop: beats, key, scale, slice markers, tags) is read
//!   once per file and kept here.
//! - An audio Apple Loop region with Flex (Follow Tempo) on puts each of the loop's beats on a
//!   project beat, following tempo changes and the tempo track, stretched by slicing at the
//!   file's own markers (else detected transients); its Pitch Source Key Signature moves it to
//!   the key at each bar (the nearer way), plus the region's Transpose and Fine Tune. Drums and
//!   other unpitched loops don't follow keys; one-shots play as they are.
//! - Project Settings ▸ Audio ▸ General ▸ Apple Loops: High quality picks the stretching:
//!   on, percussive loops play Rhythmic (slices with their decays filling the gaps) and tonal
//!   loops through the phase vocoder; off, every loop plays its slices unstretched (Slicing).
//!   Projects last saved by a Logic older than 10.4 open with it off. (Logic's own algorithms
//!   aren't public: the sound is Studio's, not bit-for-bit Logic's.)
//! - Live Loops cells holding an Apple Loop play the same way at the project tempo and key.

use crate::app::App;
use lg_audio::apple_loop::{self as al, LoopInfo, Quality};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The Project Settings row (projsettings.rs ROWS).
pub const HQ_KEY: &str = "Audio / General / Apple Loops: High quality";
/// Set once an opened project's Logic version was checked (so turning High quality back on in
/// an older project sticks).
const CHECKED: &str = "State / Apple Loops / Version checked";

type Cache = Mutex<HashMap<PathBuf, (Option<std::time::SystemTime>, Option<Arc<LoopInfo>>)>>;

fn cache() -> &'static Cache {
    static C: OnceLock<Cache> = OnceLock::new();
    C.get_or_init(Default::default)
}

fn loop_ext(path: &Path) -> bool {
    matches!(path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(), Some("caf" | "aif" | "aiff" | "aifc"))
}

/// The file's Apple Loop metadata (None: not an Apple Loop). Read once while the file is
/// unchanged.
pub fn info(path: &Path) -> Option<Arc<LoopInfo>> {
    if !loop_ext(path) {
        return None;
    }
    let stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    if let Some((s, v)) = cache().lock().ok()?.get(path)
        && *s == stamp
    {
        return v.clone();
    }
    let v = al::read(path).map(Arc::new);
    if let Ok(mut c) = cache().lock() {
        c.insert(path.to_path_buf(), (stamp, v.clone()));
    }
    v
}

/// A looped Apple Loop's metadata (not one-shots).
pub fn looped(path: &Path) -> Option<Arc<LoopInfo>> {
    info(path).filter(|i| i.looped)
}

pub fn quality(app: &App) -> Quality {
    if app.proj.on(HQ_KEY) { Quality::High } else { Quality::Legacy }
}

// ---- decoding

/// A CAF file as stereo samples at the engine's rate (None: not CAF, or not decodable).
pub fn load_caf(path: &Path) -> Option<Vec<f32>> {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("caf")) {
        return None;
    }
    let a = lg_audio::caf::read(path).ok()?;
    Some(to_engine(&a))
}

/// Stereo at the engine's rate.
pub fn to_engine(a: &lg_audio::AudioFile) -> Vec<f32> {
    if crate::audio::rate() == 48_000 {
        return a.stereo_48k();
    }
    let ratio = a.rate as f64 / crate::audio::rate() as f64;
    let n = (a.frames() as f64 / ratio) as usize;
    let mut out = Vec::with_capacity(n * 2);
    for k in 0..n {
        let s = k as f64 * ratio;
        let i = s as usize;
        let t = (s - i as f64) as f32;
        for c in 0..2 {
            let x = a.at(i, c);
            let y = if i + 1 < a.frames() { a.at(i + 1, c) } else { x };
            out.push(x + (y - x) * t);
        }
    }
    out
}

/// The rate a file's samples are rendered at for regions: CAF files are decoded to the engine's
/// rate (audio::load_audio), WAV and AIFF at their own.
fn render_rate(path: &Path, info: &LoopInfo) -> f64 {
    if info.container == al::Container::Caf { crate::audio::rate() as f64 } else { info.rate }
}

// ---- older projects

/// The Logic version (major, minor) that last saved a .logicx package (its
/// ProjectInformation.plist "LastSavedFrom": "Logic Pro X 10.0.5 (3130.8)").
pub fn saved_by(project: &Path) -> Option<(u32, u32)> {
    let b = std::fs::read(project.join("Resources/ProjectInformation.plist")).ok()?;
    version_in(&b)
}

/// The first "Logic Pro … N.N" version in `b`.
pub fn version_in(b: &[u8]) -> Option<(u32, u32)> {
    let at = b.windows(9).position(|w| w == b"Logic Pro")?;
    let s = String::from_utf8_lossy(&b[at..(at + 64).min(b.len())]).to_string();
    let d = s.find(|c: char| c.is_ascii_digit())?;
    let mut it = s[d..].split(|c: char| !c.is_ascii_digit());
    let major = it.next()?.parse().ok()?;
    let minor = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    Some((major, minor))
}

/// A project opened: one last saved by Logic before 10.4 plays its Apple Loops the older way
/// (High quality off), once; the user's choice afterwards is kept.
pub fn after_open(app: &mut App) {
    if app.proj.0.contains_key(CHECKED) {
        return;
    }
    let Some(path) = app.project.as_ref().map(|p| p.path.clone()) else { return };
    if !path.is_dir() {
        return;
    }
    if let Some(v) = saved_by(&path) {
        if v < (10, 4) {
            app.proj.0.insert(HQ_KEY.to_string(), "0".into());
        }
        app.proj.0.insert(CHECKED.to_string(), "1".into());
    }
}

// ---- regions

/// How an Apple Loop region plays beyond its flex: the file's markers and the pitch moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    /// The loop's slice markers (frames at `loop_rate`).
    pub markers: Vec<u64>,
    pub loop_rate: f64,
    /// (seconds from the region's start, cents) from there on.
    pub pitch: Vec<(f64, f64)>,
}

impl Play {
    /// The markers as frames of the region's part (samples at `rate`, from `offset`).
    pub fn markers_at(&self, rate: u32, offset: usize) -> Vec<usize> {
        let k = rate as f64 / self.loop_rate.max(1.0);
        self.markers.iter().map(|&m| (m as f64 * k).round() as usize).filter(|&m| m > offset).map(|m| m - offset).collect()
    }

    /// The pitch moves on rendered samples.
    pub fn apply_pitch(&self, data: &mut Vec<f32>, channels: usize, rate: u32) {
        let c = channels.max(1);
        let frames = data.len() / c;
        if self.pitch.iter().all(|p| p.1.abs() < 0.5) {
            return;
        }
        let mut out = Vec::with_capacity(data.len());
        for (i, &(s, cents)) in self.pitch.iter().enumerate() {
            let a = ((s * rate as f64) as usize).min(frames);
            let b = self.pitch.get(i + 1).map_or(frames, |n| ((n.0 * rate as f64) as usize).min(frames));
            if b <= a {
                continue;
            }
            let part = &data[a * c..b * c];
            if cents.abs() < 0.5 {
                out.extend_from_slice(part);
            } else {
                let mut v = lg_audio::stretch::pitch_shift(part, c, rate, cents);
                v.resize(part.len(), 0.0);
                out.extend(v);
            }
        }
        out.resize(data.len(), 0.0);
        *data = out;
    }
}

/// The key moves of a pitched loop at `start..end` (ticks): (tick, semitones) at the region's
/// start and at each key change inside it.
pub fn key_moves(p: &lg_core::Project, info: &LoopInfo, start: u32, end: u32) -> Vec<(u32, i8)> {
    let map = lg_core::timeline::Map::of(p);
    let root_at = |bar: u32| lg_core::timeline::root_of(&lg_core::timeline::key_at(p, bar)).map(|r| r.rem_euclid(12) as u8);
    let mut out = vec![(start, root_at(map.bar_of(start).0).map_or(0, |r| info.transpose_to(r)))];
    for (bar, _) in &p.global.keys {
        let t = map.bar_start(*bar);
        if t > start && t < end {
            out.push((t, root_at(*bar).map_or(0, |r| info.transpose_to(r))));
        }
    }
    out
}

/// An Apple Loop region's playback: with Flex on, its beats on the project's beats (mode from
/// the quality); its pitch from Pitch Source, Transpose and Fine Tune. None: not an Apple Loop.
pub fn plan(app: &App, rg: &lg_core::Region, x: &crate::audioedit::RegionAudio, mode: &mut lg_audio::flex::Mode, flex: &mut Vec<(usize, usize)>) -> Option<Play> {
    let file = &rg.audio.as_ref()?.file;
    let info = looped(file)?;
    let p = app.project.as_ref()?;
    let rate = render_rate(file, &info);
    let start_sec = app.seconds_at(rg.start as f64);
    if x.follow {
        let ppq = lg_core::events::PPQ as f64;
        let beats = info.beats.unwrap_or(1).max(1) as f64;
        let per_beat = info.frames as f64 * rate / info.rate.max(1.0) / beats;
        // (the region starts `u0` beats into the loop)
        let u0 = x.offset as f64 / per_beat;
        let end = (rg.start + rg.length) as f64 + ppq;
        let mut a = Vec::new();
        let mut k = u0.floor() as i64 + 1;
        loop {
            let tick = rg.start as f64 + (k as f64 - u0) * ppq;
            if tick > end || k > 100_000 {
                break;
            }
            let src = k as f64 * per_beat - x.offset as f64;
            let dst = (app.seconds_at(tick) - start_sec) * rate;
            if src >= 1.0 && dst >= 1.0 {
                a.push((src.round() as usize, dst.round() as usize));
            }
            k += 1;
        }
        *flex = a;
        *mode = al::mode_for(&info, quality(app));
    }
    // pitch: Transpose and Fine Tune, and the key (Pitch Source Key Signature)
    let base = rg.props.transpose as f64 * 100.0 + rg.props.fine_tune as f64;
    let moves = if rg.props.pitch_source != 0 && info.follows_key() { key_moves(p, &info, rg.start, rg.start + rg.length) } else { vec![(rg.start, 0)] };
    let pitch = moves.iter().map(|&(t, st)| (app.seconds_at(t as f64) - start_sec, base + st as f64 * 100.0)).collect();
    Some(Play { markers: info.markers.clone(), loop_rate: info.rate, pitch })
}

/// An audio Apple Loop region's Pitch Source choices (plain audio regions have none).
pub const PITCH_SOURCES: [&str; 2] = ["Off", "Key Signature"];

/// Region `r` of track `t`'s loop, when its file is a looped Apple Loop.
pub fn region_loop(app: &App, t: usize, r: usize) -> Option<Arc<LoopInfo>> {
    let rg = app.project.as_ref()?.tracks.get(t)?.regions.get(r)?;
    looped(&rg.audio.as_ref()?.file)
}

/// The project key's pitch class (C when it has none).
pub fn project_root(app: &App) -> u8 {
    app.project.as_ref().and_then(|p| lg_core::timeline::root_of(&p.key)).map_or(0, |r| r.rem_euclid(12) as u8)
}

// ---- Live Loops cells

/// An Apple Loop cell's piece: cell ticks `cf..ct` of the loop (stereo at the engine's rate in
/// `samples`) at `tempo`, in the project key moved by `transpose`, with gain `g`.
#[allow(clippy::too_many_arguments)]
pub fn cell_piece(info: &LoopInfo, samples: &[f32], cf: u32, ct: u32, tempo: f64, transpose: i8, project_root: u8, q: Quality, g: f32) -> Vec<f32> {
    let rate = crate::audio::rate() as f64;
    let ppq = lg_core::events::PPQ as f64;
    let t0 = info.tempo().unwrap_or(tempo);
    let at = |ticks: f64, t: f64| (ticks / ppq * 60.0 / t * rate) as usize;
    let (f0, n_src, n_out) = (at(cf as f64, t0), at((ct - cf) as f64, t0), at((ct - cf) as f64, tempo));
    let total = samples.len() / 2;
    // (cells loop: the source wraps around the file)
    let src: Vec<f32> = (0..n_src).flat_map(|i| {
        let f = if total > 0 { (f0 + i) % total } else { 0 };
        [samples.get(f * 2).copied().unwrap_or(0.0), samples.get(f * 2 + 1).copied().unwrap_or(0.0)]
    }).collect();
    let k = rate / info.rate.max(1.0);
    let marks: Vec<usize> = info.markers.iter().map(|&m| (m as f64 * k) as usize).filter(|&m| m > f0 && m < f0 + n_src).map(|m| m - f0).collect();
    let anchors = if (t0 - tempo).abs() > 1e-6 && n_src > 0 { vec![(n_src, n_out)] } else { Vec::new() };
    let cents = 100.0 * (transpose as f64 + info.transpose_to(project_root) as f64);
    let mut v = al::conform(&src, 2, rate as u32, &marks, &anchors, n_out, al::mode_for(info, q), cents);
    if g != 1.0 {
        v.iter_mut().for_each(|s| *s *= g);
    }
    v
}

/// A Live Loops cell for an Apple Loop file: its length in whole beats and its own tempo.
pub fn cell_length(path: &Path) -> Option<(u32, f64)> {
    let i = looped(path)?;
    Some((i.beats? * lg_core::events::PPQ, i.tempo()?))
}

// ---- the Browser

/// Whether the project's tempo and key are "set": a new, empty project still at 120 bpm in C
/// major previews loops at their own tempo and key.
pub fn project_set(tempo: f64, key: &str, has_regions: bool) -> bool {
    has_regions || (tempo - 120.0).abs() > 1e-6 || !matches!(key.trim(), "" | "C" | "C major")
}

/// A looped Apple Loop's preview, conformed to the project tempo (Use Project Tempo) and key
/// (Use Project Key) once they're set; None: play the file as it is.
pub fn preview_audio(app: &App, path: &Path) -> Option<Vec<f32>> {
    let info = looped(path)?;
    let p = app.project.as_ref()?;
    if !project_set(app.tempo(), &p.key, p.tracks.iter().any(|t| !t.regions.is_empty())) {
        return None;
    }
    let use_tempo = app.br.saved.flag("use_project_tempo", true);
    let use_key = app.br.saved.flag("use_project_key", true);
    if !use_tempo && !use_key {
        return None;
    }
    let own = info.tempo()?;
    let tempo = if use_tempo { app.tempo() } else { own };
    let root = if use_key { project_root(app) } else { info.root.unwrap_or(0) };
    if (tempo - own).abs() < 1e-3 && info.transpose_to(root) == 0 {
        return None;
    }
    let samples = load_caf(path).or_else(|| crate::audio::load_audio(path))?;
    let ticks = info.beats? * lg_core::events::PPQ;
    Some(cell_piece(&info, &samples, 0, ticks, tempo, 0, root, quality(app), 1.0))
}

/// Studio's tag names for Apple's category, subcategory, genre and descriptor strings.
pub fn tags_of(info: &LoopInfo) -> Vec<String> {
    use crate::soundlib::{GENRES, INSTRUMENTS, PAIRS};
    let mut out: Vec<String> = Vec::new();
    let mut add = |t: &str| {
        if !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    };
    let cat = match info.category.as_str() {
        "Guitars" => "Guitar",
        "Horn/Wind" => "Brass",
        "Texture/Atmosphere" | "Synths" => "Synthesizer",
        "Sound Effect" | "Sound Effects" => "Sound Effects",
        "Vocals" | "Vocal" => "Vocals",
        "Woodwind" | "Woodwinds" => "Woodwinds",
        other => other,
    };
    if INSTRUMENTS.iter().any(|(m, _)| *m == cat) {
        add(cat);
    }
    let sub = match info.subcategory.as_str() {
        "Acoustic Bass" => "Upright Bass",
        "Slide Guitar" => "Electric Guitar",
        "Electronic Beats" => "Drum Kit",
        "Synthesizer" => "Synthesizer",
        "Texture/Atmosphere" => "Soundscape",
        other => other,
    };
    if let Some((parent, _)) = INSTRUMENTS.iter().find(|(m, subs)| subs.contains(&sub) || *m == sub) {
        add(parent);
        if *parent != sub {
            add(sub);
        }
    }
    for g in info.genre.split('/') {
        let g = match g.trim() {
            "Urban" => "Hip Hop",
            "Dance" => "Electronic",
            "Ethnic" => "World",
            "Folk" => "Country",
            x => x,
        };
        if GENRES.iter().any(|(n, _)| *n == g) {
            add(g);
        }
    }
    for d in &info.descriptors {
        if PAIRS.iter().any(|(a, b)| a == d || b == d) {
            add(d);
        }
    }
    out
}

/// A Browser item's analysis from the loop's own metadata (instead of its name and length).
pub fn fill_item(it: &mut crate::soundlib::Item, info: &LoopInfo) {
    use crate::soundlib::{INSTRUMENTS, Kind, LoopType};
    it.kind = if info.looped { Kind::Loop } else { Kind::OneShot };
    it.loop_type = if info.midi.is_some() { LoopType::Midi } else { LoopType::Audio };
    it.seconds = Some(info.seconds());
    it.bpm = info.tempo().map(|t| (t * 100.0).round() / 100.0);
    it.bars = if info.looped { info.bars() } else { None };
    it.key = if info.looped && !info.unpitched() { info.key.clone() } else { None };
    it.minor = info.scale == al::Scale::Minor;
    it.tags = tags_of(info);
    it.category = it.tags.iter().find(|t| INSTRUMENTS.iter().any(|(m, _)| m == *t)).cloned().unwrap_or_default();
    if let Some(p) = it.path.as_deref().and_then(apple_pack) {
        it.pack = p;
        it.user = false;
    }
}

/// The sound pack an Apple Loop of Apple's library belongs to: the folder under
/// "Apple Loops/Apple/" ("Jam Pack 1"), else None.
pub fn apple_pack(path: &Path) -> Option<String> {
    let comps: Vec<String> = path.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
    let i = comps.windows(2).position(|w| w[0] == "Apple Loops" && w[1] == "Apple")?;
    let pack = comps.get(i + 2)?;
    // (a loop right in Apple/ has no pack folder)
    (i + 3 < comps.len()).then(|| pack.trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logic_versions() {
        assert_eq!(version_in(b"\x00LastSavedFrom_\x10\x1aLogic Pro X 10.0.5 (3130.8)"), Some((10, 0)));
        assert_eq!(version_in(b"Logic Pro Creator Studio 13.0 (7801)"), Some((13, 0)));
        assert_eq!(version_in(b"Logic Pro 10.4.8"), Some((10, 4)));
        assert!((10, 3) < (10, 4) && (11, 0) >= (10, 4));
        assert_eq!(version_in(b"nothing"), None);
    }

    #[test]
    fn apple_tags_become_browser_tags() {
        let i = LoopInfo { category: "Guitars".into(), subcategory: "Slide Guitar".into(), genre: "Rock/Blues".into(), descriptors: vec!["Single".into(), "Acoustic".into(), "Grooving".into(), "Odd".into()], ..Default::default() };
        assert_eq!(tags_of(&i), vec!["Guitar", "Electric Guitar", "Rock", "Single", "Acoustic", "Grooving"]);
        let i = LoopInfo { category: "Keyboards".into(), subcategory: "Electric Piano".into(), genre: "Hip Hop/R&B".into(), ..Default::default() };
        assert_eq!(tags_of(&i), vec!["Keyboards", "Electric Piano", "Hip Hop", "R&B"]);
    }

    #[test]
    fn packs_from_apple_paths() {
        assert_eq!(apple_pack(Path::new("/Library/Audio/Apple Loops/Apple/04 Modern RnB/Muted RnB Guitar 03.caf")).as_deref(), Some("Modern RnB"));
        assert_eq!(apple_pack(Path::new("/x/Apple Loops/Apple/Jam Pack 1/a.caf")).as_deref(), Some("Jam Pack 1"));
        assert_eq!(apple_pack(Path::new("/home/me/loops/a.caf")), None);
    }

    #[test]
    fn pitch_segments() {
        let play = Play { markers: Vec::new(), loop_rate: 48_000.0, pitch: vec![(0.0, 0.0), (0.5, 1200.0)] };
        let rate = 8_000;
        let mut d: Vec<f32> = (0..rate).map(|i| (i as f32 * 2.0 * std::f32::consts::PI * 200.0 / rate as f32).sin() * 0.5).collect();
        let before = d.clone();
        play.apply_pitch(&mut d, 1, rate as u32);
        assert_eq!(d.len(), before.len());
        assert!(d[..3_000].iter().zip(&before).all(|(a, b)| (a - b).abs() < 1e-6), "the first half stays");
        let est = lg_audio::stretch::detect_pitch(&d[4_800..7_200], rate as u32, 60.0, 1000.0).unwrap();
        assert!((est - 400.0).abs() < 25.0, "{est}");
    }

    #[test]
    fn marker_frames_follow_rate_and_offset() {
        let play = Play { markers: vec![0, 44_100, 88_200], loop_rate: 44_100.0, pitch: Vec::new() };
        assert_eq!(play.markers_at(48_000, 0), vec![48_000, 96_000]);
        assert_eq!(play.markers_at(48_000, 50_000), vec![46_000]);
    }

    /// A project at 120 bpm in C major with one audio Apple Loop region (an A minor keyboard
    /// loop, 8 beats at 100 bpm, Studio's own fixture).
    fn loop_project(dir: &Path, pairs: &[(&str, &str)]) -> App {
        std::fs::create_dir_all(dir).unwrap();
        let per = 26_460usize;
        let mut d = vec![0f32; per * 8 * 2];
        for b in 0..8 {
            for i in 0..2000 {
                let v = (i as f32 * 2.0 * std::f32::consts::PI * 220.0 / 44_100.0).sin() * 0.5 * (1.0 - i as f32 / 2000.0);
                d[(b * per + i) * 2] = v;
                d[(b * per + i) * 2 + 1] = v;
            }
        }
        let marks: Vec<u64> = (0..=8).map(|b| (b * per) as u64).collect();
        let f = dir.join("Keys.caf");
        std::fs::write(&f, lg_audio::caf::write_lpcm16(44_100, 2, &d, &al::caf_chunks(pairs, &marks, 50, 16))).unwrap();
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        p.tempo = 120.0;
        p.tempo_map.clear();
        p.key = "C major".into();
        p.global.keys.clear();
        let mut tr = lg_core::Track::new("Loop", lg_core::TrackKind::Audio);
        let mut props = lg_core::project::RegionProps::default();
        props.pitch_source = 1;
        tr.regions.push(lg_core::Region { name: "Keys".into(), start: 0, length: 8 * lg_core::events::PPQ, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: f.clone(), seconds: 4.8 }), muted: false, source: None, origin: None, props, ext: Default::default() });
        p.tracks.push(tr);
        app.after_edit();
        let mut x = crate::audioedit::extras(&app, 0, 0);
        x.file = f;
        x.follow = true;
        crate::audioedit::set_extras(&mut app, 0, 0, x);
        app
    }

    #[test]
    fn a_region_follows_tempo_key_and_quality() {
        let dir = std::env::temp_dir().join(format!("lg-aloops-{}", std::process::id()));
        let mut app = loop_project(&dir, &[("beat count", "8"), ("key signature", "A"), ("key type", "minor"), ("category", "Keyboards")]);
        let plans = crate::audioedit::playback(&app);
        let plan = &plans[0].2;
        let a = plan.aloop.as_ref().expect("an Apple Loop plan");
        // each of the loop's beats on a 120 bpm beat (0.5 s), High quality: phase vocoder
        assert_eq!(plan.mode, lg_audio::flex::Mode::Polyphonic);
        let rate = crate::audio::rate() as f64;
        let b4 = plan.flex.iter().find(|m| (m.0 as f64 - 4.0 * 0.6 * rate).abs() < 2.0).expect("beat 4");
        assert!((b4.1 as f64 - 4.0 * 0.5 * rate).abs() < 2.0, "{b4:?}");
        // A minor in C major: up 3 semitones
        assert_eq!(a.pitch, vec![(0.0, 300.0)]);
        let out = plan.render().unwrap();
        assert!((out.len() as f64 / 2.0 - 4.0 * 48_000.0).abs() < 2.0, "{}", out.len());
        // older projects / High quality off: slicing
        app.proj.0.insert(HQ_KEY.into(), "0".into());
        assert_eq!(crate::audioedit::playback(&app)[0].2.mode, lg_audio::flex::Mode::Slicing);
        // a key change at bar 2 (D major): the second bar moves up 5 instead
        lg_core::timeline::set_key(app.project.as_mut().unwrap(), 1, "D major");
        let p2 = crate::audioedit::playback(&app);
        assert_eq!(p2[0].2.aloop.as_ref().unwrap().pitch, vec![(0.0, 300.0), (2.0, 500.0)]);
        // Transpose and Fine Tune add; Pitch Source Off keeps the loop's key
        {
            let r = &mut app.project.as_mut().unwrap().tracks[0].regions[0];
            r.props.transpose = -12;
            r.props.fine_tune = 10;
            r.props.pitch_source = 0;
        }
        assert_eq!(crate::audioedit::playback(&app)[0].2.aloop.as_ref().unwrap().pitch, vec![(0.0, -1190.0)]);
        // Flex off: the loop plays at its own tempo (no anchors)
        let mut x = crate::audioedit::extras(&app, 0, 0);
        x.follow = false;
        crate::audioedit::set_extras(&mut app, 0, 0, x);
        assert!(crate::audioedit::playback(&app)[0].2.flex.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn drum_loops_keep_their_pitch_and_older_projects_turn_high_quality_off() {
        let dir = std::env::temp_dir().join(format!("lg-aloops-d-{}", std::process::id()));
        let app = loop_project(&dir, &[("beat count", "8"), ("key signature", "A"), ("key type", "neither"), ("category", "Drums")]);
        let plans = crate::audioedit::playback(&app);
        assert_eq!(plans[0].2.aloop.as_ref().unwrap().pitch, vec![(0.0, 0.0)]);
        assert_eq!(plans[0].2.mode, lg_audio::flex::Mode::Rhythmic);
        // ProjectInformation.plist from Logic Pro X 10.0.5: High quality off, once
        let pkg = dir.join("Old.logicx");
        std::fs::create_dir_all(pkg.join("Resources")).unwrap();
        std::fs::write(pkg.join("Resources/ProjectInformation.plist"), b"bplist00 LastSavedFrom Logic Pro X 10.0.5 (3130.8)").unwrap();
        let mut app = app;
        app.project.as_mut().unwrap().path = pkg.clone();
        app.proj = Default::default();
        after_open(&mut app);
        assert!(!app.proj.on(HQ_KEY));
        // the user's choice afterwards stays
        crate::projsettings::set(&mut app.proj, HQ_KEY, "1");
        after_open(&mut app);
        assert!(app.proj.on(HQ_KEY));
        // a project from 10.4 or later keeps it on
        std::fs::write(pkg.join("Resources/ProjectInformation.plist"), b"Logic Pro 11.2 (6000)").unwrap();
        app.proj = Default::default();
        after_open(&mut app);
        assert!(app.proj.on(HQ_KEY));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cell_pieces_stretch_to_the_project_tempo() {
        // a two-beat loop at 100 bpm played at 120: shorter, its clicks on the new beats
        let rate = crate::audio::rate() as usize;
        let per = rate * 60 / 100;
        let mut s = vec![0f32; per * 2 * 2];
        for b in 0..2 {
            for i in 0..300 {
                s[(b * per + i) * 2] = 0.8 * (1.0 - i as f32 / 300.0);
                s[(b * per + i) * 2 + 1] = s[(b * per + i) * 2];
            }
        }
        let info = LoopInfo { looped: true, beats: Some(2), frames: (per * 2) as u64 * 44_100 / rate as u64, rate: 44_100.0, markers: vec![0, (per as u64) * 44_100 / rate as u64], category: "Drums".into(), ..Default::default() };
        let ppq = lg_core::events::PPQ;
        let v = cell_piece(&info, &s, 0, 2 * ppq, 120.0, 0, 0, Quality::High, 1.0);
        assert_eq!(v.len() / 2, rate);
        let second = (rate / 2..rate / 2 + 400).map(|f| v[f * 2].abs()).fold(0.0, f32::max);
        assert!(second > 0.3, "{second}");
    }
}
