//! Chords for the Bass and Keyboard Players: a chord (root, intervals, optional bass note), a
//! chord at a position, names ("Am7", "F/A"), and Logic's chord progressions.
//!
//! Logic stores a region's chords as 0x70 event records whose second unit holds the intervals as
//! a 12-bit mask (bit n = n semitones above the root: 0x91 major, 0x89 minor) and the root's pitch
//! class; [`crate::genm`] reads and writes them.

/// A chord: root pitch class (0 = C), its intervals as a 12-bit mask (bit 0 = the root), and a
/// bass pitch class when it is a slash chord.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub root: u8,
    pub mask: u16,
    pub bass: Option<u8>,
}

pub const MAJOR: u16 = 0x091;
pub const MINOR: u16 = 0x089;
pub const DIM: u16 = 0x049;
pub const AUG: u16 = 0x111;
pub const SUS2: u16 = 0x085;
pub const SUS4: u16 = 0x0A1;
pub const DOM7: u16 = 0x491;
pub const MAJ7: u16 = 0x891;
pub const MIN7: u16 = 0x489;
pub const HALFDIM7: u16 = 0x449;
pub const DIM7: u16 = 0x249;
pub const SIX: u16 = 0x291;
pub const MIN6: u16 = 0x289;
pub const ADD9: u16 = 0x095;

const SUFFIXES: [(&str, u16); 27] = [
    ("maj9", 0x895),
    ("m11", 0x4AD),
    ("m9", 0x48D),
    ("7b9", 0x493),
    ("7#9", 0x499),
    ("7b5", 0x451),
    ("7#5", 0x511),
    ("13", 0x695),
    ("11", 0x4B5),
    ("9", 0x495),
    ("maj7", MAJ7),
    ("m7b5", HALFDIM7),
    ("dim7", DIM7),
    ("add9", ADD9),
    ("sus2", SUS2),
    ("sus4", SUS4),
    ("sus", SUS4),
    ("dim", DIM),
    ("aug", AUG),
    ("m7", MIN7),
    ("m6", MIN6),
    ("7", DOM7),
    ("6", SIX),
    ("m", MINOR),
    ("+", AUG),
    // the power chord: root and fifth
    ("5", 0x081),
    ("", MAJOR),
];

const NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

/// A pitch class from a note name ("C", "F#", "Bb").
pub fn pitch_class(name: &str) -> Option<(u8, usize)> {
    let b = name.as_bytes();
    let base = match b.first()?.to_ascii_uppercase() {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    let (shift, used) = match b.get(1) {
        Some(b'#') => (1i32, 2),
        Some(b'b') => (-1, 2),
        _ => (0, 1),
    };
    Some((((base + shift + 12) % 12) as u8, used))
}

impl Chord {
    pub fn new(root: u8, mask: u16) -> Chord {
        Chord { root: root % 12, mask: mask | 1, bass: None }
    }

    pub fn major(root: u8) -> Chord {
        Chord::new(root, MAJOR)
    }

    pub fn minor(root: u8) -> Chord {
        Chord::new(root, MINOR)
    }

    /// Parses "C", "Am", "F#m7", "Bb/D", "Gsus4", "Dm7b5" …
    pub fn parse(s: &str) -> Option<Chord> {
        let s = s.trim();
        let (main, bass) = match s.split_once('/') {
            Some((m, b)) => (m, Some(pitch_class(b)?.0)),
            None => (s, None),
        };
        let (root, used) = pitch_class(main)?;
        let rest = &main[used..];
        let mask = SUFFIXES.iter().find(|(suf, _)| *suf == rest)?.1;
        Some(Chord { root, mask, bass })
    }

    pub fn name(&self) -> String {
        let suf = SUFFIXES.iter().find(|(_, m)| *m == self.mask).map(|(s, _)| *s).unwrap_or("");
        let suf = if suf == "sus" { "sus4" } else { suf };
        let mut s = format!("{}{}", NAMES[self.root as usize % 12], suf);
        if let Some(b) = self.bass {
            s.push('/');
            s.push_str(NAMES[b as usize % 12]);
        }
        s
    }

    pub fn is_minor(&self) -> bool {
        self.mask & 0x008 != 0 && self.mask & 0x010 == 0
    }

    /// The intervals in semitones above the root, low to high.
    pub fn intervals(&self) -> Vec<u8> {
        (0..12).filter(|i| self.mask & (1 << i) != 0).collect()
    }

    /// The pitch classes of the chord.
    pub fn pitch_classes(&self) -> Vec<u8> {
        self.intervals().iter().map(|i| (self.root + i) % 12).collect()
    }

    /// The third (or the sus note) above the root.
    pub fn third(&self) -> u8 {
        [4u8, 3, 5, 2].into_iter().find(|i| self.mask & (1 << i) != 0).unwrap_or(4)
    }

    /// The fifth above the root (diminished / augmented when the chord has one).
    pub fn fifth(&self) -> u8 {
        [7u8, 6, 8].into_iter().find(|i| self.mask & (1 << i) != 0).unwrap_or(7)
    }

    /// The seventh above the root, if any.
    pub fn seventh(&self) -> Option<u8> {
        [10u8, 11, 9].into_iter().find(|i| self.mask & (1 << i) != 0)
    }

    /// The bass's pitch class (the slash note, or the root).
    pub fn bass_pc(&self) -> u8 {
        self.bass.unwrap_or(self.root)
    }
}

/// A chord from a position (song ticks) to the next chord.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChordAt {
    pub pos: u32,
    pub chord: Chord,
    /// The chord's scale (Edit Chord > Scale) as a 12-bit mask above the root; 0: none given.
    /// Players take their non-chord tones (fills) from it.
    pub scale: u16,
}

