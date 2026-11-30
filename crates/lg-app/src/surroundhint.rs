//! A surround project needs a surround speaker system (Logic: Connect speakers). Making the
//! project surround says so: the sound card's two channels play a folded-down (or binaural) mix
//! until a multichannel interface is assigned in Settings ▸ Audio ▸ I/O Assignments.

pub const NOTICE: &str = "Surround projects need a surround speaker system: on a two-channel output the mix is folded down (Settings ▸ Audio ▸ I/O Assignments ▸ Output)";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_surround_strip_says_a_speaker_system_is_needed() {
        let mut app = crate::tm::test_app();
        assert!(!crate::surround::active(&app));
        crate::surround::set_output(&mut app, 0, crate::audio::Out::Surround);
        assert!(crate::surround::active(&app));
        assert!(app.message.as_ref().is_some_and(|m| m.0.contains("surround speaker system")));
    }
}
