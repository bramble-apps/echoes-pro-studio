//! Bramble Studio's audio effects: from-scratch stand-ins for Logic Pro's built-in plug-ins, all
//! on lg-dsp's `Effect` interface.
//!
//! - Parameter ids are the float index in Logic's saved parameter block: counting from the 16th
//!   byte after the "GAMETSPP" tag (the block id and one reserved zero word come first). That is
//!   the "project index" of the research's parameter maps (preset index - 1), and for Channel EQ
//!   it makes the Low Cut's on switch float 0.
//! - Every effect renders stereo in place, allocation-free in `process` (buffers are sized from
//!   the sample rate in `new`), and denormal-safe (feedback paths flush tiny values).
//! - `by_logic_name` builds the stand-in for a plug-in name as a project gives it (the display
//!   name or the short form in the AuCU, e.g. "St-Delay", "Space D"); `list` pairs Logic's names
//!   with ours. Apple-branded names get working names of our own: "Chroma Hall Verb" for
//!   ChromaVerb, "Space Convolver" for Space Designer, "Chroma Saturator" for ChromaGlow, "Amp
//!   Sculptor" / "Bass Amp Sculptor" for Amp Designer / Bass Amp Designer, "Stomp Board" for
//!   Pedalboard, "Mastering Chain" for Mastering Assistant (final names still to be chosen).
//! - Look-ahead units (Limiter, Adaptive Limiter in NoOver mode, Noise Gate and Enveloper with
//!   Lookahead, Mastering Chain's limiter) report their delay through `Effect::latency`.
//! - Pedalboard's pedals live in their own sub-records of the AuCU, not in its float block: build
//!   it with `stomp::Pedalboard::from_aucu(payload, rate)` to get them (by_logic_name gives an
//!   empty board).
//! - tests/reference.rs compares against Logic's own renders of a test signal when the private
//!   research folder is present (read at test time, never copied here).

pub mod util;
pub mod ir_files;
pub mod channel_eq;
pub mod compressor;
pub mod limiter;
pub mod noise_gate;
pub mod chroma_verb;
pub mod convolve;
pub mod space_convolver;
pub mod delays;
pub mod modulation;
pub mod autofilter;
pub mod distortion;
pub mod dynamics;
pub mod vintage_eq;
pub mod chroma_glow;
pub mod phat_fx;
pub mod amp;
pub mod multipressor;
pub mod stomp;
pub mod mastering;
pub mod kit;
pub mod remix_fx;
pub mod pedals;
pub mod pedalboard;
pub mod beat_breaker;
pub mod step_fx;
pub mod delay_designer;
pub mod meters;
pub mod more_fx;
pub mod verbs;
pub mod pitchfx;
pub mod evoc;
pub mod match_eq;
pub mod surround;
pub mod plugfmt;
pub mod legacy;
pub mod autosampler;
pub mod avail;
pub mod io_util;
pub mod distrib;
pub mod natsur;

use lg_dsp::Effect;

/// (Logic's plug-in name, our name).
const NAMES: &[(&str, &str)] = &[
    ("Channel EQ", "Channel EQ"),
    ("Compressor", "Compressor"),
    ("Limiter", "Limiter"),
    ("Adaptive Limiter", "Adaptive Limiter"),
    ("Noise Gate", "Noise Gate"),
    ("ChromaVerb", "Chroma Hall Verb"),
    ("Space Designer", "Space Convolver"),
    ("Stereo Delay", "Stereo Delay"),
    ("Tape Delay", "Tape Delay"),
    ("Echo", "Echo"),
    ("Chorus", "Chorus"),
    ("Ensemble", "Ensemble"),
    ("Flanger", "Flanger"),
    ("Phaser", "Phaser"),
    ("Microphaser", "Microphaser"),
    ("Tremolo", "Tremolo"),
    ("AutoFilter", "AutoFilter"),
    ("Distortion", "Distortion"),
    ("Overdrive", "Overdrive"),
    ("Bitcrusher", "Bitcrusher"),
    ("Clip Distortion", "Clip Distortion"),
    ("Exciter", "Exciter"),
    ("DeEsser 2", "DeEsser 2"),
    ("Gain", "Gain"),
    ("Enveloper", "Enveloper"),
    ("Vintage Graphic EQ", "Vintage Graphic EQ"),
    ("Vintage Tube EQ", "Vintage Tube EQ"),
    ("Vintage Console EQ", "Vintage Console EQ"),
    ("ChromaGlow", "Chroma Saturator"),
    ("Phat FX", "Phat FX"),
    ("Amp Designer", "Amp Sculptor"),
    ("Bass Amp Designer", "Bass Amp Sculptor"),
    ("Multipressor", "Multipressor"),
    ("Pedalboard", "Stomp Board"),
    ("Robo Flanger", "Robo Flanger"),
    ("Total Tremolo", "Total Tremolo"),
    ("Blue Echo", "Blue Echo"),
    ("Tru-Tape Delay", "Tru-Tape Delay"),
    ("Vintage Drive", "Vintage Drive"),
    ("Delay Designer", "Delay Designer"),
    ("Mastering Assistant", "Mastering Chain"),
    ("Remix FX", "Remix FX"),
    ("Beat Breaker", "Beat Breaker"),
    ("Step FX", "Step FX"),
];

