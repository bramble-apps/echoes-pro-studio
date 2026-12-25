use std::sync::{Arc, Mutex};

use super::*;

struct NanEffect;
impl lg_dsp::Plugin for NanEffect {
    fn params(&self) -> &[lg_dsp::Param] {
        &[]
    }
    fn get(&self, _: u32) -> f32 {
        0.0
    }
    fn set(&mut self, _: u32, _: f32) {}
    fn reset(&mut self) {}
}
impl lg_dsp::Effect for NanEffect {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if let Some(x) = left.first_mut() {
            *x = f32::NAN;
        }
        if let Some(x) = right.first_mut() {
            *x = f32::INFINITY;
        }
    }
}

struct NanInstrument;
impl lg_dsp::Plugin for NanInstrument {
    fn params(&self) -> &[lg_dsp::Param] {
        &[]
    }
    fn get(&self, _: u32) -> f32 {
        0.0
    }
    fn set(&mut self, _: u32, _: f32) {}
    fn reset(&mut self) {}
}
impl lg_dsp::Instrument for NanInstrument {
    fn note_on(&mut self, _: u8, _: u8) {}
    fn note_off(&mut self, _: u8) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(f32::NAN);
        right.fill(f32::NEG_INFINITY);
    }
}

fn empty_track() -> PlayTrack {
    PlayTrack {
        channel: 0,
        program: 0,
        notes: Vec::new(),
        audio: Vec::new(),
        volume: 1.0,
        pan: 0.0,
        mute: false,
        solo: false,
        eq: None,
        instrument: None,
        instrument_floats: Vec::new(),
        instrument_state: None,
        inserts: Vec::new(),
        sends: Vec::new(),
        auto_volume: Vec::new(),
        auto_pan: Vec::new(),
    }
}

#[test]
fn non_finite_effect_and_instrument_outputs_are_sanitized() {
    let mut e = Engine::new();
    e.tracks = vec![empty_track(), empty_track()];
    e.units = vec![
        Units {
            built_for: Some("nan-inst".into()),
            instrument: Some(Box::new(NanInstrument)),
            inserts: vec![Box::new(NanEffect)],
            inserts_for: vec!["nan-fx".into()],
            insert_index: vec![0],
        },
        Units {
            built_for: Some("master-probe".into()),
            instrument: None,
            inserts: Vec::new(),
            inserts_for: Vec::new(),
            insert_index: Vec::new(),
        },
    ];
    e.master_units = Units {
        built_for: None,
        instrument: None,
        inserts: vec![Box::new(NanEffect)],
        inserts_for: vec!["nan-master".into()],
        insert_index: vec![0],
    };
    e.playing = true;
    let mut buf = vec![0.0f32; 2 * BLOCK];
    e.render(&mut buf);
    assert!(buf.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "master output contained non-finite samples");
    assert!(e.master_meter.is_finite());
    assert!(e.ext.master_peak.is_finite());
}

#[test]
fn routed_multichannel_stream_updates_load_and_sanitizes_hw_outputs() {
    let mut e = Engine::new();
    e.tracks = vec![empty_track()];
    e.track_out = vec![Out::Hw(1)];
    e.units = vec![Units {
        built_for: Some("nan-inst".into()),
        instrument: Some(Box::new(NanInstrument)),
        inserts: Vec::new(),
        inserts_for: Vec::new(),
        insert_index: Vec::new(),
    }];
    e.playing = true;
    let eng = Arc::new(Mutex::new(e));
    let mut stream = Stream {
        engine: eng.clone(),
        buf: vec![0.0; BLOCK * 2],
        at: BLOCK * 2,
        chans: 4,
        ch: 0,
        hw: Vec::new(),
        cb: None,
        rt: Arc::new(std::sync::atomic::AtomicI64::new(1)),
    };
    let samples: Vec<f32> = (0..BLOCK * 4 * 2).map(|_| stream.next().unwrap()).collect();
    assert!(samples.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
    let load = eng.lock().unwrap().ext.load;
    assert!(load > 0.0 && load.is_finite(), "routed stream should report engine load, got {load}");
}
