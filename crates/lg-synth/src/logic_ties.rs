//! Logic's saved floats for the instruments whose Studio parameter ids are Studio's own: each
//! float the R9 maps tie to a Logic control (plugins/maps-R9, verified on the Mac by nudging the
//! control and saving) beside the Studio parameter that does the same job (lg-dsp logicmap).
//! A tied float with no entry here is one Studio has no control for, or whose scale Studio's
//! control doesn't share ("linked" bend ranges, Hz knobs on 0…1 controls): it is kept as Logic
//! saved it. The tests (tests/logic_maps_inst.rs) check every table against the maps.

use lg_dsp::logicmap::Conv::{self, *};
use lg_dsp::logicmap::{same, tie, Tie};

/// Percent <-> 0…1.
const PC: Conv = Lin(0.01, 0.0);
/// Milliseconds <-> seconds.
const MS: Conv = Lin(0.001, 0.0);

/// The ES family's glide (time constant = g² × 1.5 + 2 ms) <-> Logic's milliseconds.
fn glide_in(ms: f64) -> f64 {
    if ms <= 2.0 {
        0.0
    } else {
        ((ms / 1000.0 - 0.002) / 1.5).sqrt()
    }
}
fn glide_out(g: f64) -> f64 {
    if g <= 0.0 {
        0.0
    } else {
        (g * g * 1.5 + 0.002) * 1000.0
    }
}
const GLIDE: Conv = Fn(glide_in, glide_out);

/// synthkit::env_time(v, max s) <-> Logic's milliseconds.
const fn env(max_s: f64) -> Conv {
    Exp(1.0, max_s * 1000.0)
}

pub static KLOPFGEIST: &[Tie] = &[
    same(3, 3),             // Tonality
    same(4, 0),             // Mode (0 mono, 1 poly)
    same(7, 4),             // NoteOff Damp
    tie(8, 5, Db),          // Level Min Vel (dB -> level)
];

pub static DRUM_SYNTH: &[Tie] = &[
    same(1107, 5),               // Pitch
    same(1247, 30),              // Shape
    same(1282, 31),              // Sweep
    same(1317, 6),               // Decay
    same(1352, 8),               // Volume
    tie(1508, 2, Table(&[0.0, 2.0])), // Key Tracking (Logic stores on as 2)
];

pub static STUDIO_PIANO: &[Tie] = &[
    same(436, 7),           // Main Volume
    tie(570, 9, PC),        // Key Noise
];

pub static STUDIO_STRINGS: &[Tie] = &[
    same(68, 11),           // Monophonic
    same(74, 16),           // Dynamics via Ctrl
    tie(79, 2, PC),         // Release
    same(82, 10),           // Volume
    same(83, 23),           // Legato Transitions
    tie(84, 24, PC),        // Release Samples
    same(85, 25),           // Pitch Bend Range
    same(100, 26),          // Extended Keyrange
];

pub static STUDIO_HORNS: &[Tie] = &[
    same(68, 11),           // Monophonic
    tie(73, 5, PC),         // Auto Vibrato
    same(74, 16),           // Dynamics via Ctrl
    tie(77, 6, PC),         // Humanize
    same(82, 10),           // Volume
    same(83, 23),           // Legato Transitions
    tie(84, 24, PC),        // Release Samples
    same(85, 25),           // Pitch Bend Range
    same(100, 26),          // Extended Keyrange
];

pub static STUDIO_BASS: &[Tie] = &[
    tie(81, 2, PC),         // Mute
    tie(82, 3, Lin(0.005, 0.0)), // Definition (0…200 %)
    same(216, 4),           // Main Volume
    tie(266, 30, Sq(1000.0)), // Portamento (free time = amount² s)
    tie(271, 34, PC),       // Hum & Hiss
];

pub static MELLOTRON: &[Tie] = &[
    tie(72, 2, PC),         // Tone
    same(73, 1),            // Volume
    tie(75, 6, PC),         // Release
    same(76, 12),           // Pitch Bend Range
    same(90, 13),           // Fixed Velocity
];