/// Studio's own names for Logic plug-ins: (Logic's name, the name Studio shows). Internal ids,
/// saved settings and what a .logicx carries stay Logic's names; only what the user reads is
/// swapped (`shown`), and a project or setting naming either one loads (`logic_name`). Add more
/// renames here, in this one place.
pub const SHOWN: &[(&str, &str)] = &[
    ("Candy Fuzz", "Bonbon Fuzz"),
    ("Double Dragon", "Twin Wyvern"),
    ("Fuzz Machine", "Fuzz Engine"),
    ("Grinder", "Crusher"),
    ("Grit", "Gravel"),
    ("Happy Face Fuzz", "Smiley Fuzz"),
    ("Hi-Drive", "Top Drive"),
    ("Monster Fuzz", "Creature Fuzz"),
    ("OctaFuzz", "Octobuzz"),
    ("Rawk! Distortion", "Kapow! Distortion"),
    ("Tube Burner", "Valve Scorcher"),
    ("Vintage Drive", "Classic Drive"),
    ("Flange Factory", "Flange Works"),
    ("Heavenly Chorus", "Hallowed Chorus"),
    ("Phase Tripper", "Phase Voyager"),
    ("Phaze 2", "Double Faze"),
    ("Retro Chorus", "Throwback Chorus"),
    ("Robo Flanger", "Mecha Flanger"),
    ("Roswell Ringer", "Saucer Ringer"),
    ("Roto Phase", "Whirl Phase"),
    ("Spin Box", "Rotor Box"),
    ("The Vibe", "The Pulse"),
    ("Total Tremolo", "Ultra Tremolo"),
    ("Trem-O-Tone", "Quiver-Tone"),
    ("Blue Echo", "Moody Echo"),
    ("Spring Box", "Coil Box"),
    ("Tie Dye Delay", "Kaleido Delay"),
    ("Tru-Tape Delay", "True-Reel Delay"),
    ("Auto-Funk", "Auto-Groove"),
    ("Classic Wah", "Vintage Wah"),
    ("Modern Wah", "Future Wah"),
    ("Graphic EQ", "Seven Band EQ"),
    ("Dr. Octave", "Octave Medic"),
    ("Wham", "Blam"),
    ("Squash Compressor", "Squeeze Compressor"),    ("ChromaVerb", "Prism Verb"),
    ("ChromaGlow", "Warm Saturator"),
    ("Space Designer", "Space Convolver"),
    ("Amp Designer", "Amp Sculptor"),
    ("Bass Amp Designer", "Bass Amp Sculptor"),
    ("Delay Designer", "Multi-Tap Delay"),
    ("Phat FX", "Heft FX"),
    ("Multipressor", "Multiband Compressor"),
    ("AutoFilter", "Sweep Filter"),
    ("Remix FX", "Jumble FX"),
    ("Step FX", "Pattern FX"),
    ("Beat Breaker", "Beat Slicer"),
    ("Ringshifter", "Ring Warp"),
    ("Grooveshifter", "Swing Shifter"),
    ("Pedalboard", "Stomp Board"),
    ("Mastering Assistant", "Mastering Chain"),
    ("EnVerb", "Envelope Reverb"),
    ("SilverVerb", "Steel Verb"),
    ("GoldVerb", "Brass Verb"),
    ("PlatinumVerb", "Alloy Verb"),
    ("AVerb", "Simple Verb"),
    ("Quantec Room Simulator", "Room Simulator"),
    ("Silver Compressor", "Steel Compressor"),
    ("Silver Gate", "Steel Gate"),
    ("Silver EQ", "Steel EQ"),
    ("Guitar Amp Pro", "Guitar Amp"),
    ("Vocal Transformer", "Vocal Morpher"),
    ("EVOC 20 Filterbank", "Vocoder Bank"),
    ("EVOC 20 TrackOscillator", "Vocoder Tracker"),
];

