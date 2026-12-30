//! Alchemist's factory presets: original sounds for the Browse library. Each recipe starts from
//! Initialize Preset and sets sources, filters, envelopes, modulation, the arpeggiator, effects
//! and the Perform knobs. Nothing here is copied from Logic's Alchemy factory library.

use crate::alchemy::{self, all_params};
use crate::alchemy_arp as arp;
use crate::alchemy_fx as fx;
use crate::alchemy_mod as am;
use crate::alchemy_partials as ap;
use lg_dsp::Param;

/// Browse metadata for one factory preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meta {
    pub name: &'static str,
    pub category: &'static str,
    pub sub: &'static str,
    pub articulation: &'static str,
    pub genre: &'static str,
    pub timbre: &'static str,
}

/// One factory sound: VA shapes, element flags, filter / envelope / arp / FX.
#[derive(Clone, Copy)]
struct Rec {
    meta: Meta,
    /// Source A VA shape (index in VA_SHAPES).
    a: u8,
    /// Source B VA shape, or 255 for source B off.
    b: u8,
    /// bit0 additive A, bit1 spectral A, bit2 granular A, bit3 noise A, bit4 unison, bit5 legato.
    flags: u8,
    /// Master filter cutoff / resonance, 0–100.
    cut: u8,
    res: u8,
    /// AHDSR 1 attack / decay / release in tenths of a second; sustain 0–100.
    att: u8,
    dec: u8,
    sus: u8,
    rel: u8,
    /// Arp mode (0 off), rate index, octave span.
    arp: u8,
    arp_rate: u8,
    arp_oct: u8,
    /// Main-rack effect type (0 none) and mix 0–100.
    fx: u8,
    fx_mix: u8,
    /// Perform Delay+Reverb and Drive, 0–100.
    delay: u8,
    drive: u8,
}

const fn m(name: &'static str, category: &'static str, sub: &'static str, articulation: &'static str, genre: &'static str, timbre: &'static str) -> Meta {
    Meta { name, category, sub, articulation, genre, timbre }
}

const fn r(meta: Meta, a: u8, b: u8, flags: u8, cut: u8, res: u8, att: u8, dec: u8, sus: u8, rel: u8, arp: u8, arp_rate: u8, arp_oct: u8, fx: u8, fx_mix: u8, delay: u8, drive: u8) -> Rec {
    Rec { meta, a, b, flags, cut, res, att, dec, sus, rel, arp, arp_rate, arp_oct, fx, fx_mix, delay, drive }
}

