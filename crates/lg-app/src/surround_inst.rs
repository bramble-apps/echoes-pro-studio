//! Surround instances of ES2 and Sculpture in the engine: the instrument renders into the
//! channels of the project's surround bed (Surround Range, Diversity and Pan placing the sound),
//! the strip gets a stereo fold for its effects, meters and sends, and the channels go to the
//! surround master after the fader.

use lg_dsp::surround::{self as sr, Ch, Format};

/// Renders `ins` in surround when it is an ES2 / Sculpture: its stereo fold goes to `l`/`r`
/// (added), the per-channel buffers are returned. None for any other instrument (render it
/// the usual way).
pub fn render(ins: &mut dyn lg_dsp::Instrument, format: Format, l: &mut [f32], r: &mut [f32]) -> Option<Vec<Vec<f32>>> {
    let chans = lg_synth::surround_place::render_surround(ins, format, l.len())?;
    fold(format, &chans, l, r);
    Some(chans)
}

/// A stereo fold of a bed (no LFE; centre at -3 dB to both sides).
pub fn fold(format: Format, chans: &[Vec<f32>], l: &mut [f32], r: &mut [f32]) {
    for (c, buf) in format.channels().iter().zip(chans) {
        if *c == Ch::Lfe {
            continue;
        }
        let az = sr::position(format, *c).0;
        let (gl, gr) = if az < -1.0 {
            (1.0, 0.0)
        } else if az > 1.0 {
            (0.0, 1.0)
        } else {
            (0.7071, 0.7071)
        };
        for (i, x) in buf.iter().enumerate().take(l.len()) {
            l[i] += x * gl;
            r[i] += x * gr;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_dsp::Instrument;

    #[test]
    fn es2_renders_in_surround_and_folds_to_stereo() {
        let mut e = lg_synth::es2::Es2::new(44100.0);
        e.note_on(60, 100);
        let (mut l, mut r) = (vec![0.0; 512], vec![0.0; 512]);
        let ch = render(&mut e, Format::S51, &mut l, &mut r).unwrap();
        assert_eq!(ch.len(), 6);
        assert!(l.iter().chain(&r).any(|x| *x != 0.0));
    }
}
