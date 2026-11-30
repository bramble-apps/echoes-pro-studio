//! Chord symbols under a staff style's display transposition (Logic transposes the chord
//! symbols on a transposed staff along with its notes).

const SHARPS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const FLATS: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

/// A note name at the start of `s` (letter and accidentals): its pitch class and length.
fn root(s: &str) -> Option<(i32, usize)> {
    let mut it = s.char_indices();
    let (_, c) = it.next()?;
    let mut pc: i32 = match c.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    if !c.is_ascii_uppercase() {
        return None;
    }
    let mut n = c.len_utf8();
    for (i, ch) in it {
        match ch {
            '#' | '♯' => pc += 1,
            'b' | '♭' => pc -= 1,
            _ => break,
        }
        n = i + ch.len_utf8();
    }
    Some((pc.rem_euclid(12), n))
}

/// `text` with its root and slash bass moved by `semis` (sharps, or flats when `flats`).
pub fn transpose(text: &str, semis: i32, flats: bool) -> String {
    if semis.rem_euclid(12) == 0 {
        return text.to_string();
    }
    let names = if flats { &FLATS } else { &SHARPS };
    let shift = |s: &str| -> String {
        match root(s) {
            Some((pc, n)) => format!("{}{}", names[(pc + semis).rem_euclid(12) as usize], &s[n..]),
            None => s.to_string(),
        }
    };
    match text.rsplit_once('/') {
        Some((a, b)) if root(b).is_some() => format!("{}/{}", shift(a), shift(b)),
        _ => shift(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transposes_root_and_bass() {
        assert_eq!(transpose("Cmaj7", 2, false), "Dmaj7");
        assert_eq!(transpose("F#m7/C#", -12, false), "F#m7/C#");
        assert_eq!(transpose("Am7/G", 3, true), "Cm7/Bb");
        assert_eq!(transpose("Bb7", 2, false), "C7");
        assert_eq!(transpose("N.C.", 5, false), "N.C.");
    }
}
