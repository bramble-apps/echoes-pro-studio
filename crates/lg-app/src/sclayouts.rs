//! Logic 13's Smart Controls layouts as data, measured from the Mac's captures
//! (logic-research: screenshots/smart-controls/layouts/<name>.png, Logic 13, @2x): each layout is
//! a 730 × 236 pt panel (centred in the pane on #141414, scaled to fit) with its look (material,
//! frames, knobs, lettering) and its slots in Logic's control order (control n goes in slot n).
//!
//! Logic draws only the controls that are mapped; the captures were all taken with one
//! e-piano patch, so a layout's slots past the mapped ones are not in its capture: those are
//! `measured: false` (placed by the measured ones' pattern) until the Mac's captures with the
//! layouts' own patches confirm them. Layouts not built yet use the measured Generic Black look
//! (`fallback`), the same panel for the same number of controls.

/// The panel's size in points (every layout: measured 730 × 236 at the default pane height).
pub const SIZE: (f32, f32) = (730.0, 236.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Gloss black with a curved sheen, gold frames, gold-capped knobs, script labels.
    GenericBlack,
    /// Ribbed silver with brushed-silver plates in dark rims, chrome-skirted knobs with black
    /// textured caps, black extended capitals (the Electric Piano layouts).
    ElectricPiano,
    /// Orange-brown wood with horizontal grain, charcoal knobs, black script labels, no frames.
    GenericWood,
    /// Red lacquer (Aux layouts) / blue lacquer (General Audio layouts): white 1 pt frames,
    /// black ridged knobs (the ChromaVerb knob) with white ticks, white monospaced capitals,
    /// sections titled with their plug-in.
    Red,
    Blue,
    /// Flat dark grey, thin grey frames, the plug-in's name centred above, grey sans capitals,
    /// matte grey knobs in a dark ring with a white pointer (the Modern Black layouts).
    ModernBlack,
    /// Dark grey without frames, light grey domed knobs in a black ring with min / max dots,
    /// grey sans capitals (the Modern Synth layouts).
    ModernSynth,
    /// Modern Black's panel with Modern Synth's small knobs (Modern Black 8 / 66).
    ModernBlackSmall,
    /// Vintage B3 Organ: a black cabinet between wooden rails, a raised black plate, black
    /// bakelite knobs with scalloped caps and white pointers, gold engraved capitals.
    VintageB3,
    /// Vintage Clav: light vertical-grain wood, ivory dome knobs with a grey dimple, black sans capitals.
    VintageClav,
    /// Acoustic Drums: dark horizontal-grain wood, black rounded frames, Generic Black's gold knobs,
    /// black bold sans capitals.
    AcousticDrums,
    /// Electronic Drums: light grey gradient, sections between thin dark rules with blue-grey
    /// title bars, dark grey knobs with orange pointers, black bold sans capitals.
    ElectronicDrums,
    /// Vintage Synth / Mellotron: dark grey between thin wooden rails, light grey hairline frames,
    /// black lobed knobs with spun chrome caps, light grey sans capitals.
    VintageDark,
    /// Modern Synth 2 Tab: light grey, the Transform Pad (a 4 x 2 grid), dark grey knobs in a
    /// light ring, black bold sans capitals.
    ModernSynthTab,
    /// A measured skin (crate::scskins::SKINS[n]): the layouts whose captures show an empty panel
    /// (amps, guitars and basses, orchestral and Pop instruments, Master Channel, Soundscape).
    Skin(u8),
}

/// A skin's knob: the nearest measured family's rendered knob.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinKnob {
    Gold,
    Wood,
    Ep,
    Ms,
    Mel,
    /// British Combo's black chicken-head pointer (render_sc.py chk2) over printed numbers 0-10.
    Chk,
    /// Classic Bass Amp's spun chrome cap in a black knurled ring on a blue pointed skirt (cba2).
    Cba,
}

/// A skin's lettering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinFace {
    /// Generic Black / Wood's script (Pinyon Script).
    Script,
    /// Bold sans capitals (the amps: cap height 6.5).
    Sans,
    /// Electric Piano's extended capitals (Michroma).
    Wide,
    /// Modern Synth's grey capitals.
    Md,
}

/// A skin's printed decoration (measured from its capture).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinDeco {
    None,
    /// Acoustic Bass: an f-hole lower left.
    FHole,
    /// Acoustic Guitar: the sound hole's rosette rising from the bottom centre.
    Rosette,
    /// Electric Bass: the pearl pickguard at the right.
    Pickguard,
    /// Choir: three five-line staves.
    Staff,
    /// Pop Keyswitch: three upright keyswitch keyboards.
    Keys,
}