/// Vintage Electric Piano's floats Studio has read since the first map (paired with the
/// Controls view by order, plugins/VINTAGE-EP-PARAM-MAP.txt) that R9 didn't nudge (pop-ups
/// and knobs it left alone); its verified floats agree with that order up to float 22.
pub const EP_BY_ORDER: &[usize] = &[0, 3, 4, 7, 8, 9, 11, 14, 15, 16, 17, 18, 19, 20, 21];

pub static EP: &[Tie] = &[
    same(0, 0),             // Model (by order)
    same(1, 1),             // Decay (%)
    same(2, 2),             // Release (%)
    same(3, 3),             // Bell Volume (by order)
    same(4, 4),             // Damper Volume (by order)
    same(5, 5),             // Lower stretch
    same(7, 7),             // Stereo (by order)
    same(8, 8),             // Voices (by order)
    same(9, 9),             // Tune (by order)
    same(11, 11),           // Treble (by order)
    same(14, 14),           // Drive Tone (by order)
    same(15, 15),           // Phaser Rate (by order)
    same(16, 16),           // Phaser Color (by order)
    same(17, 17),           // Phaser Stereo (by order)
    same(18, 18),           // Tremolo Rate (by order)
    same(19, 19),           // Tremolo Depth (by order)
    same(20, 20),           // Tremolo Stereo (by order)
    same(21, 21),           // Chorus Intensity (by order)
    same(6, 6),             // Upper stretch
    same(10, 10),           // Warmth
    same(12, 12),           // Bass
    same(13, 13),           // Drive Gain
    same(23, 22),           // Volume
    same(26, 25),           // Chorus Rate
    same(28, 27),           // Delay Fortissimo
    same(30, 29),           // EQ
    same(31, 30),           // Drive
    same(32, 31),           // Phaser
    same(33, 32),           // Tremolo
    same(34, 33),           // Chorus
];

pub static CLAV: &[Tie] = &[
    same(3, 51),            // Warmth
    same(4, 21),            // Pitch Bend Range
    same(7, 7),             // Damper
    same(9, 20),            // Level
    same(13, 41),           // Shape
    same(14, 31),           // Brilliance
    same(16, 43),           // Release Click Velocity
    same(38, 1),            // Brilliant
    same(39, 2),            // Treble
    same(40, 3),            // Medium
    same(41, 4),            // Soft
    same(47, 57),           // Wah Pedal Pos
    same(48, 40),           // Wah Env Depth
    tie(50, 14, Db),        // Dist Gain
    same(54, 16),           // ModFx Rate
    tie(55, 33, Not),       // FX Bypass (Studio: Effects on)
    same(56, 11),           // Wah
    same(57, 13),           // Distortion
    same(58, 34),           // Compression
    same(59, 15),           // ModFx
];

pub static ES_E: &[Tie] = &[
    tie(2, 4, PC),          // Cutoff
    tie(3, 5, PC),          // Resonance
    tie(4, 6, PC),          // Filter Env Depth (AR Int)
    tie(5, 7, PC),          // Filter Vel
    tie(6, 11, PC),         // Volume Vel
    tie(7, 8, env(6.0)),    // Attack
    tie(8, 9, env(8.0)),    // Release
    same(10, 10),           // Volume
    same(11, 3),            // LFO Speed
    tie(12, 2, PC),         // Vib / PWM
    same(13, 13),           // Bend Up
    same(15, 15),           // Tune
];

pub static ES_M: &[Tie] = &[
    tie(0, 2, GLIDE),       // Glide
    tie(3, 3, PC),          // Cutoff
    tie(4, 4, PC),          // Resonance
    tie(6, 5, PC),          // Filter Env Depth (Filter Int)
    tie(7, 7, PC),          // Filter Env Velo
    tie(8, 6, env(12.0)),   // Filter Decay
    same(12, 12),           // Pitch Bend Up
    same(14, 14),           // Tune
];

pub static ES_P: &[Tie] = &[
    tie(3, 2, PC),          // Square (Rectangle)
    tie(4, 3, PC),          // -1 Octave
    tie(7, 9, PC),          // Cutoff
    tie(8, 10, PC),         // Resonance
    tie(10, 12, PC),        // Filter Env Depth (ADSR Int)
    tie(13, 20, Not),       // VCA Mode (Logic 1 = ADSR)
    tie(14, 14, env(8.0)),  // Attack
    tie(15, 15, env(10.0)), // Decay
    tie(16, 16, PC),        // Sustain
    tie(17, 17, env(10.0)), // Release
    tie(18, 22, PC),        // Overdrive
    same(21, 8),            // LFO Speed
    tie(22, 7, PC),         // Vibrato/Wah
    same(23, 23),           // Bend Up
    same(25, 25),           // Tune
];