/// Every factory preset, in library order.
static RECS: &[Rec] = &[
    // Bass
    r(m("Night Circuit Bass", "Bass", "Analog", "Sustained", "Electronic", "Dark"), 2, 1, 0b00010000, 28, 18, 0, 4, 70, 2, 0, 7, 1, 16, 25, 8, 35),
    r(m("Rubber Floor Bass", "Bass", "Analog", "Percussive", "House", "Warm"), 1, 255, 0, 32, 22, 0, 3, 40, 2, 0, 7, 1, 0, 0, 5, 20),
    r(m("Copper Sub", "Bass", "Digital", "Sustained", "Techno", "Dark"), 0, 2, 0b00010000, 22, 8, 0, 6, 85, 3, 0, 7, 1, 0, 0, 4, 10),
    r(m("Acid Rail", "Bass", "Analog", "Sustained", "Techno", "Dirty"), 2, 255, 0, 38, 55, 0, 5, 60, 2, 0, 7, 1, 16, 40, 10, 55),
    r(m("Hollow Pulse Bass", "Bass", "Analog", "Sustained", "Electronic", "Thin"), 4, 255, 0, 30, 20, 0, 4, 65, 2, 0, 7, 1, 0, 0, 6, 18),
    r(m("Growl Stack", "Bass", "Hybrid", "Sustained", "Electronic", "Dirty"), 18, 2, 0b00010000, 34, 28, 0, 5, 75, 3, 0, 7, 1, 16, 30, 8, 45),
    r(m("Sine Foundation", "Bass", "Digital", "Sustained", "Pop", "Clean"), 0, 255, 0, 40, 5, 0, 8, 90, 4, 0, 7, 1, 0, 0, 4, 0),
    r(m("Detuned Diesel", "Bass", "Analog", "Sustained", "Rock", "Thick"), 2, 2, 0b00010000, 36, 16, 0, 5, 80, 3, 0, 7, 1, 7, 20, 8, 30),
    r(m("Square Pocket", "Bass", "Analog", "Percussive", "Hip Hop", "Hard"), 1, 255, 0, 26, 24, 0, 2, 35, 2, 0, 7, 1, 0, 0, 4, 22),
    r(m("Wire Bass", "Bass", "Digital", "Sustained", "Electronic", "Bright"), 19, 255, 0b00000001, 42, 18, 0, 4, 70, 2, 0, 7, 1, 5, 18, 10, 15),
    // Lead
    r(m("Neon Filament", "Lead", "Digital", "Sustained", "Electronic", "Bright"), 2, 7, 0b00010000, 72, 20, 0, 4, 80, 3, 0, 7, 1, 4, 22, 18, 20),
    r(m("Glass Needle", "Lead", "Digital", "Sustained", "Ambient", "Clean"), 13, 255, 0b00000001, 78, 12, 1, 6, 70, 5, 0, 7, 1, 1, 28, 22, 5),
    r(m("Sync Razor", "Lead", "Analog", "Sustained", "Techno", "Hard"), 2, 1, 0b00110000, 68, 30, 0, 3, 75, 2, 0, 7, 1, 16, 28, 12, 40),
    r(m("Vocal Wire Lead", "Lead", "Hybrid", "Legato", "Pop", "Warm"), 26, 19, 0b00100000, 64, 16, 1, 5, 85, 4, 0, 7, 1, 5, 20, 16, 12),
    r(m("Brass Stab Lead", "Lead", "Analog", "Short", "Pop", "Hard"), 16, 255, 0, 58, 22, 0, 3, 40, 2, 0, 7, 1, 0, 0, 8, 18),
    r(m("Soft Reed Lead", "Lead", "Acoustic", "Legato", "World", "Soft"), 14, 255, 0b00100000, 55, 10, 2, 6, 80, 5, 0, 7, 1, 1, 22, 14, 4),
    r(m("Octave Spark", "Lead", "Digital", "Sustained", "Trance", "Bright"), 7, 2, 0b00010000, 80, 18, 0, 4, 78, 3, 0, 7, 1, 4, 25, 20, 15),
    r(m("Distorted Halo", "Lead", "Processed", "Sustained", "Rock", "Dirty"), 9, 255, 0, 62, 24, 0, 4, 82, 3, 0, 7, 1, 16, 45, 14, 60),
    r(m("Pulse Runner", "Lead", "Analog", "Sustained", "House", "Thin"), 5, 255, 0, 70, 28, 0, 3, 72, 2, 0, 7, 1, 5, 18, 12, 22),
    r(m("Nasal Solo", "Lead", "Hybrid", "Legato", "World", "Thin"), 31, 255, 0b00100000, 60, 14, 1, 5, 80, 4, 0, 7, 1, 1, 18, 12, 8),
    // Pad
    r(m("Velvet Horizon", "Pad", "Analog", "Sustained", "Ambient", "Warm"), 2, 3, 0b00010000, 48, 12, 12, 10, 90, 18, 0, 7, 1, 1, 35, 40, 4),
    r(m("Slow Choir Glass", "Pad", "Hybrid", "Sustained", "Cinematic", "Soft"), 30, 13, 0b00000011, 52, 8, 14, 12, 92, 20, 0, 7, 1, 3, 40, 45, 0),
    r(m("Analog Bloom", "Pad", "Analog", "Sustained", "Electronic", "Thick"), 2, 2, 0b00010000, 50, 14, 10, 10, 88, 16, 0, 7, 1, 5, 28, 32, 8),
    r(m("Frozen Strings", "Pad", "Hybrid", "Sustained", "Cinematic", "Cold"), 15, 3, 0b00000100, 46, 10, 16, 12, 94, 22, 0, 7, 1, 3, 42, 48, 0),
    r(m("Warm Drift", "Pad", "Analog", "Evolving", "Ambient", "Warm"), 8, 0, 0b00010000, 44, 10, 18, 14, 95, 24, 0, 7, 1, 1, 38, 42, 2),
    r(m("Dark Cathedral", "Pad", "Processed", "Sustained", "Cinematic", "Dark"), 23, 15, 0b00000010, 38, 12, 20, 14, 96, 26, 0, 7, 1, 3, 48, 50, 6),
    r(m("Soft Edge Wash", "Pad", "Analog", "Sustained", "Ambient", "Soft"), 8, 255, 0b00010000, 50, 8, 14, 12, 90, 20, 0, 7, 1, 1, 32, 38, 0),
    r(m("Hybrid Mist", "Pad", "Hybrid", "Evolving", "Ambient", "Wide"), 2, 30, 0b00000110, 54, 10, 16, 12, 92, 22, 0, 7, 1, 3, 36, 44, 4),
    r(m("Octave Halo Pad", "Pad", "Digital", "Sustained", "Electronic", "Bright"), 7, 13, 0b00010001, 58, 10, 12, 10, 88, 18, 0, 7, 1, 1, 30, 36, 2),
    r(m("Breath Pad", "Pad", "Hybrid", "Sustained", "Ambient", "Soft"), 26, 255, 0b00001100, 42, 8, 18, 14, 94, 24, 0, 7, 1, 1, 34, 40, 0),
    r(m("Wide Saw Cloud", "Pad", "Analog", "Sustained", "Trance", "Wide"), 2, 2, 0b00010000, 56, 16, 10, 10, 90, 16, 0, 7, 1, 5, 26, 30, 10),
    r(m("Thin Ice Pad", "Pad", "Digital", "Sustained", "Ambient", "Thin"), 3, 13, 0b00000001, 62, 8, 14, 12, 88, 20, 0, 7, 1, 1, 28, 34, 0),
    // Keys
    r(m("Dusty Clav Keys", "Keys", "Electric", "Percussive", "Funk", "Dirty"), 17, 255, 0, 55, 18, 0, 3, 20, 3, 0, 7, 1, 0, 0, 8, 18),
    r(m("Bell Tine", "Keys", "Digital", "Percussive", "Pop", "Bright"), 12, 255, 0b00000001, 70, 10, 0, 5, 15, 6, 0, 7, 1, 1, 22, 18, 0),
    r(m("Reed EP Sketch", "Keys", "Electric", "Sustained", "Pop", "Warm"), 14, 0, 0, 52, 12, 0, 6, 45, 5, 0, 7, 1, 5, 16, 12, 6),
    r(m("Glass Keys", "Keys", "Digital", "Percussive", "Ambient", "Clean"), 13, 12, 0b00000001, 68, 8, 0, 4, 18, 7, 0, 7, 1, 1, 24, 20, 0),
    r(m("Perc Organ Keys", "Keys", "Electric", "Percussive", "Rock", "Hard"), 25, 255, 0, 60, 14, 0, 2, 25, 2, 0, 7, 1, 0, 0, 6, 12),
    r(m("Hollow Keys", "Keys", "Analog", "Sustained", "Electronic", "Thin"), 10, 255, 0, 50, 10, 0, 5, 40, 4, 0, 7, 1, 1, 18, 14, 4),
    r(m("Soft Piano Synth", "Keys", "Hybrid", "Sustained", "Pop", "Soft"), 3, 0, 0b00000001, 48, 8, 0, 8, 50, 8, 0, 7, 1, 1, 20, 16, 0),
    r(m("Partial Keys", "Keys", "Digital", "Sustained", "Electronic", "Clean"), 2, 255, 0b00000001, 58, 10, 0, 6, 42, 5, 0, 7, 1, 5, 14, 10, 2),
    r(m("Pulse Keys", "Keys", "Analog", "Percussive", "House", "Bright"), 4, 255, 0, 62, 16, 0, 3, 22, 3, 0, 7, 1, 0, 0, 8, 10),
    r(m("Warm Square Keys", "Keys", "Analog", "Sustained", "Pop", "Warm"), 1, 3, 0, 50, 12, 0, 6, 48, 5, 0, 7, 1, 1, 16, 12, 4),
    // Arpeggiated
    r(m("Sixteenth Lattice", "Arpeggiated", "Digital", "Rhythmic", "Techno", "Bright"), 2, 255, 0, 58, 22, 0, 2, 20, 2, 1, 7, 2, 4, 18, 16, 12),
    r(m("Upward Glass Arp", "Arpeggiated", "Digital", "Rhythmic", "Trance", "Clean"), 13, 255, 0b00000001, 70, 12, 0, 2, 15, 3, 1, 7, 3, 1, 24, 22, 0),
    r(m("Random Spark Arp", "Arpeggiated", "Analog", "Rhythmic", "Electronic", "Bright"), 7, 255, 0, 64, 18, 0, 2, 18, 2, 6, 7, 2, 5, 16, 14, 10),
    r(m("Chord Pulse Arp", "Arpeggiated", "Analog", "Rhythmic", "House", "Warm"), 1, 2, 0b00010000, 52, 16, 0, 3, 30, 3, 7, 5, 1, 1, 20, 18, 8),
    r(m("Octave Climb", "Arpeggiated", "Analog", "Rhythmic", "Trance", "Thick"), 2, 255, 0b00010000, 60, 20, 0, 2, 22, 2, 1, 7, 3, 4, 20, 18, 12),
    r(m("Filtered Sequence Arp", "Arpeggiated", "Analog", "Rhythmic", "Techno", "Dark"), 2, 255, 0, 36, 35, 0, 2, 18, 2, 3, 7, 2, 0, 0, 10, 20),
    r(m("Downward Wire Arp", "Arpeggiated", "Digital", "Rhythmic", "Electronic", "Thin"), 19, 255, 0, 66, 14, 0, 2, 16, 2, 2, 7, 2, 5, 14, 12, 8),
    r(m("Triplet Neon Arp", "Arpeggiated", "Digital", "Rhythmic", "House", "Bright"), 5, 255, 0, 68, 18, 0, 2, 18, 2, 1, 8, 2, 4, 22, 20, 10),
    r(m("Slow Pad Arp", "Arpeggiated", "Hybrid", "Rhythmic", "Ambient", "Soft"), 3, 30, 0b00000010, 50, 10, 2, 6, 50, 8, 1, 3, 2, 1, 30, 32, 0),
    r(m("Sync Arp", "Arpeggiated", "Analog", "Rhythmic", "Techno", "Hard"), 2, 1, 0b00010000, 62, 26, 0, 2, 20, 2, 4, 7, 2, 16, 22, 12, 28),
    // Sequence
    r(m("Gate Pattern", "Sequence", "Analog", "Rhythmic", "Techno", "Hard"), 2, 255, 0, 48, 24, 0, 2, 10, 1, 5, 7, 1, 0, 0, 8, 18),
    r(m("Pulse Grid", "Sequence", "Digital", "Rhythmic", "House", "Bright"), 4, 255, 0, 60, 18, 0, 2, 12, 2, 5, 7, 1, 4, 16, 14, 10),
    r(m("Soft Step Bed", "Sequence", "Analog", "Rhythmic", "Ambient", "Soft"), 3, 255, 0, 46, 10, 1, 4, 30, 5, 5, 5, 1, 1, 22, 20, 0),
    r(m("Distorted Grid", "Sequence", "Processed", "Rhythmic", "Electronic", "Dirty"), 9, 255, 0, 50, 22, 0, 2, 12, 2, 5, 7, 1, 16, 35, 10, 50),
    r(m("Hollow Steps", "Sequence", "Analog", "Rhythmic", "Techno", "Thin"), 10, 255, 0, 54, 16, 0, 2, 14, 2, 5, 9, 1, 5, 12, 10, 8),
    r(m("Bright Sequence", "Sequence", "Digital", "Rhythmic", "Trance", "Bright"), 7, 255, 0b00000001, 72, 14, 0, 2, 16, 2, 5, 7, 2, 4, 20, 18, 6),
    // Plucked
    r(m("Short Glass Pluck", "Plucked", "Digital", "Plucked", "Pop", "Bright"), 13, 255, 0b00000001, 72, 10, 0, 2, 0, 3, 0, 7, 1, 1, 18, 14, 0),
    r(m("Clav Tick", "Plucked", "Electric", "Plucked", "Funk", "Hard"), 17, 255, 0, 58, 16, 0, 2, 0, 2, 0, 7, 1, 0, 0, 6, 14),
    r(m("Bell Pluck", "Plucked", "Digital", "Plucked", "Ambient", "Clean"), 12, 255, 0b00000001, 74, 8, 0, 3, 0, 5, 0, 7, 1, 1, 22, 18, 0),
    r(m("Soft Reed Pluck", "Plucked", "Acoustic", "Plucked", "World", "Soft"), 14, 255, 0, 52, 8, 0, 3, 0, 4, 0, 7, 1, 1, 16, 12, 0),
    r(m("Wire Pluck", "Plucked", "Digital", "Plucked", "Electronic", "Thin"), 19, 255, 0, 68, 14, 0, 2, 0, 3, 0, 7, 1, 5, 12, 10, 8),
    r(m("Hollow Pluck", "Plucked", "Analog", "Plucked", "Pop", "Thin"), 10, 255, 0, 56, 12, 0, 2, 0, 3, 0, 7, 1, 0, 0, 8, 4),
    r(m("Bright Pulse Pluck", "Plucked", "Analog", "Plucked", "House", "Bright"), 5, 255, 0, 70, 18, 0, 2, 0, 2, 0, 7, 1, 4, 14, 12, 10),
    r(m("Dark Pluck", "Plucked", "Analog", "Plucked", "Cinematic", "Dark"), 2, 255, 0, 34, 20, 0, 3, 0, 4, 0, 7, 1, 1, 16, 12, 8),
    // Synth
    r(m("Init Saw Plus", "Synth", "Analog", "Sustained", "Electronic", "Bright"), 2, 255, 0, 70, 16, 0, 4, 80, 3, 0, 7, 1, 0, 0, 10, 8),
    r(m("Dual Osc Hybrid", "Synth", "Hybrid", "Sustained", "Electronic", "Thick"), 2, 13, 0b00010001, 58, 14, 1, 6, 82, 5, 0, 7, 1, 5, 18, 16, 8),
    r(m("Formant Synth", "Synth", "Hybrid", "Sustained", "World", "Warm"), 26, 28, 0b00000010, 55, 12, 2, 6, 85, 6, 0, 7, 1, 1, 20, 16, 4),
    r(m("Comb Synth", "Synth", "Digital", "Sustained", "Electronic", "Bright"), 2, 255, 0b00000001, 64, 30, 0, 5, 75, 4, 0, 7, 1, 6, 18, 14, 10),
    r(m("Noise Sweep Synth", "Synth", "Processed", "Evolving", "Cinematic", "Dirty"), 2, 255, 0b00001000, 40, 20, 8, 10, 70, 12, 0, 7, 1, 1, 24, 22, 18),
    r(m("Unison Wall", "Synth", "Analog", "Sustained", "Trance", "Wide"), 2, 2, 0b00010000, 66, 18, 0, 5, 85, 4, 0, 7, 1, 5, 16, 14, 12),
    r(m("Sync Stack", "Synth", "Analog", "Sustained", "Techno", "Hard"), 2, 1, 0b00010000, 62, 24, 0, 4, 80, 3, 0, 7, 1, 16, 20, 10, 30),
    r(m("Digital Edge", "Synth", "Digital", "Sustained", "Electronic", "Hard"), 9, 11, 0b00000001, 74, 16, 0, 4, 78, 3, 0, 7, 1, 16, 18, 12, 25),
    // Strings
    r(m("Slow Bow Synth", "Strings", "Hybrid", "Bowed", "Cinematic", "Warm"), 15, 3, 0b00010000, 50, 10, 10, 10, 90, 14, 0, 7, 1, 1, 28, 30, 2),
    r(m("Ensemble Saw", "Strings", "Analog", "Sustained", "Pop", "Thick"), 2, 15, 0b00010000, 54, 12, 6, 8, 88, 10, 0, 7, 1, 5, 22, 24, 6),
    r(m("Soft String Pad", "Strings", "Hybrid", "Sustained", "Ambient", "Soft"), 15, 255, 0b00000010, 48, 8, 12, 10, 92, 16, 0, 7, 1, 1, 30, 32, 0),
    r(m("Octave Strings", "Strings", "Analog", "Sustained", "Cinematic", "Wide"), 15, 7, 0b00010000, 56, 10, 8, 8, 88, 12, 0, 7, 1, 1, 26, 28, 2),
    r(m("Dark Strings", "Strings", "Hybrid", "Bowed", "Cinematic", "Dark"), 15, 255, 0, 40, 12, 10, 10, 90, 14, 0, 7, 1, 1, 24, 26, 4),
    r(m("Bright Strings", "Strings", "Analog", "Sustained", "Pop", "Bright"), 15, 2, 0b00010000, 64, 10, 5, 8, 85, 10, 0, 7, 1, 5, 20, 22, 4),
    // Brass
    r(m("Soft Synth Brass", "Brass", "Analog", "Sustained", "Pop", "Warm"), 16, 255, 0, 52, 12, 3, 6, 75, 6, 0, 7, 1, 1, 18, 14, 6),
    r(m("Stab Brass", "Brass", "Analog", "Short", "Pop", "Hard"), 16, 2, 0, 58, 16, 0, 3, 30, 3, 0, 7, 1, 0, 0, 8, 14),
    r(m("Slow Brass Swell", "Brass", "Hybrid", "Sustained", "Cinematic", "Warm"), 16, 15, 0, 50, 10, 10, 8, 85, 12, 0, 7, 1, 1, 24, 22, 4),
    r(m("Bright Brass", "Brass", "Analog", "Sustained", "Pop", "Bright"), 16, 255, 0b00010000, 66, 14, 2, 5, 78, 5, 0, 7, 1, 5, 16, 12, 10),
    r(m("Dark Brass", "Brass", "Analog", "Sustained", "Cinematic", "Dark"), 16, 255, 0, 42, 14, 4, 6, 80, 7, 0, 7, 1, 1, 18, 14, 8),
    // Organ
    r(m("Drawbar Sketch", "Organ", "Electric", "Sustained", "Rock", "Warm"), 20, 21, 0, 62, 8, 0, 2, 95, 2, 0, 7, 1, 5, 14, 10, 8),
    r(m("Church Stack", "Organ", "Acoustic", "Sustained", "Cinematic", "Dark"), 23, 24, 0b00000001, 50, 6, 1, 4, 96, 8, 0, 7, 1, 1, 28, 26, 0),
    r(m("Perc Organ Hit", "Organ", "Electric", "Percussive", "Rock", "Hard"), 25, 20, 0, 64, 10, 0, 2, 20, 2, 0, 7, 1, 0, 0, 6, 12),
    r(m("Soft Pipe", "Organ", "Acoustic", "Sustained", "Ambient", "Soft"), 24, 255, 0, 48, 6, 2, 4, 94, 10, 0, 7, 1, 1, 24, 22, 0),
    r(m("Full Organ", "Organ", "Electric", "Sustained", "Rock", "Thick"), 22, 20, 0b00010000, 60, 8, 0, 2, 96, 3, 0, 7, 1, 5, 12, 8, 10),
    // Mallet
    r(m("Glass Mallet", "Mallet", "Digital", "Percussive", "Ambient", "Bright"), 13, 12, 0b00000001, 72, 8, 0, 3, 0, 6, 0, 7, 1, 1, 22, 18, 0),
    r(m("Soft Bell", "Mallet", "Digital", "Percussive", "Pop", "Soft"), 12, 255, 0b00000001, 66, 6, 0, 4, 5, 8, 0, 7, 1, 1, 24, 20, 0),
    r(m("Bright Mallet", "Mallet", "Digital", "Percussive", "Pop", "Bright"), 7, 12, 0b00000001, 76, 10, 0, 2, 0, 4, 0, 7, 1, 1, 16, 14, 0),
    r(m("Dark Mallet", "Mallet", "Hybrid", "Percussive", "Cinematic", "Dark"), 12, 255, 0, 40, 12, 0, 4, 8, 7, 0, 7, 1, 1, 20, 16, 4),
    // Guitar
    r(m("Synth Guitar Pluck", "Guitar", "Electric", "Plucked", "Pop", "Bright"), 17, 2, 0, 58, 14, 0, 3, 5, 4, 0, 7, 1, 5, 12, 10, 8),
    r(m("Muted Guitar Sketch", "Guitar", "Electric", "Short", "Rock", "Dark"), 17, 255, 0, 40, 16, 0, 2, 0, 2, 0, 7, 1, 0, 0, 6, 12),
    r(m("Bright Guitar", "Guitar", "Electric", "Plucked", "Pop", "Bright"), 4, 17, 0, 68, 12, 0, 3, 8, 4, 0, 7, 1, 5, 14, 12, 6),
    r(m("Soft Guitar", "Guitar", "Acoustic", "Plucked", "World", "Soft"), 14, 3, 0, 50, 8, 0, 4, 10, 6, 0, 7, 1, 1, 16, 14, 0),
    // Woodwind
    r(m("Reed Sketch", "Woodwind", "Acoustic", "Legato", "World", "Warm"), 14, 255, 0b00100000, 54, 8, 2, 5, 82, 5, 0, 7, 1, 1, 16, 12, 2),
    r(m("Soft Flute Synth", "Woodwind", "Acoustic", "Legato", "Ambient", "Soft"), 0, 3, 0b00101000, 58, 6, 3, 6, 85, 6, 0, 7, 1, 1, 18, 14, 0),
    r(m("Nasal Reed", "Woodwind", "Hybrid", "Legato", "World", "Thin"), 31, 14, 0b00100000, 56, 10, 2, 5, 80, 5, 0, 7, 1, 1, 14, 10, 4),
    // Vocal
    r(m("Ah Choir", "Vocal", "Hybrid", "Sustained", "Cinematic", "Warm"), 26, 30, 0b00000010, 52, 8, 10, 10, 90, 14, 0, 7, 1, 1, 30, 32, 0),
    r(m("Oo Pad", "Vocal", "Hybrid", "Sustained", "Ambient", "Soft"), 29, 255, 0b00000010, 48, 8, 12, 12, 92, 16, 0, 7, 1, 1, 32, 34, 0),
    r(m("Breath Voice", "Vocal", "Hybrid", "Sustained", "Ambient", "Thin"), 26, 255, 0b00001000, 50, 6, 8, 10, 88, 14, 0, 7, 1, 1, 26, 28, 0),
    r(m("Formant Choir", "Vocal", "Hybrid", "Sustained", "Cinematic", "Wide"), 30, 26, 0b00010010, 54, 10, 10, 10, 90, 16, 0, 7, 1, 3, 28, 30, 2),
    // Soundscape
    r(m("Slow Drift Field", "Soundscape", "Evolving", "Sustained", "Ambient", "Wide"), 3, 30, 0b00000110, 46, 8, 20, 16, 96, 28, 0, 7, 1, 3, 42, 48, 0),
    r(m("Granular Fog", "Soundscape", "Processed", "Evolving", "Ambient", "Soft"), 2, 255, 0b00000100, 42, 8, 18, 14, 94, 26, 0, 7, 1, 3, 40, 46, 0),
    r(m("Spectral Tide", "Soundscape", "Hybrid", "Evolving", "Cinematic", "Cold"), 13, 255, 0b00000010, 50, 10, 16, 14, 94, 24, 0, 7, 1, 3, 38, 44, 2),
    r(m("Dark Drone Bed", "Soundscape", "Analog", "Sustained", "Cinematic", "Dark"), 2, 0, 0b00010000, 32, 14, 22, 16, 98, 30, 0, 7, 1, 1, 36, 42, 8),
    r(m("Evolving Mist", "Soundscape", "Evolving", "Evolving", "Ambient", "Soft"), 8, 26, 0b00000110, 48, 8, 18, 14, 95, 26, 0, 7, 1, 3, 40, 46, 0),
    r(m("Wide Noise Field", "Soundscape", "Processed", "Sustained", "Ambient", "Wide"), 2, 255, 0b00001100, 40, 10, 16, 14, 94, 24, 0, 7, 1, 1, 34, 40, 6),
    r(m("Frozen Grain", "Soundscape", "Processed", "Evolving", "Cinematic", "Cold"), 13, 255, 0b00000100, 44, 8, 20, 16, 96, 28, 0, 7, 1, 3, 44, 50, 0),
    r(m("Deep Space Wash", "Soundscape", "Hybrid", "Sustained", "Ambient", "Dark"), 0, 15, 0b00000110, 36, 10, 24, 18, 98, 32, 0, 7, 1, 3, 46, 52, 2),
    // FX
    r(m("Rise Sweep", "FX", "Processed", "Evolving", "Cinematic", "Bright"), 2, 255, 0b00001000, 20, 30, 16, 8, 40, 10, 0, 7, 1, 1, 28, 24, 12),
    r(m("Fall Sweep", "FX", "Processed", "Evolving", "Cinematic", "Dark"), 2, 255, 0b00001000, 70, 28, 0, 16, 20, 18, 0, 7, 1, 1, 26, 22, 10),
    r(m("Noise Burst", "FX", "Processed", "Short", "Electronic", "Dirty"), 2, 255, 0b00001000, 55, 20, 0, 2, 0, 3, 0, 7, 1, 16, 20, 8, 35),
    r(m("Metallic Hit", "FX", "Digital", "Percussive", "Cinematic", "Hard"), 12, 19, 0b00000001, 68, 24, 0, 3, 0, 6, 0, 7, 1, 1, 22, 16, 8),
    r(m("Swell Whoosh", "FX", "Processed", "Evolving", "Cinematic", "Wide"), 3, 255, 0b00001100, 40, 16, 14, 10, 50, 16, 0, 7, 1, 3, 32, 30, 6),
    r(m("Distorted Whoosh", "FX", "Processed", "Evolving", "Electronic", "Dirty"), 9, 255, 0b00001000, 48, 22, 10, 8, 40, 12, 0, 7, 1, 16, 40, 18, 55),
    r(m("Comb FX", "FX", "Digital", "Sustained", "Electronic", "Bright"), 2, 255, 0b00000001, 60, 40, 2, 6, 60, 8, 0, 7, 1, 6, 24, 18, 8),
    r(m("Grain Scatter", "FX", "Processed", "Rhythmic", "Ambient", "Thin"), 2, 255, 0b00000100, 52, 12, 0, 4, 20, 6, 6, 7, 2, 4, 20, 16, 4),
    // Drums
    r(m("Synth Kick", "Drums", "Electronic", "Percussive", "House", "Hard"), 0, 255, 0, 28, 10, 0, 2, 0, 2, 0, 7, 1, 0, 0, 2, 20),
    r(m("Noise Snare", "Drums", "Electronic", "Percussive", "Techno", "Dirty"), 1, 255, 0b00001000, 55, 18, 0, 2, 0, 2, 0, 7, 1, 16, 18, 4, 30),
    r(m("Click Hat", "Drums", "Electronic", "Short", "House", "Bright"), 5, 255, 0b00001000, 78, 12, 0, 1, 0, 1, 0, 7, 1, 0, 0, 2, 8),
    r(m("Tom Sweep", "Drums", "Electronic", "Percussive", "Electronic", "Warm"), 0, 2, 0, 36, 14, 0, 3, 0, 3, 0, 7, 1, 0, 0, 4, 12),
    r(m("Perc Hit", "Drums", "Electronic", "Percussive", "Hip Hop", "Hard"), 12, 255, 0b00001000, 62, 16, 0, 2, 0, 2, 0, 7, 1, 0, 0, 4, 16),
    // Percussion
    r(m("Wood Tick", "Percussion", "Acoustic", "Short", "World", "Dry"), 17, 255, 0, 60, 10, 0, 1, 0, 1, 0, 7, 1, 0, 0, 2, 4),
    r(m("Metal Ping", "Percussion", "Digital", "Percussive", "Electronic", "Bright"), 12, 255, 0b00000001, 74, 14, 0, 2, 0, 4, 0, 7, 1, 1, 16, 10, 2),
    r(m("Soft Shaker", "Percussion", "Acoustic", "Rhythmic", "Pop", "Soft"), 3, 255, 0b00001000, 70, 8, 0, 2, 10, 2, 5, 9, 1, 0, 0, 6, 0),
    r(m("Low Boom", "Percussion", "Hybrid", "Percussive", "Cinematic", "Dark"), 0, 255, 0b00001000, 24, 12, 0, 4, 10, 6, 0, 7, 1, 1, 28, 12, 10),
];

