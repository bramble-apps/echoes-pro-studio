//! Multi-channel Drum Kit Designer kits need Plug-in Latency Compensation set to All (Logic
//! Pro 13, Settings ▸ Audio ▸ General): their mic channel strips each run their own effects, and
//! only All keeps them in time. The Drum Kit Designer window says so and sets it in one click;
//! picking a multi-channel kit with another setting says so in the message line.

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

pub const NOTICE: &str = "Multi-channel kits need Plug-in Latency Compensation set to All";

/// Whether the kit's mic channels would be out of time: a multi-channel kit with compensation
/// on Audio and Software Instrument Tracks only.
pub fn needs_all(multichannel: bool, compensate_all: bool) -> bool {
    multichannel && !compensate_all
}

/// Sets Plug-in Latency Compensation to All (what Settings ▸ Audio ▸ General does).
pub fn set_all(app: &mut App) {
    if !app.mix.compensate {
        app.mix.compensate = true;
        app.load_engine();
    }
    app.tell("Plug-in Latency Compensation: All");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_multichannel_kits_under_partial_compensation_need_it() {
        assert!(needs_all(true, false));
        assert!(!needs_all(true, true));
        assert!(!needs_all(false, false));
    }

    #[test]
    fn set_all_turns_compensation_on() {
        let mut app = crate::tm::test_app();
        app.mix.compensate = false;
        set_all(&mut app);
        assert!(app.mix.compensate);
    }
}