pub static ES1: &[Tie] = &[
    same(0, 28),            // Tune
    tie(1, 18, GLIDE),      // Glide
    tie(2, 3, PC),          // Osc Mix
    tie(3, 7, PC),          // Drive
    tie(5, 26, PC),         // Mod Env Vel. Min
    tie(6, 27, PC),         // Mod Env Vel. Max
    tie(7, 5, PC),          // Resonance
    tie(8, 17, env(10.0)),  // Release
    tie(9, 14, env(10.0)),  // Attack
    tie(10, 4, PC),         // Cutoff
    tie(11, 15, env(10.0)), // Decay
    tie(12, 16, PC),        // Sustain
    tie(14, 9, PC),         // ADSR Vel. Min
    tie(15, 10, PC),        // ADSR Vel. Max
    tie(20, 8, PC),         // Key Follow
    tie(22, 11, PC),        // Amp Vel. Min
    tie(23, 12, PC),        // Amp Vel. Max
    tie(27, 21, PC),        // LFO Wheel Min
    tie(28, 22, PC),        // LFO Wheel Max
    tie(29, 29, PC),        // Analog
    same(30, 30),           // PB Range Up
    same(31, 32),           // Out Level
    tie(34, 20, Exp(0.02, 24.0)), // Rate (the free half of the bipolar knob)
    same(37, 35),           // Filter Boost
];

pub static EFM1: &[Tie] = &[
    same(2, 3),             // Unison
    same(5, 26),            // Main Level
    same(6, 27),            // Velocity Sensivity
    tie(8, 4, GLIDE),       // Glide
    same(12, 11),           // Carrier FM Intensity
    same(15, 10),           // Carrier Fixed Freq
    same(18, 5),            // Modulator Harmonic
    same(20, 7),            // Modulator Wave
    tie(29, 12, env(10.0)), // Mod Env Attack
    tie(31, 13, env(10.0)), // Mod Env Decay
    same(32, 14),           // Mod Env Sustain
    tie(33, 15, env(10.0)), // Mod Env Release
    same(34, 17),           // Mod Env FM Amount
    tie(40, 22, env(10.0)), // Vol Env Attack
    tie(42, 23, env(10.0)), // Vol Env Decay
    same(43, 24),           // Vol Env Sustain
    tie(44, 25, env(10.0)), // Vol Env Release
    same(48, 19),           // LFO Rate
    tie(57, 28, PC),        // Randomize Intensity
    same(63, 30),           // Ctrl FM Amount
    same(65, 32),           // Ctrl Vibrato Amount
    same(68, 35),           // Main Pitch Bend Range
];

pub static EVOC_PS: &[Tie] = &[
    same(2, 3),             // Bands
    same(3, 30),            // Low Frequency
    same(5, 36),            // Formant Shift
    same(8, 2),             // Freeze
    same(9, 0),             // Attack (ms)
    same(10, 1),            // Release (ms)
    tie(14, 6, PC),         // U/V Level
    same(19, 45),           // Output Level
    same(88, 20),           // Analog
    same(89, 22),           // Bender Range
    same(97, 10),           // Osc 2 Wave
    same(98, 23),           // Cutoff
    same(101, 17),          // Noise Volume
    same(102, 13),          // Osc Mix / FM int (Balance)
    tie(104, 25, MS),       // ENV Attack
    tie(105, 26, MS),       // ENV Release
];