/// A measured skin: colour by height (points, sampled at the panel's middle), side shading (0..1
/// darker at the left and right edges), panel grain (scart::grain2 name, "" for none), frame
/// (colour, width, corner radius), knob, lettering and its ink, decoration and fixed titles (x, y
/// cap centre, text: Pop's "Sound" / "Effects").
#[derive(Debug, PartialEq)]
pub struct Skin {
    pub stops: &'static [(f32, [u8; 3])],
    pub sides: f32,
    pub grain: &'static str,
    pub frame: Option<([u8; 3], f32, f32)>,
    pub knob: SkinKnob,
    pub face: SkinFace,
    pub ink: [u8; 3],
    pub deco: SkinDeco,
    pub titles: &'static [(f32, f32, &'static str)],
}

/// A skin look's measured skin.
pub fn skin(l: Look) -> Option<&'static Skin> {
    match l {
        Look::Skin(n) => crate::scskins::SKINS.get(n as usize),
        _ => None,
    }
}

/// A control's place: its centre, its scale (1 = the look's measured knob), its label's centre
/// height, and whether the place was measured (a mapped control in the capture) or inferred.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub x: f32,
    pub y: f32,
    pub k: f32,
    pub label_y: f32,
    pub measured: bool,
}

const fn m(x: f32, y: f32, k: f32, label_y: f32) -> Slot {
    Slot { x, y, k, label_y, measured: true }
}
const fn i(x: f32, y: f32, k: f32, label_y: f32) -> Slot {
    Slot { x, y, k, label_y, measured: false }
}

#[derive(Debug, PartialEq)]
pub struct Desc {
    pub name: &'static str,
    pub look: Look,
    /// Frames (x0, y0, x1, y1: their lines' centres, points).
    pub frames: &'static [[f32; 4]],
    pub slots: &'static [Slot],
}