/// Initialize Preset: a basic sawtooth (source A, wide unison on), AHDSR 1 and Velocity on
/// Master Vol, Ctrl C (CC 74 Brightness) on Filter 1 Cutoff; everything else at its default.
pub fn init_pairs(list: &[Param]) -> Vec<(u32, f32)> {
    use am::*;
    let mut v: Vec<(u32, f32)> = list.iter().map(|p| (p.id, p.default)).collect();
    let mut put = |id: u32, x: f32| {
        if let Some(e) = v.iter_mut().find(|e| e.0 == id) {
            e.1 = x;
        }
    };
    put(278, 0.0);
    put(301, 2.0);
    put(alchemy::VOICE + 2, 1.0);
    put(8, 1.0);
    put(9, 0.0);
    put(10, 0.0);
    put(4, 0.5);
    put(5, 0.0);
    put(85, 0.75);
    put(ahd(0, AH_A), 0.0);
    put(ahd(0, AH_D), 0.0);
    put(ahd(0, AH_S), 1.0);
    put(ahd(0, AH_R), 0.3);
    {
        put(ap::id(0, ap::U1), 1.0);
        put(ap::id(0, ap::U1 + 1), 2.0);
        for (k, x) in ap::unit_defaults(0, 2).into_iter().enumerate() {
            put(ap::id(0, ap::U1 + 2 + k as u32), x);
        }
    }
    put(alchemy::MORPH, 1.0);
    put(75, 0.5);
    put(76, 0.0);
    for (n, (tgt, src, d)) in [(94u32, code(K_AHD, 0), 1.0f32), (94, code(K_NOTE, 0), 0.5), (85, code(K_MIDI, 4), 0.5)].into_iter().enumerate() {
        put(route(n, RT_TARGET), tgt as f32);
        put(route(n, RT_SRC), src);
        put(route(n, RT_ON), 1.0);
        put(route(n, RT_DEPTH), d);
    }
    store_snapshots(&mut v);
    v
}