pub static RETRO: &[Tie] = &[
    same(5, 4),             // Output Volume
    same(12, 9),            // Voice Detune
    same(105, 13),          // Mod Wheel Mod Amount
    same(107, 15),          // Aftertouch Mod Amount
    same(203, 83),          // Glide/Autobend
    same(204, 22),          // Glide/AB Type
    tie(207, 24, MS),       // Glide/AB Time
    same(208, 25),          // Oscillator Shape by LFO/Env
    same(401, 34),          // Filter State
    same(403, 36),          // Cutoff
    same(501, 42),          // Effect State
    tie(505, 45, Exp(0.05, 5.0)), // Effect Rate (0.05 Hz × 100^v)
    same(604, 48),          // LFO Rate
    same(606, 50),          // LFO Via Amount
    tie(705, 59, MS),       // Filter Env Release
    same(706, 60),          // Filter Env Velocity
    tie(805, 64, MS),       // Amp Env Release
    same(806, 65),          // Amp Env Velocity
];

pub static ES2: &[Tie] = &[
    tie(0, 7, GLIDE),       // Glide
    same(1, 3),             // Analog
    same(2, 1),             // Voices
    same(8, 13),            // Osc1 Detune
    same(13, 18),           // Osc2 Detune
    same(18, 23),           // Osc3 Detune
    same(24, 29),           // Filter Routing (0 series)
    same(25, 30),           // Filter Blend
    same(27, 32),           // Filter 1 Cutoff
    same(31, 35),           // Filter 2 Fatness
    same(32, 36),           // Filter 2 Cutoff
    same(35, 39),           // Sine Level
    same(36, 40),           // Volume
    same(41, 45),           // MM1 Amount Via
    same(89, 92),           // LFO1 Rate
    tie(91, 95, Exp(0.02, 100.0)), // LFO2 Rate (the free half of the bipolar knob)
    same(95, 96),           // Env1 Mode (0 decay)
    same(101, 105),         // Env2 Sustain
    same(115, 120),         // FX Mod Rate
    same(120, 11),          // Osc1
    same(121, 16),          // Osc2
    same(122, 21),          // Osc3
    same(127, 116),         // FX Dist Type
    same(133, 132),         // VecEnv Loop Rate
    same(134, 137),         // VecEnv Stop Mode
    same(135, 134),         // VecEnv Point Solo
    tie(138, 128, PC),      // VecEnv Time Scale
    tie(145, 115, Not),     // Filter Activity (Logic 0 = active)
    same(152, 4),           // Filter Reset
    tie(154, 147, Not),     // MM1 Status (Logic 0 = active)
    same(155, 148),         // MM1 Via Invert
    tie(156, 149, Not),     // MM2 Status
    tie(158, 151, Not),     // MM3 Status
    tie(160, 153, Not),     // MM4 Status
    tie(162, 155, Not),     // MM5 Status
    tie(164, 157, Not),     // MM6 Status
    tie(166, 159, Not),     // MM7 Status
    tie(168, 161, Not),     // MM8 Status
    tie(170, 163, Not),     // MM9 Status
    tie(172, 165, Not),     // MM10 Status
];

pub static B3: &[Tie] = &[
    same(241, 73),          // Morph Mode
    same(246, 1),           // UM 5⅓'
    same(248, 3),           // UM 4'
    same(253, 8),           // UM 1'
    same(258, 33),          // LM 4'
    same(269, 41),          // Vibrato Upper
    same(270, 42),          // Vibrato Lower
    same(273, 44),          // Vibrato Rate
    tie(277, 126, MS),      // Pedal Sustain
    tie(278, 127, Not),     // Sustain Mode (Logic 1 = Smart)
    same(280, 9),           // Percussion
    tie(281, 51, Not),      // Percussion Mode (Logic 1 = Only B)
    same(283, 10),          // Perc Harmonic (1 = 3rd)
    same(300, 17),          // Dist Drive
    same(312, 23),          // Acc/Dec Scale
    same(319, 16),          // Leakage
    same(320, 130),         // Crosstalk
    tie(321, 26, Lin(2.0, -1.0)), // Tonal Balance (0…1 -> -1…1)
    same(327, 131),         // RandomFM
    same(335, 67),          // Basic/Upper MIDI Ch
    same(339, 25),          // Volume
    same(342, 28),          // Pitchbend Up
    same(344, 137),         // Extended Bass
    tie(364, 85, Not),      // Brake (Logic 0 = Rotor)
    same(378, 91),          // Drum Width
    tie(379, 94, Lin(0.02, -1.0)), // Balance (0…100 % -> -1…1)
    same(386, 100),         // Master FX
    same(387, 101),         // Equalizer
    same(388, 111),         // Distortion
    same(391, 68),          // Lower MIDI Ch
    same(392, 69),          // Pedal MIDI Ch
    same(397, 43),          // Scanner Mode (0 model)
];