// Generic Black: knob cap r 20.5 at k = 1 (GB8), 17 in the 12 (k 0.83); labels' cap centre 49.5
// above the knob (GB8: knob 77.5, label 27-28); frames' lines at y 12.75 and 225.25.
pub const DESCS: &[Desc] = &[
    // Vintage B3 Organ (measured: plate 285.5..695.5 × 33.5..192, knobs r 23 at x 570.25 / 642.25
    // y 80.5, labels' caps 43-49; the rest of the plate's two rows of five inferred at the same pitch)
    Desc {
        name: "Vintage B3 Organ",
        look: Look::VintageB3,
        frames: &[[285.5, 33.5, 695.5, 192.0]],
        slots: &[
            m(570.25, 80.5, 1.0, 46.0), m(642.25, 80.5, 1.0, 46.0),
            i(498.25, 80.5, 1.0, 46.0), i(426.25, 80.5, 1.0, 46.0), i(354.25, 80.5, 1.0, 46.0),
            i(354.25, 152.0, 1.0, 117.5), i(426.25, 152.0, 1.0, 117.5), i(498.25, 152.0, 1.0, 117.5), i(570.25, 152.0, 1.0, 117.5), i(642.25, 152.0, 1.0, 117.5),
        ],
    },
    Desc {
        name: "Generic Black 8",
        look: Look::GenericBlack,
        frames: &[[84.75, 12.75, 355.75, 225.25], [369.25, 12.75, 640.75, 225.25]],
        slots: &[
            m(155.75, 77.5, 1.0, 27.5), m(285.0, 77.5, 1.0, 27.5), m(440.25, 77.5, 1.0, 27.5), m(571.75, 77.5, 1.0, 27.5),
            i(155.75, 175.0, 1.0, 125.0), i(285.0, 175.0, 1.0, 125.0), i(440.25, 175.0, 1.0, 125.0), i(571.75, 175.0, 1.0, 125.0),
        ],
    },
    Desc {
        name: "Generic Black 12",
        look: Look::GenericBlack,
        frames: &[[24.5, 12.75, 241.25, 225.25], [255.0, 12.75, 471.75, 225.25], [485.25, 12.75, 702.25, 225.25]],
        slots: &[
            m(81.8, 77.2, 0.83, 27.5), m(184.2, 77.2, 0.83, 27.5), m(312.2, 80.5, 0.83, 30.8), m(414.8, 80.5, 0.83, 30.8),
            i(542.5, 77.2, 0.83, 27.5), i(645.0, 77.2, 0.83, 27.5),
            i(81.8, 172.0, 0.83, 122.3), i(184.2, 172.0, 0.83, 122.3), i(312.2, 172.0, 0.83, 122.3), i(414.8, 172.0, 0.83, 122.3), i(542.5, 172.0, 0.83, 122.3), i(645.0, 172.0, 0.83, 122.3),
        ],
    },
    Desc {
        name: "Generic Black 6",
        look: Look::GenericBlack,
        frames: &[[24.5, 12.8, 702.0, 225.2]],
        slots: &[
            i(81.0, 130.0, 1.0, 80.0), i(194.0, 130.0, 1.0, 80.0), i(307.0, 130.0, 1.0, 80.0), i(420.0, 130.0, 1.0, 80.0), i(533.0, 130.0, 1.0, 80.0), i(646.0, 130.0, 1.0, 80.0),
        ],
    },
    // Electric Piano: plates' outer edges (2.5 pt dark rims), knobs' skirts r 34.5 (k 1), labels'
    // cap centre 48 above the knob. EP 8: all eight measured (the Mac's Automatic capture of
    // Deluxe Classic shows the eight: Bell Volume, Treble, Drive, Bass | Decay, Release, Stereo, Model)
    Desc {
        name: "Electric Piano 8",
        look: Look::ElectricPiano,
        frames: &[[110.0, 12.5, 357.5, 226.5], [372.5, 12.5, 620.5, 226.5]],
        slots: &[
            m(173.0, 75.8, 1.0, 27.75), m(293.5, 75.8, 1.0, 27.75), m(436.2, 75.8, 1.0, 27.75), m(555.0, 75.8, 1.0, 27.75),
            m(173.0, 177.8, 1.0, 129.75), m(293.5, 177.8, 1.0, 129.75), m(436.2, 177.8, 1.0, 129.75), m(555.0, 177.8, 1.0, 129.75),
        ],
    },
    Desc {
        name: "Electric Piano 12",
        look: Look::ElectricPiano,
        frames: &[[43.0, 12.5, 250.0, 226.5], [259.8, 12.5, 467.0, 226.5], [477.0, 12.5, 684.0, 226.5]],
        slots: &[
            m(96.8, 76.2, 1.0, 28.2), m(197.0, 76.2, 1.0, 28.2), m(313.5, 76.2, 1.0, 28.2), m(413.0, 76.2, 1.0, 28.2), m(530.5, 76.2, 1.0, 28.2), m(631.5, 76.2, 1.0, 28.2),
            m(97.2, 176.2, 1.0, 128.2), m(197.0, 176.2, 1.0, 128.2), i(313.5, 176.2, 1.0, 128.2), i(413.0, 176.2, 1.0, 128.2), i(530.5, 176.2, 1.0, 128.2), i(631.5, 176.2, 1.0, 128.2),
        ],
    },
    // Generic Wood: no frames; knobs r 25.5 (k 1 in the 8, 0.86 in the 12), 11 ticks r 32.5-38.5.
    Desc {
        name: "Generic Wood 8",
        look: Look::GenericWood,
        frames: &[],
        slots: &[
            m(131.8, 81.4, 1.0, 27.0), m(261.0, 81.4, 1.0, 27.0), m(447.8, 81.4, 1.0, 27.0), m(579.5, 81.4, 1.0, 27.0),
            // (row 2 inferred: clear of row 1's ticks, label 54 above as row 1's)
            i(131.8, 185.0, 1.0, 130.6), i(261.0, 185.0, 1.0, 130.6), i(447.8, 185.0, 1.0, 130.6), i(579.5, 185.0, 1.0, 130.6),
        ],
    },
    Desc {
        name: "Generic Wood 12",
        look: Look::GenericWood,
        frames: &[],
        slots: &[
            m(82.2, 77.8, 0.86, 26.5), m(184.5, 77.8, 0.86, 26.5), m(312.5, 77.8, 0.86, 26.5), m(414.8, 77.8, 0.86, 26.5),
            i(542.8, 77.8, 0.86, 26.5), i(645.1, 77.8, 0.86, 26.5),
            i(82.2, 172.0, 0.86, 121.0), i(184.5, 172.0, 0.86, 121.0), i(312.5, 172.0, 0.86, 121.0), i(414.8, 172.0, 0.86, 121.0), i(542.8, 172.0, 0.86, 121.0), i(645.1, 172.0, 0.86, 121.0),
        ],
    },
    Desc {
        name: "Generic Wood 6",
        look: Look::GenericWood,
        frames: &[],
        slots: &[
            i(81.0, 130.0, 1.0, 80.0), i(194.0, 130.0, 1.0, 80.0), i(307.0, 130.0, 1.0, 80.0), i(420.0, 130.0, 1.0, 80.0), i(533.0, 130.0, 1.0, 80.0), i(646.0, 130.0, 1.0, 80.0),
        ],
    },
    // Red / blue lacquer: frame lines' centres y 34.75…226, knobs r 28.75 (k 1), labels' cap centre
    // 44.3 above the knob. Aux Channel Default: Logic's ChromaVerb aux panel (critic/ref, measured
    // in 1306-wide design points, scaled 0.559): five knobs and the switch (bottom left) a section.
    Desc {
        name: "Aux Channel Default",
        look: Look::Red,
        frames: &[[54.2, 34.75, 355.0, 226.0], [373.8, 34.75, 675.0, 226.0]],
        slots: &[
            m(104.7, 89.4, 1.0, 45.1), m(204.2, 89.4, 1.0, 45.1), m(304.2, 89.4, 1.0, 45.1), m(204.2, 183.9, 1.0, 139.6), m(304.2, 183.9, 1.0, 139.6),
            m(424.7, 89.4, 1.0, 45.1), m(524.2, 89.4, 1.0, 45.1), m(624.2, 89.4, 1.0, 45.1), m(524.2, 183.9, 1.0, 139.6), m(624.2, 183.9, 1.0, 139.6),
            m(104.7, 183.9, 1.0, 139.6), m(424.7, 183.9, 1.0, 139.6),
        ],
    },
    Desc {
        name: "Aux Channel",
        look: Look::Red,
        frames: &[[33.5, 34.75, 297.5, 226.0], [308.0, 34.75, 418.5, 226.0], [428.5, 34.75, 693.0, 226.0]],
        slots: &[
            m(80.8, 90.3, 1.0, 46.0), m(165.0, 90.3, 1.0, 46.0), m(249.2, 90.3, 1.0, 46.0), m(363.5, 90.3, 1.0, 46.0), m(476.0, 90.3, 1.0, 46.0), m(560.8, 90.3, 1.0, 46.0), m(644.0, 90.3, 1.0, 46.0),
            m(165.0, 185.5, 1.0, 141.2), i(363.5, 185.5, 1.0, 141.2), i(560.8, 185.5, 1.0, 141.2),
            // (no switches: Logic's capture shows none on this layout; its two switch slots wait for a
            // capture with a patch that maps them)
        ],
    },
    Desc {
        name: "General Aux 12",
        look: Look::Red,
        frames: &[[37.0, 34.75, 246.75, 226.0], [258.2, 34.75, 468.2, 226.0], [480.2, 34.75, 690.5, 226.0]],
        slots: &[
            m(92.8, 90.5, 1.0, 46.2), m(192.0, 90.5, 1.0, 46.2), m(312.8, 90.5, 1.0, 46.2), m(413.8, 90.5, 1.0, 46.2), i(535.0, 90.5, 1.0, 46.2), i(635.8, 90.5, 1.0, 46.2),
            i(92.8, 185.5, 1.0, 141.2), i(192.0, 185.5, 1.0, 141.2), i(312.8, 185.5, 1.0, 141.2), i(413.8, 185.5, 1.0, 141.2), i(535.0, 185.5, 1.0, 141.2), i(635.8, 185.5, 1.0, 141.2),
        ],
    },
    Desc {
        name: "General Audio 12",
        look: Look::Blue,
        frames: &[[37.0, 34.75, 246.75, 226.0], [258.2, 34.75, 468.2, 226.0], [480.2, 34.75, 690.5, 226.0]],
        slots: &[
            m(92.8, 90.5, 1.0, 46.2), m(192.0, 90.5, 1.0, 46.2), m(312.8, 90.5, 1.0, 46.2), m(413.8, 90.5, 1.0, 46.2), m(535.0, 90.5, 1.0, 46.2), m(635.8, 90.5, 1.0, 46.2),
            i(92.8, 185.5, 1.0, 141.2), i(192.0, 185.5, 1.0, 141.2), i(312.8, 185.5, 1.0, 141.2), i(413.8, 185.5, 1.0, 141.2), i(535.0, 185.5, 1.0, 141.2), i(635.8, 185.5, 1.0, 141.2),
        ],
    },
    // (General Audio 8's second row: Logic's Space Designer panel in critic/ref, the same frames
    // and columns, knobs 90.5 pt lower)
    Desc {
        name: "General Audio 8",
        look: Look::Blue,
        frames: &[[88.5, 34.75, 359.8, 226.0], [371.2, 34.75, 642.5, 226.0]],
        slots: &[
            m(162.0, 90.0, 1.0, 45.7), m(286.5, 90.0, 1.0, 45.7), m(446.5, 90.0, 1.0, 45.7), m(569.2, 90.0, 1.0, 45.7),
            m(162.0, 180.5, 1.0, 136.2), m(286.5, 180.5, 1.0, 136.2), m(446.5, 180.5, 1.0, 136.2), m(569.2, 180.5, 1.0, 136.2),
        ],
    },
    // (frames only in their captures: the slots inferred, a column per narrow frame, three in the wide one)
    Desc {
        name: "General Audio 10",
        look: Look::Blue,
        frames: &[[41.0, 34.75, 164.2, 226.0], [178.7, 34.75, 479.2, 226.0], [493.5, 34.75, 593.2, 226.0]],
        slots: &[
            i(102.6, 90.5, 1.0, 46.2), i(228.9, 90.5, 1.0, 46.2), i(329.0, 90.5, 1.0, 46.2), i(429.0, 90.5, 1.0, 46.2), i(543.4, 90.5, 1.0, 46.2),
            i(102.6, 185.5, 1.0, 141.2), i(228.9, 185.5, 1.0, 141.2), i(329.0, 185.5, 1.0, 141.2), i(429.0, 185.5, 1.0, 141.2), i(543.4, 185.5, 1.0, 141.2),
        ],
    },
    Desc {
        name: "General Audio",
        look: Look::Blue,
        frames: &[[41.0, 34.75, 164.2, 226.0], [178.7, 34.75, 479.2, 226.0], [493.5, 34.75, 593.2, 226.0]],
        slots: &[
            i(102.6, 90.5, 1.0, 46.2), i(228.9, 90.5, 1.0, 46.2), i(329.0, 90.5, 1.0, 46.2), i(429.0, 90.5, 1.0, 46.2), i(543.4, 90.5, 1.0, 46.2),
            i(102.6, 185.5, 1.0, 141.2), i(228.9, 185.5, 1.0, 141.2), i(329.0, 185.5, 1.0, 141.2), i(429.0, 185.5, 1.0, 141.2), i(543.4, 185.5, 1.0, 141.2),
        ],
    },
    Desc {
        name: "Drum Channel",
        look: Look::Blue,
        frames: &[[41.0, 34.75, 164.2, 226.0], [178.7, 34.75, 479.2, 226.0], [493.5, 34.75, 593.2, 226.0]],
        slots: &[
            i(102.6, 90.5, 1.0, 46.2), i(228.9, 90.5, 1.0, 46.2), i(329.0, 90.5, 1.0, 46.2), i(429.0, 90.5, 1.0, 46.2), i(543.4, 90.5, 1.0, 46.2),
            i(102.6, 185.5, 1.0, 141.2), i(228.9, 185.5, 1.0, 141.2), i(329.0, 185.5, 1.0, 141.2), i(429.0, 185.5, 1.0, 141.2), i(543.4, 185.5, 1.0, 141.2),
        ],
    },
    Desc {
        name: "General Audio Default",
        look: Look::Blue,
        frames: &[[95.3, 34.75, 217.5, 226.0], [232.5, 34.75, 533.5, 226.0]],
        slots: &[
            i(156.4, 90.5, 1.0, 46.2), i(282.5, 90.5, 1.0, 46.2), i(383.0, 90.5, 1.0, 46.2), i(483.5, 90.5, 1.0, 46.2),
            i(156.4, 185.5, 1.0, 141.2), i(282.5, 185.5, 1.0, 141.2), i(383.0, 185.5, 1.0, 141.2), i(483.5, 185.5, 1.0, 141.2),
        ],
    },
    // Modern Black 10: Logic's Automatic capture of Steinway Grand Piano (auto-by-patch/, all ten
    // measured; its panel 734 × 239 resampled to 730 × 236): knob discs r 20, rings to r 28
    Desc {
        name: "Modern Black 10",
        look: Look::ModernBlack,
        frames: &[[15.25, 35.75, 421.0, 216.75], [431.5, 35.75, 713.0, 216.75]],
        slots: &[
            m(97.0, 89.9, 1.0, 51.5), m(218.2, 89.9, 1.0, 51.5), m(339.0, 89.9, 1.0, 51.5), m(509.0, 89.9, 1.0, 51.5), m(634.2, 89.9, 1.0, 51.5),
            m(97.4, 173.0, 1.0, 134.6), m(218.0, 173.0, 1.0, 134.6), m(339.0, 173.0, 1.0, 134.6), m(509.0, 173.0, 1.0, 134.6), m(634.2, 173.0, 1.0, 134.6),
        ],
    },
    // Modern Black 12 / 66 / 8 (the layout captures, native 730 × 236): 12 = big knobs three by two
    // a frame, 66 = small knobs three by two a frame, 8 = small knobs in a row, no frames
    Desc {
        name: "Modern Black 12",
        look: Look::ModernBlack,
        frames: &[[15.25, 35.75, 360.0, 216.75], [369.0, 35.75, 713.8, 216.75]],
        slots: &[
            m(59.0, 90.1, 1.0, 52.25), m(174.0, 90.1, 1.0, 52.25), m(287.0, 90.1, 1.0, 52.25), m(413.5, 90.1, 1.0, 52.25), i(527.5, 90.1, 1.0, 52.25), i(641.5, 90.1, 1.0, 52.25),
            i(59.0, 173.0, 1.0, 135.0), i(174.0, 173.0, 1.0, 135.0), i(287.0, 173.0, 1.0, 135.0), i(413.5, 173.0, 1.0, 135.0), i(527.5, 173.0, 1.0, 135.0), i(641.5, 173.0, 1.0, 135.0),
        ],
    },
    Desc {
        name: "Modern Black 66",
        look: Look::ModernBlackSmall,
        frames: &[[15.25, 35.75, 360.0, 216.75], [369.0, 35.75, 713.8, 216.75]],
        slots: &[
            m(63.0, 84.5, 1.0, 52.25), m(174.0, 84.5, 1.0, 52.25), m(288.5, 84.5, 1.0, 52.25), m(414.0, 84.5, 1.0, 52.25), i(525.0, 84.5, 1.0, 52.25), i(639.5, 84.5, 1.0, 52.25),
            i(63.0, 174.5, 1.0, 142.25), i(174.0, 174.5, 1.0, 142.25), i(288.5, 174.5, 1.0, 142.25), i(414.0, 174.5, 1.0, 142.25), i(525.0, 174.5, 1.0, 142.25), i(639.5, 174.5, 1.0, 142.25),
        ],
    },
    Desc {
        name: "Modern Black 8",
        look: Look::ModernBlackSmall,
        frames: &[],
        slots: &[
            m(58.8, 118.5, 1.0, 81.75), m(147.0, 118.5, 1.0, 81.75), m(234.8, 118.5, 1.0, 81.75), m(321.5, 118.5, 1.0, 81.75),
            i(409.1, 118.5, 1.0, 81.75), i(496.7, 118.5, 1.0, 81.75), i(584.3, 118.5, 1.0, 81.75), i(671.9, 118.5, 1.0, 81.75),
        ],
    },
    // Modern Synth 8 / 12: Automatic captures of Animated Sparks and Echo Chords (all measured):
    // knob discs r 13.5 in black rings to r 20
    Desc {
        name: "Modern Synth 8",
        look: Look::ModernSynth,
        frames: &[],
        slots: &[
            m(57.5, 118.5, 1.0, 81.75), m(145.2, 118.5, 1.0, 81.75), m(232.9, 118.5, 1.0, 81.75), m(320.6, 118.5, 1.0, 81.75),
            m(408.3, 118.5, 1.0, 81.75), m(496.0, 118.5, 1.0, 81.75), m(583.7, 118.5, 1.0, 81.75), m(671.4, 118.5, 1.0, 81.75),
        ],
    },
    Desc {
        name: "Modern Synth 12",
        look: Look::ModernSynth,
        frames: &[],
        slots: &[
            m(67.2, 70.5, 1.0, 35.2), m(166.5, 70.5, 1.0, 35.2), m(311.8, 70.5, 1.0, 35.2), m(410.9, 70.5, 1.0, 35.2), m(557.0, 70.5, 1.0, 35.2), m(657.0, 70.5, 1.0, 35.2),
            m(67.0, 165.2, 1.0, 130.0), m(166.8, 165.2, 1.0, 130.0), m(311.8, 165.2, 1.0, 130.0), m(411.0, 165.2, 1.0, 130.0), m(557.0, 165.2, 1.0, 130.0), m(657.0, 165.2, 1.0, 130.0),
        ],
    },
    // ---- 2026-11-25 batch (measured from mac-sc/layouts; slots past the capture's mapped controls inferred)
    // Vintage Clav: knobs (570.8 | 661.8, 70.2), labels' caps 23; the rest: a row of five at the same pitch and a
    // second row 95 lower (inferred)
    Desc {
        name: "Vintage Clav",
        look: Look::VintageClav,
        frames: &[],
        slots: &[
            m(570.8, 70.2, 0.95, 23.0), m(661.8, 70.2, 0.95, 23.0),
            i(479.8, 70.2, 0.95, 23.0), i(388.8, 70.2, 0.95, 23.0), i(297.8, 70.2, 0.95, 23.0),
            i(297.8, 165.0, 0.95, 118.0), i(388.8, 165.0, 0.95, 118.0), i(479.8, 165.0, 0.95, 118.0), i(570.8, 165.0, 0.95, 118.0), i(661.8, 165.0, 0.95, 118.0),
        ],
    },
    // Acoustic Drums: frames 8.5..391.5 / 406.8..554.5 / 569.5..720 × 25.75..226; gold knobs (cap r 20.6)
    // at y 85 (row 2: 185), labels' caps 38 / 137; all 8 in the capture (order of the last four guessed)
    Desc {
        name: "Acoustic Drums",
        look: Look::AcousticDrums,
        frames: &[[8.5, 25.75, 391.5, 226.0], [406.8, 25.75, 554.5, 226.0], [569.5, 25.75, 720.0, 226.0]],
        slots: &[
            m(58.0, 85.0, 1.0, 38.0), m(182.5, 85.0, 1.0, 38.0), m(311.0, 85.0, 1.0, 38.0), m(480.8, 85.8, 1.0, 38.0),
            m(182.5, 185.0, 1.0, 137.0), m(311.0, 185.0, 1.0, 137.0), m(58.0, 185.0, 1.0, 137.0), m(645.0, 86.2, 1.0, 38.0),
        ],
    },
    // Electronic Drums 10: rules at x 48.5 / 154.5 / 574 / 680.5, title bars y 13..29.5; knobs (r 25.6) at y 93.4
    // (row 2: 184.2), labels' caps 47 / 138
    Desc {
        name: "Electronic Drums 10",
        look: Look::ElectronicDrums,
        frames: &[[48.5, 13.0, 154.5, 222.0], [154.5, 13.0, 574.0, 222.0], [574.0, 13.0, 680.5, 222.0]],
        slots: &[
            m(205.9, 93.4, 1.0, 47.0), m(312.1, 93.4, 1.0, 47.0), m(417.8, 93.4, 1.0, 47.0), m(523.5, 93.4, 1.0, 47.0), m(629.1, 93.4, 1.0, 47.0),
            m(206.1, 184.2, 1.0, 138.0), i(312.1, 184.2, 1.0, 138.0), i(417.8, 184.2, 1.0, 138.0), i(523.5, 184.2, 1.0, 138.0), i(629.1, 184.2, 1.0, 138.0),
        ],
    },
    // Electronic Drums 12: rules at 48.5 / 463 / 680.5 (frames measured, nothing mapped: slots inferred at
    // Electronic Drums 10's rows and pitch)
    Desc {
        name: "Electronic Drums 12",
        look: Look::ElectronicDrums,
        frames: &[[48.5, 13.0, 463.0, 222.0], [463.0, 13.0, 680.5, 222.0]],
        slots: &[
            i(100.8, 93.4, 1.0, 47.0), i(203.6, 93.4, 1.0, 47.0), i(306.4, 93.4, 1.0, 47.0), i(409.2, 93.4, 1.0, 47.0), i(517.4, 93.4, 1.0, 47.0), i(626.0, 93.4, 1.0, 47.0),
            i(100.8, 184.2, 1.0, 138.0), i(203.6, 184.2, 1.0, 138.0), i(306.4, 184.2, 1.0, 138.0), i(409.2, 184.2, 1.0, 138.0), i(517.4, 184.2, 1.0, 138.0), i(626.0, 184.2, 1.0, 138.0),
        ],
    },
    // Vintage Synth 6: one hairline frame 73.8..657.8 × 54.5..181.8 (nothing mapped: one row of six inferred)
    Desc {
        name: "Vintage Synth 6",
        look: Look::VintageDark,
        frames: &[[73.8, 54.5, 657.8, 181.8]],
        slots: &[
            i(122.5, 128.0, 1.0, 84.0), i(219.8, 128.0, 1.0, 84.0), i(317.1, 128.0, 1.0, 84.0), i(414.4, 128.0, 1.0, 84.0), i(511.7, 128.0, 1.0, 84.0), i(609.0, 128.0, 1.0, 84.0),
        ],
    },
    // Mellotron: frames 20.2..257.8 / 274.8..482.8 / 499.2..707.2 × 17.75..219.25; knobs (r 26.4 at the lobes)
    // (139, 177) label 131, (331 | 427 | 555, 79) labels 34; the rest inferred
    Desc {
        name: "Mellotron",
        look: Look::VintageDark,
        frames: &[[20.2, 17.75, 257.8, 219.25], [274.8, 17.75, 482.8, 219.25], [499.2, 17.75, 707.2, 219.25]],
        slots: &[
            m(139.0, 177.0, 1.0, 131.0), m(331.0, 79.0, 1.0, 34.0), m(427.0, 79.0, 1.0, 34.0), m(555.0, 79.0, 1.0, 34.0),
            i(651.0, 79.0, 1.0, 34.0), i(139.0, 79.0, 1.0, 34.0), i(331.0, 177.0, 1.0, 131.0), i(427.0, 177.0, 1.0, 131.0),
        ],
    },
    // Modern Black 2 Tab: Modern Black 12's two frames (measured: 15.25..360 / 369..713.8 × 35.75..216.75), nothing
    // mapped: Modern Black 12's slots, inferred
    Desc {
        name: "Modern Black 2 Tab",
        look: Look::ModernBlack,
        frames: &[[15.25, 35.75, 360.0, 216.75], [369.0, 35.75, 713.8, 216.75]],
        slots: &[
            i(63.0, 84.5, 1.0, 52.25), i(174.0, 84.5, 1.0, 52.25), i(288.5, 84.5, 1.0, 52.25), i(414.0, 84.5, 1.0, 52.25), i(525.0, 84.5, 1.0, 52.25), i(639.5, 84.5, 1.0, 52.25),
            i(63.0, 174.5, 1.0, 142.25), i(174.0, 174.5, 1.0, 142.25), i(288.5, 174.5, 1.0, 142.25), i(414.0, 174.5, 1.0, 142.25), i(525.0, 174.5, 1.0, 142.25), i(639.5, 174.5, 1.0, 142.25),
        ],
    },
    // Modern Synth 2 Tab: the Transform Pad 30..577 × 30..224 (4 x 2 cells, title cap 18), knobs (r 25) at
    // (649.9, 75.9) label 33 and (649.7, 174.8) label 132
    Desc {
        name: "Modern Synth 2 Tab",
        look: Look::ModernSynthTab,
        frames: &[],
        slots: &[m(649.9, 75.9, 1.0, 33.0), m(649.7, 174.8, 1.0, 132.0)],
    },
];