fn put(pairs: &mut [(u32, f32)], id: u32, x: f32) {
    if let Some(e) = pairs.iter_mut().find(|e| e.0 == id) {
        e.1 = x;
    }
}

/// Copy the 16 Perform values into every Transform snapshot. Loading a snapshot id turns the
/// pad on, and the pad then plays the snapshots rather than the Perform knobs; leftover Logic
/// defaults (Octave Osc 0.868) would drop source B an octave.
fn store_snapshots(pairs: &mut [(u32, f32)]) {
    let mut perf = [0.0f32; 16];
    for (i, slot) in perf.iter_mut().enumerate() {
        *slot = pairs.iter().find(|e| e.0 == i as u32 + 1).map(|e| e.1).unwrap_or(0.0);
    }
    for k in 0..8 {
        for (i, &v) in perf.iter().enumerate() {
            put(pairs, alchemy::snapv(k, i), v);
        }
    }
}

fn pct(x: u8) -> f32 {
    x as f32 / 100.0
}

fn expand(rec: &Rec) -> Vec<(u32, f32)> {
    let mut p = init_pairs(all_params());
    let f = rec.flags;
    // sources
    put(&mut p, 277, 1.0);
    put(&mut p, 278, if rec.b == 255 { 0.0 } else { 1.0 });
    put(&mut p, 279, 0.0);
    put(&mut p, 280, 0.0);
    put(&mut p, 297, 1.0);
    put(&mut p, 301, rec.a as f32);
    put(&mut p, 293, if f & 1 != 0 { 1.0 } else { 0.0 });
    put(&mut p, 309, if f & 2 != 0 { 1.0 } else { 0.0 });
    put(&mut p, 313, if f & 4 != 0 { 1.0 } else { 0.0 });
    put(&mut p, 305, if f & 8 != 0 { 1.0 } else { 0.0 });
    if rec.b != 255 {
        put(&mut p, 298, 1.0);
        put(&mut p, 302, rec.b as f32);
        put(&mut p, 20, 0.55);
        put(&mut p, 24, 0.15);
    }
    if f & 16 != 0 {
        put(&mut p, 220, 4.0);
        // Wide Unison spreads over ±2 semitones: 0.06 is about ±12 cents, 0.03 about ±6
        put(&mut p, 216, if matches!(rec.meta.category, "Bass" | "Brass" | "Organ") { 0.03 } else { 0.06 });
        put(&mut p, 9, 0.45);
    }
    if f & 32 != 0 {
        put(&mut p, 371, 2.0); // Legato
        put(&mut p, 376, 1.0);
        put(&mut p, 98, 0.12);
    }
    // drums / percussion: short, often pitched down
    if matches!(rec.meta.category, "Drums" | "Percussion") {
        put(&mut p, 96, if rec.meta.name.contains("Kick") || rec.meta.name.contains("Boom") { -24.0 } else if rec.meta.name.contains("Hat") || rec.meta.name.contains("Tick") { 12.0 } else { -12.0 });
        put(&mut p, 376, 8.0);
    }
    // filter / amp
    put(&mut p, 85, pct(rec.cut));
    put(&mut p, 86, pct(rec.res));
    put(&mut p, 2, pct(rec.cut));
    put(&mut p, 364, 1.0);
    put(&mut p, 365, if rec.res > 40 { 1.0 } else { 10.0 });
    put(&mut p, am::ahd(0, am::AH_A), rec.att as f32 / 10.0);
    put(&mut p, am::ahd(0, am::AH_D), rec.dec as f32 / 10.0);
    put(&mut p, am::ahd(0, am::AH_S), pct(rec.sus));
    put(&mut p, am::ahd(0, am::AH_R), rec.rel as f32 / 10.0);
    // the Perform envelope knobs are linked to AHDSR 1: they must say the same times, or the
    // envelope depends on which of the two is loaded last
    for (s, v) in [rec.att as f32 / 10.0, rec.dec as f32 / 10.0, pct(rec.sus), rec.rel as f32 / 10.0].into_iter().enumerate() {
        put(&mut p, 13 + s as u32, alchemy::envlink::stage_to_knob(s, v));
    }
    put(&mut p, 5, pct(rec.delay));
    put(&mut p, 6, pct(rec.drive));
    put(&mut p, 1, 0.35 + pct(rec.drive) * 0.3);
    // LFO 1 → cutoff on pads / soundscapes / evolving sounds
    if rec.att >= 8 || matches!(rec.meta.sub, "Evolving") {
        put(&mut p, am::lfo(0, am::LF_EXISTS), 1.0);
        put(&mut p, 100, 0.18 + pct(rec.cut) * 0.4);
        put(&mut p, am::lfo(0, am::LF_SHAPE), 2.0);
        put(&mut p, am::route(3, am::RT_TARGET), 85.0);
        put(&mut p, am::route(3, am::RT_SRC), am::code(am::K_LFO, 0));
        put(&mut p, am::route(3, am::RT_ON), 1.0);
        put(&mut p, am::route(3, am::RT_DEPTH), 0.28);
    }
    // arp
    put(&mut p, arp::MODE, rec.arp as f32);
    put(&mut p, arp::RATE, rec.arp_rate as f32);
    put(&mut p, arp::OCTAVE, rec.arp_oct as f32);
    put(&mut p, arp::SYNC, 1.0);
    // FX rack Main slot 0
    if rec.fx > 0 {
        put(&mut p, fx::id(0, 0, 0), rec.fx as f32);
        put(&mut p, fx::id(0, 0, 1), 1.0);
        // Every knob gets the effect's own default, as picking it in the window does. Left at the
        // parameters' 0.5 the Delay runs two resonant filters in its loop and never dies away.
        for (i, k) in fx::knobs(rec.fx as usize).iter().enumerate() {
            let v = match k.name {
                "Mix" | "Wet" | "Tube" => pct(rec.fx_mix),
                // Modulation FX: 0.4 sweeps the pitch by about ±35 cents, 0.1 by about ±9
                "Depth" if rec.fx == 5 => 0.1,
                _ => k.def,
            };
            put(&mut p, fx::id(0, 0, 2 + i as u32), fx::unscale(k, v));
        }
    }
    // Transform snapshots follow the Perform knobs, then brighter / darker corners
    store_snapshots(&mut p);
    for k in 0..8 {
        put(&mut p, alchemy::snapv(k, 1), (pct(rec.cut) + (k as f32 - 3.5) * 0.04).clamp(0.0, 1.0));
        put(&mut p, alchemy::snapv(k, 4), (pct(rec.delay) + (k as f32) * 0.03).clamp(0.0, 1.0));
    }
    p
}