impl ChordAt {
    /// A chord with no scale set.
    pub fn new(pos: u32, chord: Chord) -> ChordAt {
        ChordAt { pos, chord, scale: 0 }
    }
}

const fn scale_mask(iv: &[u8]) -> u16 {
    let mut m = 0u16;
    let mut i = 0;
    while i < iv.len() {
        m |= 1 << iv[i];
        i += 1;
    }
    m
}

/// The scales of Edit Chord's Scale pop-up: (name, intervals above the root as a mask).
pub const SCALES: [(&str, u16); 15] = [
    ("Major (Ionian)", scale_mask(&[0, 2, 4, 5, 7, 9, 11])),
    ("Dorian", scale_mask(&[0, 2, 3, 5, 7, 9, 10])),
    ("Phrygian", scale_mask(&[0, 1, 3, 5, 7, 8, 10])),
    ("Lydian", scale_mask(&[0, 2, 4, 6, 7, 9, 11])),
    ("Mixolydian", scale_mask(&[0, 2, 4, 5, 7, 9, 10])),
    ("Minor (Aeolian)", scale_mask(&[0, 2, 3, 5, 7, 8, 10])),
    ("Locrian", scale_mask(&[0, 1, 3, 5, 6, 8, 10])),
    ("Harmonic Minor", scale_mask(&[0, 2, 3, 5, 7, 8, 11])),
    ("Melodic Minor", scale_mask(&[0, 2, 3, 5, 7, 9, 11])),
    ("Whole Tone", scale_mask(&[0, 2, 4, 6, 8, 10])),
    ("Diminished", scale_mask(&[0, 2, 3, 5, 6, 8, 9, 11])),
    ("Altered", scale_mask(&[0, 1, 3, 4, 6, 8, 10])),
    ("Pentatonic Major", scale_mask(&[0, 2, 4, 7, 9])),
    ("Pentatonic Minor", scale_mask(&[0, 3, 5, 7, 10])),
    ("Blues", scale_mask(&[0, 3, 5, 6, 7, 10])),
];

/// The mask of a scale by name.
pub fn scale_by_name(name: &str) -> Option<u16> {
    SCALES.iter().find(|s| s.0 == name).map(|s| s.1)
}

/// The scale a new chord gets: the mode of the key's scale on the chord's root when the chord
/// belongs to the key; otherwise by chord type (dominant: Mixolydian, minor: Dorian, half
/// diminished: Locrian, diminished 7th: Diminished, augmented: Whole Tone, altered dominant:
/// Altered, major: Major).  `key` is the key's tonic pitch class.
pub fn default_scale(chord: &Chord, key: u8, key_minor: bool) -> &'static str {
    let major_tonic = if key_minor { (key + 3) % 12 } else { key };
    let major = SCALES[0].1;
    let d = (chord.root + 12 - major_tonic) % 12;
    let in_key = major & (1 << d) != 0 && chord.pitch_classes().iter().all(|pc| major & (1 << ((pc + 12 - major_tonic) % 12)) != 0);
    if in_key {
        return match d {
            0 => SCALES[0].0,
            2 => SCALES[1].0,
            4 => SCALES[2].0,
            5 => SCALES[3].0,
            7 => SCALES[4].0,
            9 => SCALES[5].0,
            _ => SCALES[6].0,
        };
    }
    let m = chord.mask;
    let has = |i: u8| m & (1 << i) != 0;
    if has(3) && has(6) && has(9) {
        "Diminished"
    } else if has(3) && has(6) && has(10) {
        "Locrian"
    } else if has(3) && has(6) {
        "Locrian"
    } else if has(8) && has(4) && !has(7) {
        "Whole Tone"
    } else if has(4) && has(10) && (has(1) || has(3) || has(6) || has(8)) {
        "Altered"
    } else if has(4) && has(10) {
        "Mixolydian"
    } else if has(3) && has(11) {
        "Melodic Minor"
    } else if has(3) {
        "Dorian"
    } else if has(5) && !has(4) {
        "Mixolydian"
    } else {
        "Major (Ionian)"
    }
}