/// The layouts not built from their captures yet: drawn with `fallback`.
pub const NOT_BUILT: &[&str] = &[
];

/// A layout's measured description.
pub fn find(name: &str) -> Option<&'static Desc> {
    all().find(|d| d.name == name)
}

/// Every built layout: the hand-measured ones and the skins (crate::scskins).
pub fn all() -> impl Iterator<Item = &'static Desc> {
    DESCS.iter().chain(crate::scskins::SKIN_DESCS.iter())
}

/// The look for a layout not built yet: the measured Generic Black panel for its number of
/// controls (6, 8 or 12 places).
pub fn fallback(controls: usize) -> &'static Desc {
    let n = match controls {
        0..=6 => "Generic Black 6",
        7 | 8 => "Generic Black 8",
        _ => "Generic Black 12",
    };
    find(n).unwrap_or(&DESCS[0])
}

/// The description a layout is drawn with.
pub fn for_layout(name: &str, controls: usize) -> &'static Desc {
    find(name).unwrap_or_else(|| fallback(controls))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_logic_layout_is_built_or_listed_for_the_fallback() {
        // (LAYOUTS: the Mac's LAYOUTS.txt, Logic 13's Layout pop-up)
        let logic: Vec<&str> = crate::smartcontrols::LAYOUTS.iter().map(|l| l.0).collect();
        assert_eq!(logic.len(), 75, "Logic 13 lists 75 layouts");
        for n in &logic {
            assert!(find(n).is_some() != NOT_BUILT.contains(n), "{n}: built xor listed");
        }
        assert_eq!(all().count() + NOT_BUILT.len(), 75);
        assert!(NOT_BUILT.is_empty(), "every Logic 13 layout is built");
    }

    #[test]
    fn descriptions_fit_the_panel_and_slots_sit_in_frames() {
        for d in all() {
            for f in d.frames {
                assert!(f[0] >= 0.0 && f[1] >= 0.0 && f[2] <= SIZE.0 && f[3] <= SIZE.1 && f[0] < f[2] && f[1] < f[3], "{}", d.name);
            }
            for s in d.slots {
                assert!(d.frames.is_empty() || d.frames.iter().any(|f| s.x > f[0] && s.x < f[2] && s.y > f[1] && s.y < f[3]), "{} {:?}", d.name, s);
                assert!(s.x > 0.0 && s.x < SIZE.0 && s.y > 0.0 && s.y < SIZE.1, "{} {:?}", d.name, s);
                assert!(s.label_y < s.y && s.k > 0.5);
            }
        }
        assert_eq!(find("Generic Black 8").map(|d| d.slots.len()), Some(8));
        assert_eq!(find("Generic Black 8").unwrap().slots.iter().filter(|s| s.measured).count(), 4);
        assert_eq!(fallback(8).name, "Generic Black 8");
        assert_eq!(fallback(10).name, "Generic Black 12");
        assert_eq!(fallback(4).name, "Generic Black 6");
        assert_eq!(for_layout("Vintage Synth 8", 10).name, "Vintage Synth 8");
        assert_eq!(for_layout("No Such Layout", 10).name, "Generic Black 12");
        assert_eq!(for_layout("Vintage Clav", 10).name, "Vintage Clav");
    }
}
