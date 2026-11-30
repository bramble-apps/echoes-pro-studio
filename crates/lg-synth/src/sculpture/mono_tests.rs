use super::*;

#[test]
fn mono_mode_channel_aftertouch_reaches_only_that_channels_voice() {
    let mut s = Sculpture::new(44100.0);
    s.params.set(MONO_MODE, 1.0);
    s.refresh();
    s.note_on_ch(2, 60, 100);
    s.note_on_ch(3, 64, 100);
    s.pressure_ch(2, 127);
    let touch: Vec<(u8, f32)> = s.voices.iter().filter(|v| v.on).map(|v| (v.chan, v.chan_touch)).collect();
    let a = touch.iter().find(|t| t.0 == 2).unwrap();
    let b = touch.iter().find(|t| t.0 == 3).unwrap();
    assert!((a.1 - 1.0).abs() < 1e-6, "{touch:?}");
    assert!(b.1.is_nan(), "{touch:?}");
    // the base channel's pressure is the global one
    s.pressure_ch(0, 64);
    assert!((s.glob.aftertouch - 64.0 / 127.0).abs() < 1e-6);
}