/// The scale of the chord sounding at a tick (0: none given).
pub fn scale_at(chords: &[ChordAt], tick: u32) -> u16 {
    chords.iter().rev().find(|c| c.pos <= tick).or(chords.first()).map_or(0, |c| c.scale)
}

/// The non-chord tones of a scale over a chord: intervals above the chord's root that are in
/// the scale but not in the chord, low to high.
pub fn passing_tones(chord: &Chord, scale: u16) -> Vec<u8> {
    (1..12u8).filter(|i| scale & (1 << i) != 0 && chord.mask & (1 << i) == 0).collect()
}

/// The chord sounding at a tick (the last one at or before it; the first one before them all).
pub fn chord_at(chords: &[ChordAt], tick: u32) -> Option<Chord> {
    chords.iter().rev().find(|c| c.pos <= tick).or(chords.first()).map(|c| c.chord)
}

/// The next chord change after a tick: (position, chord).
pub fn next_change(chords: &[ChordAt], tick: u32) -> Option<ChordAt> {
    let cur = chord_at(chords, tick);
    chords.iter().find(|c| c.pos > tick && Some(c.chord) != cur).copied()
}

/// Logic's chord progressions (Session Player editor > Chords > Chord Progressions), and the
/// default for new regions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progression {
    TwoFiveOne,
    OneFiveSixFour,
    OneSixFourFive,
    TwoOneSixFive,
    FourOneSixFive,
    SixFourOneFive,
    /// The default chords of a new region (I - ii - vi - vi, measured)
    Default,
}

impl Progression {
    pub const ALL: [Progression; 7] = [
        Progression::TwoFiveOne,
        Progression::OneFiveSixFour,
        Progression::OneSixFourFive,
        Progression::TwoOneSixFive,
        Progression::FourOneSixFive,
        Progression::SixFourOneFive,
        Progression::Default,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Progression::TwoFiveOne => "ii - V - I",
            Progression::OneFiveSixFour => "I - V - vi - IV",
            Progression::OneSixFourFive => "I - vi - IV - V",
            Progression::TwoOneSixFive => "ii - I - vi - V",
            Progression::FourOneSixFive => "IV - I - vi - V",
            Progression::SixFourOneFive => "vi - IV - I - V",
            Progression::Default => "I - ii - vi - vi",
        }
    }

    /// The scale degrees (1-7) of the progression.
    pub fn degrees(self) -> &'static [u8] {
        match self {
            Progression::TwoFiveOne => &[2, 5, 1, 1],
            Progression::OneFiveSixFour => &[1, 5, 6, 4],
            Progression::OneSixFourFive => &[1, 6, 4, 5],
            Progression::TwoOneSixFive => &[2, 1, 6, 5],
            Progression::FourOneSixFive => &[4, 1, 6, 5],
            Progression::SixFourOneFive => &[6, 4, 1, 5],
            Progression::Default => &[1, 2, 6, 6],
        }
    }

    /// The progression in a major key (tonic pitch class), one chord per bar from `start`,
    /// repeated for `bars` bars.
    pub fn chords(self, key: u8, start: u32, bar: u32, bars: u32) -> Vec<ChordAt> {
        let d = self.degrees();
        (0..bars).map(|b| ChordAt::new(start + b * bar, diatonic(key, d[b as usize % d.len()]))).collect()
    }
}

/// The diatonic triad on a degree (1-7) of a major key.
pub fn diatonic(key: u8, degree: u8) -> Chord {
    const STEPS: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
    const QUAL: [u16; 7] = [MAJOR, MINOR, MINOR, MAJOR, MAJOR, MINOR, DIM];
    let i = (degree.clamp(1, 7) - 1) as usize;
    Chord::new((key + STEPS[i]) % 12, QUAL[i])
}

