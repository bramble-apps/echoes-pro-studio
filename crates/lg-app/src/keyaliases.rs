//! Logic key command names that run existing Studio functions under the names Logic's key
//! command tables use (Mixer ▸ Show/Hide …, Step Sequencer edit modes and MIDI In / Out, the
//! Score's Settings: Guitar Tablature / Extended Layout panes).

pub const COMMANDS: &[&str] = &[
    "Show/Hide Long Faders",
    "Show/Hide Track Icon",
    "Show/Hide Track Number",
    "Show/Hide Notes",
    "Apply Channel Strip Configuration User Default",
    "Set Global Edit Mode to Step Rate",
    "Toggle MIDI In (Step Record)",
    "Toggle MIDI Out (Note Preview)",
    "Settings: Guitar Tablature",
    "Settings: Extended Layout",
];