/// The name Studio shows for a plug-in or pedal (Logic's name when it has no stand-in name).
pub fn shown(logic: &str) -> &str {
    SHOWN.iter().find(|(l, _)| *l == logic).map_or(logic, |(_, s)| *s)
}

/// Logic's name for a name Studio shows (the name itself when it is Logic's or unknown).
pub fn logic_name(name: &str) -> &str {
    let name = name.trim();
    SHOWN.iter().find(|(_, s)| *s == name).map_or(name, |(l, _)| *l)
}

/// How the Browser's Plug-ins view lists an effect: "Moody Echo (Blue Echo)", so a search for
/// either name finds it.
pub fn browser_name(logic: &str) -> String {
    match shown(logic) {
        s if s != logic => format!("{s} ({logic})"),
        _ => logic.to_string(),
    }
}

/// The stand-in for a Logic plug-in, by the name a project gives it (display or short name).
pub fn by_logic_name(name: &str, rate: f32) -> Option<Box<dyn Effect>> {
    let fx: Box<dyn Effect> = match logic_name(name) {
        // (GarageBand for iOS's Track EQ: a Channel EQ with the same parameter block)
        "Channel EQ" | "Track EQ" => Box::new(channel_eq::ChannelEq::new(rate)),
        "Compressor" => Box::new(compressor::Compressor::new(rate)),
        "Limiter" => Box::new(limiter::Limiter::new(rate)),
        "Adaptive Limiter" | "AdLimit" => Box::new(limiter::AdaptiveLimiter::new(rate)),
        "Noise Gate" => Box::new(noise_gate::NoiseGate::new(rate)),
        "ChromaVerb" | "Chroma Hall Verb" => Box::new(chroma_verb::ChromaVerb::new(rate)),
        "Space Designer" | "Space D" | "Space Convolver" => Box::new(space_convolver::SpaceConvolver::new(rate)),
        "Stereo Delay" | "St-Delay" => Box::new(delays::StereoDelay::new(rate)),
        "Tape Delay" => Box::new(delays::TapeDelay::new(rate)),
        "Echo" => Box::new(delays::Echo::new(rate)),
        "Chorus" => Box::new(modulation::Chorus::new(rate)),
        "Ensemble" => Box::new(modulation::Ensemble::new(rate)),
        "Flanger" => Box::new(modulation::Flanger::new(rate)),
        "Phaser" => Box::new(modulation::Phaser::new(rate)),
        "Microphaser" => Box::new(modulation::Phaser::micro(rate)),
        "Tremolo" => Box::new(modulation::Tremolo::new(rate)),
        "AutoFilter" => Box::new(autofilter::AutoFilter::new(rate)),
        "Distortion" => Box::new(distortion::Drive::distortion(rate)),
        "Overdrive" => Box::new(distortion::Drive::overdrive(rate)),
        "Bitcrusher" => Box::new(distortion::Bitcrusher::new(rate)),
        "Clip Distortion" | "ClipDist" => Box::new(distortion::ClipDistortion::new(rate)),
        "Exciter" => Box::new(distortion::Exciter::new(rate)),
        "DeEsser 2" => Box::new(dynamics::DeEsser::new(rate)),
        "Gain" => Box::new(dynamics::Gain::new(rate)),
        "Enveloper" => Box::new(dynamics::Enveloper::new(rate)),
        "Vintage Graphic EQ" | "Graph EQ" => Box::new(vintage_eq::GraphicEq::new(rate)),
        "Vintage Tube EQ" | "Tube EQ" => Box::new(vintage_eq::TubeEq::new(rate)),
        "Vintage Console EQ" | "Cnsl EQ" => Box::new(vintage_eq::ConsoleEq::new(rate)),
        "ChromaGlow" | "Chroma Saturator" => Box::new(chroma_glow::ChromaGlow::new(rate)),
        "Phat FX" => Box::new(phat_fx::PhatFx::new(rate)),
        "Amp Designer" | "Amp" | "Amp Sculptor" => Box::new(amp::AmpDesigner::new(rate)),
        "Bass Amp Designer" | "Bass Amp" | "Bass Amp Sculptor" => Box::new(amp::BassAmp::new(rate)),
        "Multipressor" | "Multipr" => Box::new(multipressor::Multipressor::new(rate)),
        "Pedalboard" | "Stomp Board" => Box::new(pedalboard::Board::new(rate)),
        "Robo Flanger" | "RoboFlng" => Box::new(stomp::RoboFlanger::new(rate)),
        "Total Tremolo" | "TotalTrem" => Box::new(stomp::TotalTremolo::new(rate)),
        "Blue Echo" => Box::new(stomp::BlueEcho::new(rate)),
        "Tru-Tape Delay" | "Tru-Tape" => Box::new(stomp::TruTapeDelay::new(rate)),
        "Vintage Drive" => Box::new(stomp::VintageDrive::new(rate)),
        "Delay Designer" | "Delay D" => Box::new(delay_designer::DelayDesigner::new(rate)),
        "Mastering Assistant" | "Mastering" | "Mastering Chain" => Box::new(mastering::MasteringAssistant::new(rate)),
        "Remix FX" => Box::new(remix_fx::RemixFx::new(rate)),
        "Step FX" => Box::new(step_fx::StepFx::new(rate)),
        "Beat Breaker" | "Beat Break" => Box::new(beat_breaker::BeatBreaker::new(rate)),
        n => {
            if n == io_util::NAME {
                return Some(Box::new(io_util::IoUtility::new(rate)));
            }
            if n == "Match EQ" {
                return Some(Box::new(match_eq::MatchEq::new(rate)));
            }
            if let Some(m) = verbs::by_name(n, rate).or_else(|| pitchfx::by_name(n, rate)).or_else(|| evoc::by_name(n, rate)) {
                return Some(m);
            }
            if let Some(m) = surround::by_name(n, rate) {
                return Some(m);
            }
            if let Some(m) = legacy::by_name(n, rate) {
                return Some(m);
            }
            if let Some(m) = more_fx::by_name(n, rate) {
                return Some(m);
            }
            if n == "Auto Sampler" {
                return Some(Box::new(autosampler::AutoSampler::new(rate)));
            }
            if let Some(m) = meters::Meter::new(n, rate) {
                return Some(Box::new(m));
            }
            if let Some(p) = pedals::Pedal::by_name(n, rate) {
                return Some(Box::new(p));
            }
            return None;
        }
    };
    Some(fx)
}

/// Every effect here: (Logic's name, our name).
pub fn list() -> Vec<(&'static str, &'static str)> {
    let mut v = NAMES.to_vec();
    v.extend(pedals::PEDALS.iter().map(|(n, ..)| (*n, *n)));
    v.extend(meters::Meter::names().iter().map(|n| (*n, *n)));
    v.push(("Auto Sampler", "Auto Sampler"));
    v.extend(more_fx::NAMES.iter().map(|n| (*n, *n)));
    v.extend(legacy::NAMES.iter().map(|n| (*n, *n)));
    v.extend(surround::NAMES.iter().map(|n| (*n, *n)));
    v.extend(verbs::NAMES.iter().chain(pitchfx::NAMES).chain(evoc::NAMES).chain(&["Match EQ", io_util::NAME]).map(|n| (*n, *n)));
    v
}

/// Parameter edits with the ones they bring along (Amp Designer's Model sets Amp, EQ, Speaker).
pub fn linked(name: &str, set: &[(u32, f32)]) -> Vec<(u32, f32)> {
    match name {
        "Amp Designer" => amp::amp_links(set),
        "Stereo Delay" => delays::stereo_delay_links(set),
        _ => set.to_vec(),
    }
}