/// Parses a list like "C Am F G" (one chord per bar from `start`).
pub fn parse_bars(s: &str, start: u32, bar: u32) -> Vec<ChordAt> {
    s.split_whitespace().filter_map(Chord::parse).enumerate().map(|(i, c)| ChordAt::new(start + i as u32 * bar, c)).collect()
}

/// Parses a bar list that may also use solfège (Do Rém Fa Sol), Nashville numbers (1 6m 4 5,
/// b7, 2m7, 1/3) or Roman numerals (I vi IV V, ii7, vii°, bVII, V/V) for the key `key`
/// (0 = C; `minor`: the degrees are the natural minor scale's).
pub fn parse_bars_in_key(s: &str, start: u32, bar: u32, key: u8, minor: bool) -> Vec<ChordAt> {
    s.split_whitespace().filter_map(|t| letter_name(t, key, minor).and_then(|n| Chord::parse(&n))).enumerate().map(|(i, c)| ChordAt::new(start + i as u32 * bar, c)).collect()
}

/// One chord token as a letter-name chord ("Rém7" → "Dm7", "6m" → "Am" in C, "V/V" → "D").
pub fn letter_name(tok: &str, key: u8, minor: bool) -> Option<String> {
    let tok = tok.trim();
    let flatdigit = tok.len() > 1 && matches!(tok.chars().next(), Some('b' | '#' | '♭' | '♯')) && tok.chars().nth(1).is_some_and(|c| c.is_ascii_digit());
    if !flatdigit && !tok.starts_with(|c: char| c.is_ascii_digit()) {
        if let Some(c) = Chord::parse(tok) {
            return Some(c.name());
        }
    }
    let (main, slash) = match tok.split_once('/') {
        Some((m, b)) => (m, Some(b)),
        None => (tok, None),
    };
    // Roman numerals: V/V is a secondary chord (the V of V), not a bass note
    if let Some((deg, acc, upper, rest)) = roman(main) {
        let mut tonic = key;
        let mut tonic_minor = minor;
        if let Some(target) = slash {
            let (tdeg, tacc, tupper, _) = roman(target)?;
            tonic = (degree_pc(key, minor, tdeg) as i32 + tacc + 12) as u8 % 12;
            tonic_minor = !tupper;
        }
        let root = (degree_pc(tonic, tonic_minor, deg) as i32 + acc + 12) as u8 % 12;
        let q = quality(rest)?;
        let q = if upper || q.starts_with("dim") || q.starts_with("m") && q != "maj7" && q != "maj9" { q } else { format!("m{q}") };
        return Some(format!("{}{}", NAMES[root as usize], q));
    }
    let (root, rest) = solfege(main).or_else(|| nashville(main, key, minor))?;
    let mut name = format!("{}{}", NAMES[root as usize], quality(rest)?);
    if let Some(b) = slash {
        let (bass, extra) = solfege(b).or_else(|| nashville(b, key, minor)).or_else(|| pitch_class(b).map(|(pc, n)| (pc, &b[n..])))?;
        if !extra.is_empty() {
            return None;
        }
        name.push('/');
        name.push_str(NAMES[bass as usize]);
    }
    Some(name)
}

/// The pitch class of scale degree `deg` (1–7) in the key: major, or natural minor.
fn degree_pc(key: u8, minor: bool, deg: u8) -> u8 {
    const MAJ: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
    const MIN: [u8; 7] = [0, 2, 3, 5, 7, 8, 10];
    (key + if minor { MIN } else { MAJ }[(deg as usize + 6) % 7]) % 12
}

/// A leading sharp or flat: (semitones, bytes used).
fn accidental(s: &str) -> (i32, usize) {
    match s.chars().next() {
        Some('#') | Some('♯') => (1, s.chars().next().unwrap().len_utf8()),
        Some('b') | Some('♭') => (-1, s.chars().next().unwrap().len_utf8()),
        _ => (0, 0),
    }
}