/// Sculpture's morph envelope node levels (Logic -1…1, Studio 0…1).
const NODE: Conv = Lin(0.5, 0.5);

pub static SCULPTURE: &[Tie] = &[
    same(5, 2),             // Warmth
    same(8, 66),            // Level
    same(28, 101),          // Vibrato Rate
    same(30, 106),          // Vibrato Max Depth
    same(57, 200),          // Object1 On/Off
    same(69, 210),          // Object2 On/Off
    same(81, 220),          // Object3 On/Off
    same(94, 29),           // PickupB Phase
    same(100, 32),          // WaveShape On/Off
    same(106, 36),          // Filter On/Off
    same(111, 41),          // Filter VeloSens
    tie(117, 44, MS),       // AmplEnv Decay
    tie(119, 46, MS),       // AmplEnv Release
    same(123, 330),         // Velo Target 1 Enable
    same(127, 335),         // Velo Target 2 Enable
    same(133, 242),         // LFO1 Rate
    same(135, 249),         // LFO1 Rate Mod Amount
    same(140, 250),         // LFO1 Target 1 Enable
    same(143, 253),         // LFO1 Amount 1
    same(145, 257),         // LFO1 Target 2 Enable
    same(151, 266),         // LFO2 Rate
    same(153, 273),         // LFO2 Rate Mod Amount
    same(158, 274),         // LFO2 Target 1 Enable
    same(163, 281),         // LFO2 Target 2 Enable
    same(209, 320),         // NoteOnRnd 1 Target Enable
    same(212, 324),         // NoteOnRnd 2 Target Enable
    same(221, 374),         // Env1 Target 1 Enable
    same(226, 379),         // Env1 Target 2 Enable
    same(271, 438),         // Env2 Target 1 Enable
    same(276, 443),         // Env2 Target 2 Enable
    same(321, 124),         // Auto Select
    same(334, 128),         // MorphControl Pad (+2: Env) = Morph Env Mode
    tie(351, 621, NODE),    // MorphEnv LevelX 0
    tie(352, 622, NODE),    // MorphEnv LevelY 0
    tie(354, 624, NODE),    // MorphEnv LevelX 1
    tie(355, 625, NODE),    // MorphEnv LevelY 1
    tie(357, 627, NODE),    // MorphEnv LevelX 2
    tie(358, 628, NODE),    // MorphEnv LevelY 2
    tie(360, 630, NODE),    // MorphEnv LevelX 3
    tie(361, 631, NODE),    // MorphEnv LevelY 3
    tie(363, 633, NODE),    // MorphEnv LevelX 4
    tie(364, 634, NODE),    // MorphEnv LevelY 4
    tie(367, 637, NODE),    // MorphEnv LevelY 5
    same(378, 141),         // MorphEnv Sustain Point
    tie(380, 135, PC),      // MorphEnv Depth
    same(393, 60),          // EQ On/Off
    same(395, 62),          // EQ Low / Fmnt Int
    same(396, 63),          // EQ Mid / Fmnt Shift
    same(397, 64),          // EQ High / Fmnt Stretch
    same(401, 47),          // Delay On/Off
    same(405, 56),          // Delay Input Balance
    tie(409, 52, PC),       // Delay CrossFeed
    same(410, 55),          // Delay Hf Damp
    same(411, 54),          // Delay Lf Damp
];

/// Ultrabeat: the mixer's mutes and the sequencer switches (the selected sound's floats stay as
/// Logic saved them: which of the 25 sounds they belong to isn't known).
pub static ULTRABEAT: &[Tie] = &{
    let mut t = [same(0, 0); 27];
    let mut v = 0;
    while v < 25 {
        t[v] = same(2577 + v, 1000 + 256 * v as u32 + 65);
        v += 1;
    }
    t[25] = same(2628, 3); // Sequencer
    t[26] = same(2630, 12); // Seq Edit Mode (0 voice)
    t
};