/// Factory preset names, in library order.
pub fn names() -> Vec<&'static str> {
    RECS.iter().map(|r| r.meta.name).collect()
}

pub fn is_factory(name: &str) -> bool {
    RECS.iter().any(|r| r.meta.name == name)
}

pub fn meta(name: &str) -> Option<Meta> {
    RECS.iter().find(|r| r.meta.name == name).map(|r| r.meta)
}

/// Full parameter dump for a factory preset (Initialize Preset plus the recipe).
pub fn setting(name: &str) -> Option<Vec<(u32, f32)>> {
    RECS.iter().find(|r| r.meta.name == name).map(expand)
}

pub fn all_meta() -> impl Iterator<Item = Meta> {
    RECS.iter().map(|r| r.meta)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alchemy::Alchemy;
    use lg_dsp::{Instrument, Plugin};
    use std::collections::BTreeSet;

    const CATS: &[&str] = &["Arpeggiated", "Bass", "Brass", "Drums", "FX", "Guitar", "Keys", "Lead", "Mallet", "Organ", "Pad", "Percussion", "Plucked", "Sequence", "Soundscape", "Strings", "Synth", "Vocal", "Woodwind"];

    #[test]
    fn factory_library_covers_every_category() {
        assert!(RECS.len() >= 100, "{}", RECS.len());
        let mut names = BTreeSet::new();
        for r in RECS {
            assert!(names.insert(r.meta.name), "duplicate {}", r.meta.name);
            assert!(CATS.contains(&r.meta.category), "{}", r.meta.category);
        }
        for c in CATS {
            assert!(RECS.iter().any(|r| r.meta.category == *c), "no preset in {c}");
        }
    }

    #[test]
    fn every_factory_preset_sounds_and_differs_from_default() {
        let rate = 48000.0;
        for rec in RECS {
            let mut a = Alchemy::new(rate);
            for (id, v) in setting(rec.meta.name).unwrap() {
                a.set(id, v);
            }
            a.note_on(if matches!(rec.meta.category, "Bass" | "Drums" | "Percussion") { 36 } else { 60 }, 100);
            let mut l = vec![0.0; 8192];
            let mut r = vec![0.0; 8192];
            a.render(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()), "{}", rec.meta.name);
            let e: f32 = l.iter().map(|x| x * x).sum();
            assert!(e > 1e-8, "{} silent", rec.meta.name);
            let init = init_pairs(all_params());
            assert!(setting(rec.meta.name).unwrap().iter().any(|(id, v)| {
                let d = init.iter().find(|p| p.0 == *id).map(|p| p.1).unwrap_or(0.0);
                (*v - d).abs() > 1e-4
            }), "{} matches Initialize Preset", rec.meta.name);
        }
    }

    #[test]
    fn factory_snapshots_keep_octave_osc() {
        let init = init_pairs(all_params());
        assert!((init.iter().find(|p| p.0 == 4).unwrap().1 - 0.5).abs() < 1e-6);
        for k in 0..8 {
            let v = init.iter().find(|p| p.0 == alchemy::snapv(k, 3)).unwrap().1;
            assert!((v - 0.5).abs() < 1e-6, "init snapshot {k} Octave Osc {v}");
        }
        for rec in RECS {
            let p = setting(rec.meta.name).unwrap();
            assert!((p.iter().find(|e| e.0 == 4).unwrap().1 - 0.5).abs() < 1e-6, "{}", rec.meta.name);
            for k in 0..8 {
                let v = p.iter().find(|e| e.0 == alchemy::snapv(k, 3)).unwrap().1;
                assert!((v - 0.5).abs() < 1e-6, "{} snapshot {k} Octave Osc {v}", rec.meta.name);
            }
        }
    }

    const RATE: f32 = 48000.0;

    fn loaded(name: &str, sets: &[(u32, f32)]) -> Alchemy {
        let mut a = Alchemy::new(RATE);
        for (id, v) in setting(name).unwrap().iter().chain(sets) {
            a.set(*id, *v);
        }
        a
    }

    fn render(a: &mut Alchemy, secs: f32) -> [Vec<f32>; 2] {
        let n = (secs * RATE) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for (l, r) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            a.render(l, r);
        }
        [l, r]
    }

    /// Level of `hz` in a Hann-windowed stereo stretch.
    fn level(x: &[Vec<f32>; 2], hz: f32) -> f32 {
        let c = 2.0 * (std::f64::consts::TAU * hz as f64 / RATE as f64).cos();
        let mut sum = 0.0;
        for ch in x {
            let (mut s1, mut s2) = (0.0f64, 0.0f64);
            for (i, &v) in ch.iter().enumerate() {
                let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / ch.len() as f64).cos();
                let s0 = v as f64 * w + c * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            sum += (s1 * s1 + s2 * s2 - c * s1 * s2).max(0.0) / (ch.len() as f64).powi(2);
        }
        sum.sqrt() as f32
    }

    fn pitched(rec: &Rec) -> bool {
        !matches!(rec.meta.category, "Drums" | "Percussion" | "FX")
    }

    /// Every pitched preset plays the key it is given: around the strongest of the note's first
    /// harmonics, no peak of half the level or more is over 15 cents away.
    #[test]
    fn factory_presets_play_in_tune() {
        let mut bad = Vec::new();
        for rec in RECS.iter().filter(|r| pitched(r)) {
            // (the arpeggiator off: one long note)
            let mut a = loaded(rec.meta.name, &[(arp::MODE, 0.0)]);
            let hz = lg_dsp::midi_hz(72.0);
            a.note_on(72, 100);
            // a sound that dies away is measured while it plays, a slow one once it is up
            let short = rec.sus <= 20;
            render(&mut a, if short { 0.01 } else { 0.1 + rec.att as f32 / 10.0 });
            let x = render(&mut a, if short { 0.5 } else { 1.5 });
            let h = (1..=4).map(|h| (h as f32, level(&x, hz * h as f32))).fold((1.0, 0.0), |m, e| if e.1 > m.1 { e } else { m }).0;
            let scan: Vec<(f32, f32)> = (-50..=50).map(|k| k as f32 * 3.0).map(|c| (c, level(&x, hz * h * 2f32.powf(c / 1200.0)))).collect();
            let top = scan.iter().fold(0.0f32, |m, e| m.max(e.1));
            let peaks: Vec<f32> = scan.windows(3).filter(|w| w[1].1 >= top * 0.5 && w[1].1 >= w[0].1 && w[1].1 > w[2].1).map(|w| w[1].0).collect();
            if top < 1e-5 || peaks.is_empty() || peaks.iter().any(|c| c.abs() > 15.0) {
                bad.push(format!("{}: harmonic {h} peaks at {peaks:?} cents (level {top:.5})", rec.meta.name));
            }
            let (low, note) = (level(&x, hz * 0.5), level(&x, hz * h));
            if low > note * 0.6 {
                bad.push(format!("{}: an octave low ({low:.4} against {note:.4})", rec.meta.name));
            }
        }
        assert!(bad.is_empty(), "{} out of tune:\n{}", bad.len(), bad.join("\n"));
    }

    /// The arpeggiated presets step through the held key's octaves and nothing else.
    #[test]
    fn factory_arpeggios_play_the_held_key() {
        let mut bad = Vec::new();
        for rec in RECS.iter().filter(|r| r.arp > 0 && pitched(r)) {
            // (dry, so a step holds its own note only)
            let mut a = loaded(rec.meta.name, &[(fx::id(0, 0, 1), 0.0), (5, 0.0), (6, 0.0)]);
            a.set_tempo(60.0);
            a.note_on(60, 100);
            let step = arp::RATE_BEATS[rec.arp_rate as usize];
            let mut heard = Vec::new();
            for k in 0..8 {
                let x = render(&mut a, step);
                let semis: Vec<(u8, f32)> = (55..=96).map(|n| (n, level(&x, lg_dsp::midi_hz(n as f32)))).collect();
                let top = semis.iter().fold(0.0f32, |m, e| m.max(e.1));
                // the step's note is its lowest strong partial
                let n = semis.windows(3).find(|w| w[1].1 >= top * 0.4 && w[1].1 >= w[0].1 && w[1].1 >= w[2].1).map(|w| w[1].0).unwrap_or(0);
                heard.push(n);
                let up = 60 + 12 * (k % rec.arp_oct);
                if top < 1e-4 || n < 60 || (n - 60) % 12 != 0 || (n - 60) / 12 >= rec.arp_oct || (rec.arp == 1 && n != up) {
                    bad.push(format!("{} step {k}: note {n} level {top:.5}", rec.meta.name));
                }
            }
            if rec.arp_oct > 1 && heard.iter().all(|n| *n == heard[0]) {
                bad.push(format!("{}: stays on one note {heard:?}", rec.meta.name));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// Every preset, arpeggiator and effects as they are, falls silent once the key is let go.
    #[test]
    fn factory_presets_fall_silent() {
        let mut bad = Vec::new();
        for rec in RECS {
            let mut a = loaded(rec.meta.name, &[]);
            a.note_on(60, 100);
            let on = render(&mut a, 1.0 + rec.att as f32 / 10.0);
            a.note_off(60);
            // (the envelope's release and the reverb / delay tails)
            render(&mut a, rec.rel as f32 / 10.0 * 2.0 + 8.0);
            let peak = |x: &[Vec<f32>; 2]| x.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
            let (on, off) = (peak(&on), peak(&render(&mut a, 0.5)));
            if off > 1e-3 || on < 1e-3 || on > 2.0 {
                bad.push(format!("{}: {on:.4} playing, {off:.5} after the release", rec.meta.name));
            }
        }
        assert!(bad.is_empty(), "{} presets:\n{}", bad.len(), bad.join("\n"));
    }

    /// The Perform envelope knobs say what AHDSR 1 says, so the order they load in is no matter.
    #[test]
    fn factory_envelopes_match_their_knobs() {
        for rec in RECS {
            let p = setting(rec.meta.name).unwrap();
            let g = |id: u32| p.iter().find(|e| e.0 == id).unwrap().1;
            for s in 0..4 {
                let (stage, knob) = (g(alchemy::envlink::stage_param(s)), alchemy::envlink::knob_to_stage(s, g(13 + s as u32)));
                assert!((stage - knob).abs() < 0.02 + stage * 0.01, "{} stage {s}: {stage} against {knob}", rec.meta.name);
            }
        }
    }

    /// The granular sources' sound has the key's pitch at every rate the engine and the sample
    /// may have.
    #[test]
    fn grains_keep_their_pitch_at_every_rate() {
        for (rate, sample) in [(44100.0, None), (48000.0, None), (96000.0, None), (48000.0, Some(44100.0)), (96000.0, Some(48000.0f32))] {
            let mut a = Alchemy::new(rate);
            // source A alone, granular, no velocity on the level
            for (id, v) in [(277, 1.0), (278, 0.0), (279, 0.0), (280, 0.0), (297, 0.0), (313, 1.0), (293, 0.0), (309, 0.0), (5, 0.0)] {
                a.set(id, v);
            }
            if let Some(sr) = sample {
                let w: Vec<f32> = (0..sr as usize).map(|i| (i as f32 / sr * 261.63 * std::f32::consts::TAU).sin()).collect();
                a.set_granular_sample(w, sr, 261.63);
            }
            a.note_on(69, 100);
            let mut l = vec![0.0; rate as usize];
            let mut r = l.clone();
            a.render(&mut l, &mut r);
            // (each grain starts at a phase of its own: the power over short windows)
            let level = |hz: f32| -> f64 {
                l[rate as usize / 4..].chunks_exact(rate as usize / 12).map(|w| {
                    let (mut re, mut im) = (0.0f64, 0.0f64);
                    for (i, x) in w.iter().enumerate() {
                        let t = i as f64 / rate as f64 * hz as f64 * std::f64::consts::TAU;
                        let win = 1.0 - (i as f64 / w.len() as f64 * std::f64::consts::TAU).cos();
                        re += *x as f64 * win * t.cos();
                        im += *x as f64 * win * t.sin();
                    }
                    re * re + im * im
                }).sum()
            };
            // (against a semitone below and above, and what a rate mix-up would give)
            for wrong in [1.0595, 0.9439, 48.0 / 44.1, 44.1 / 48.0, 0.5f32] {
                assert!(level(440.0) > level(440.0 * wrong) * 2.0, "{rate} {sample:?}: {} against {} at ×{wrong}", level(440.0), level(440.0 * wrong));
            }
        }
    }
}