/// Fixed-do solfège (Do Ré Mi Fa Sol La Si / Ti, any case, accents optional), then ♯ or ♭.
fn solfege(s: &str) -> Option<(u8, &str)> {
    let low = s.to_lowercase();
    const SYL: [(&str, u8); 11] = [("sol", 7), ("do", 0), ("ut", 0), ("ré", 2), ("re", 2), ("mi", 4), ("fa", 5), ("so", 7), ("la", 9), ("si", 11), ("ti", 11)];
    let (syl, pc) = SYL.iter().find(|(n, _)| low.starts_with(n))?;
    // (the same number of bytes in the original: only é differs, and it lowercases to itself)
    let used = s.char_indices().nth(syl.chars().count()).map_or(s.len(), |(i, _)| i);
    let rest = &s[used..];
    let (shift, n) = accidental(rest);
    Some((((*pc as i32 + shift + 12) % 12) as u8, &rest[n..]))
}

/// A Nashville number: an optional ♭ / ♯, then the degree 1–7 of the key.
fn nashville(s: &str, key: u8, minor: bool) -> Option<(u8, &str)> {
    let (shift, n) = accidental(s);
    let d = s[n..].chars().next()?.to_digit(10).filter(|d| (1..=7).contains(d))? as u8;
    Some((((degree_pc(key, minor, d) as i32 + shift + 12) % 12) as u8, &s[n + 1..]))
}

/// A Roman numeral: (degree, accidental, uppercase = major, the rest).
fn roman(s: &str) -> Option<(u8, i32, bool, &str)> {
    let (shift, n) = accidental(s);
    let body = &s[n..];
    const NUM: [(&str, u8); 7] = [("vii", 7), ("iii", 3), ("vi", 6), ("iv", 4), ("ii", 2), ("v", 5), ("i", 1)];
    for (num, deg) in NUM {
        let Some(head) = body.get(..num.len()) else { continue };
        let upper = head == num.to_uppercase();
        if head == num || upper {
            return Some((deg, shift, upper, &body[num.len()..]));
        }
    }
    None
}

/// A chord quality written after a root, as this module's suffixes ("-" → "m", "°" → "dim",
/// "ø" → "m7b5", "Δ" → "maj7", "min" → "m").
fn quality(rest: &str) -> Option<String> {
    let q = match rest {
        "-" | "min" | "mi" => "m".to_string(),
        "-7" | "min7" | "mi7" => "m7".to_string(),
        "°" | "o" => "dim".to_string(),
        "°7" | "o7" => "dim7".to_string(),
        "ø" | "ø7" => "m7b5".to_string(),
        "Δ" | "Δ7" | "M7" | "ma7" => "maj7".to_string(),
        "M" | "maj" => String::new(),
        r => r.to_string(),
    };
    SUFFIXES.iter().any(|(s, _)| *s == q).then_some(q)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solfege_nashville_and_roman_chords() {
        let n = |t: &str, k: u8, m: bool| letter_name(t, k, m);
        // letters stay as they are
        assert_eq!(n("C", 0, false).as_deref(), Some("C"));
        assert_eq!(n("Bb/D", 0, false).as_deref(), Some("Bb/D"));
        // solfège (fixed do)
        assert_eq!(n("Do", 0, false).as_deref(), Some("C"));
        assert_eq!(n("Rém", 0, false).as_deref(), Some("Dm"));
        assert_eq!(n("rem7", 0, false).as_deref(), Some("Dm7"));
        assert_eq!(n("Sol7", 0, false).as_deref(), Some("G7"));
        assert_eq!(n("Sib", 0, false).as_deref(), Some("Bb"));
        assert_eq!(n("Fa#m", 0, false).as_deref(), Some("F#m"));
        assert_eq!(n("Lam", 0, false).as_deref(), Some("Am"));
        assert_eq!(n("Do/Mi", 0, false).as_deref(), Some("C/E"));
        assert_eq!(n("Ti", 0, false).as_deref(), Some("B"));
        // Nashville numbers, in C and in G
        assert_eq!(n("1", 0, false).as_deref(), Some("C"));
        assert_eq!(n("6m", 0, false).as_deref(), Some("Am"));
        assert_eq!(n("6-", 0, false).as_deref(), Some("Am"));
        assert_eq!(n("2m7", 0, false).as_deref(), Some("Dm7"));
        assert_eq!(n("b7", 0, false).as_deref(), Some("Bb"));
        assert_eq!(n("1/3", 0, false).as_deref(), Some("C/E"));
        assert_eq!(n("4", 7, false).as_deref(), Some("C"));
        assert_eq!(n("5", 7, false).as_deref(), Some("D"));
        // in A minor: the natural minor's degrees
        assert_eq!(n("1m", 9, true).as_deref(), Some("Am"));
        assert_eq!(n("6", 9, true).as_deref(), Some("F"));
        assert_eq!(n("7", 9, true).as_deref(), Some("G"));
        // Roman numerals: case is the quality
        assert_eq!(n("I", 0, false).as_deref(), Some("C"));
        assert_eq!(n("vi", 0, false).as_deref(), Some("Am"));
        assert_eq!(n("IV", 0, false).as_deref(), Some("F"));
        assert_eq!(n("ii7", 0, false).as_deref(), Some("Dm7"));
        assert_eq!(n("V7", 0, false).as_deref(), Some("G7"));
        assert_eq!(n("vii°", 0, false).as_deref(), Some("Bdim"));
        assert_eq!(n("viiø7", 0, false).as_deref(), Some("Bm7b5"));
        assert_eq!(n("IVmaj7", 0, false).as_deref(), Some("Fmaj7"));
        assert_eq!(n("bVII", 0, false).as_deref(), Some("Bb"));
        assert_eq!(n("V/V", 0, false).as_deref(), Some("D"));
        assert_eq!(n("V7/vi", 0, false).as_deref(), Some("E7"));
        assert_eq!(n("III", 9, true).as_deref(), Some("C"));
        assert_eq!(n("i", 9, true).as_deref(), Some("Am"));
        // not a chord
        assert_eq!(n("hello", 0, false), None);
        let bars = parse_bars_in_key("Do Lam 4 V", 0, 1920, 0, false);
        assert_eq!(bars.iter().map(|c| c.chord.name()).collect::<Vec<_>>(), ["C", "Am", "F", "G"]);
    }

    #[test]
    fn names_round_trip() {
        for s in ["C", "Am", "F#m7", "Bbmaj7", "G7", "Dm7b5", "Esus4", "C/E", "Abdim", "C9", "Gmaj9", "Dm11", "E7#9", "A13", "Bb7b5"] {
            assert_eq!(Chord::parse(s).unwrap().name(), s);
        }
        assert_eq!(Chord::parse("Am").unwrap().mask, 0x89);
        assert_eq!(Chord::parse("E5").unwrap().pitch_classes(), vec![4, 11], "the power chord");
        assert_eq!(Chord::parse("E5").unwrap().name(), "E5");
        assert_eq!(Chord::parse("C").unwrap().mask, 0x91);
        assert_eq!(Chord::parse("G7").unwrap().pitch_classes(), vec![7, 11, 2, 5]);
    }

    #[test]
    fn default_scales_follow_key_and_type() {
        let c = |s: &str| Chord::parse(s).unwrap();
        // in C major: the mode on each degree
        assert_eq!(default_scale(&c("C"), 0, false), "Major (Ionian)");
        assert_eq!(default_scale(&c("Dm7"), 0, false), "Dorian");
        assert_eq!(default_scale(&c("G7"), 0, false), "Mixolydian");
        assert_eq!(default_scale(&c("Am"), 0, false), "Minor (Aeolian)");
        assert_eq!(default_scale(&c("F"), 0, false), "Lydian");
        // out of the key: by type
        assert_eq!(default_scale(&c("Eb7"), 0, false), "Mixolydian");
        assert_eq!(default_scale(&c("C#m7"), 0, false), "Dorian");
        assert_eq!(default_scale(&c("Fdim7"), 0, false), "Diminished");
        assert_eq!(default_scale(&c("Gaug"), 0, false), "Whole Tone");
        assert_eq!(default_scale(&c("Bb7#9"), 0, false), "Altered");
        // A minor shares C major's modes
        assert_eq!(default_scale(&c("Am"), 9, true), "Minor (Aeolian)");
        assert!(scale_by_name("Dorian").is_some());
        assert_eq!(passing_tones(&c("C"), scale_by_name("Major (Ionian)").unwrap()), vec![2, 5, 9, 11]);
    }

    #[test]
    fn progressions() {
        let c = Progression::OneSixFourFive.chords(0, 0, 2880, 4);
        assert_eq!(c.iter().map(|c| c.chord.name()).collect::<Vec<_>>(), ["C", "Am", "F", "G"]);
        let d = Progression::Default.chords(0, 0, 2880, 4);
        assert_eq!(d.iter().map(|c| c.chord.name()).collect::<Vec<_>>(), ["C", "Dm", "Am", "Am"]);
        assert_eq!(chord_at(&c, 3000).unwrap().name(), "Am");
        assert_eq!(next_change(&c, 3000).unwrap().pos, 5760);
    }
}
