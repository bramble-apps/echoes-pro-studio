use crate::app::{App, Bottom};
use egui::{vec2, Pos2, Rect};

fn run_frame(app: &mut App, t: f64) {
    use eframe::App as _;
    let ctx = app.ctx.clone();
    let mut input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        time: Some(t),
        ..Default::default()
    };
    app.raw_input_hook(&ctx, &mut input);
    let mut frame = eframe::Frame::_new_kittest();
    let mut out = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
    out.textures_delta.clear();
}

fn app_with_tracks(n: usize) -> App {
    let mut app = crate::tm::test_app();
    app.bottom = Bottom::Mixer;
    app.show_inspector = true;
    app.show_control_bar = true;
    if let Some(p) = app.project.as_mut() {
        let template = p.tracks[0].clone();
        while p.tracks.len() < n {
            let mut tr = template.clone();
            tr.name = format!("Track {}", p.tracks.len() + 1);
            tr.row = p.tracks.len() as u32 + 1;
            p.tracks.push(tr);
            app.programs.push(0);
        }
    }
    for i in 0..n {
        crate::mixstate::edit_inserts(&mut app, i, |v| {
            v.push(crate::mixstate::new_plugin("Channel EQ"));
            v.push(crate::mixstate::new_plugin("Compressor"));
        });
        app.add_send(i, 0);
    }
    app.after_edit();
    app
}

#[test]
fn frame_engine_locks_are_constant_with_track_count() {
    let mut small = app_with_tracks(4);
    run_frame(&mut small, 0.25);
    crate::audiotrace::reset_lock_count();
    run_frame(&mut small, 0.50);
    let locks_4 = crate::audiotrace::lock_count();

    let mut large = app_with_tracks(16);
    run_frame(&mut large, 0.25);
    crate::audiotrace::reset_lock_count();
    run_frame(&mut large, 0.50);
    let locks_16 = crate::audiotrace::lock_count();
    let callers_16 = crate::audiotrace::lock_callers();

    assert_eq!(
        locks_4, locks_16,
        "engine lock count must not scale with track count (4 tracks: {locks_4}, 16 tracks: {locks_16})"
    );
    assert_eq!(
        locks_16, 2,
        "expected exactly 2 engine locks per frame (1 snapshot + 1 plugin idle), got {locks_16}: {callers_16:?}"
    );
}

#[test]
fn mid_frame_mutations_update_snapshot() {
    let mut app = crate::tm::test_app();
    app.refresh_ui_snap();
    assert!(app.ui_snap.valid);
    assert!(!app.playing());

    app.play_stop();
    assert!(app.playing());
    app.locate(5760.0);
    assert_eq!(app.position(), 5760.0);
    app.toggle_cycle();
    assert!(app.cycle_on());
    app.set_master_gain(0.5);
    assert!((app.master_gain() - 0.5).abs() < 1e-6);
    app.halt();
    assert!(!app.playing());

    app.clear_ui_snap();
    assert!(!app.ui_snap.valid);
}

#[test]
fn engine_reads_outside_frame_see_direct_mutations() {
    let mut app = crate::tm::test_app();
    {
        let mut e = app.engine.lock().unwrap();
        e.playing = true;
        e.pos = 7680.0;
        e.cycle_on = true;
        e.cycle = Some((3840, 7680));
        e.metronome = true;
        e.master = 0.5;
        e.ext.skip_cycle = true;
        e.ext.load = 0.42;
    }
    assert!(app.playing());
    assert_eq!(app.position(), 7680.0);
    assert!(app.cycle_on());
    assert_eq!(app.engine_cycle(), Some((3840, 7680)));
    assert!(crate::settings8::skip_cycle(&app));
    assert!((crate::settings8::load(&app) - 0.42).abs() < 1e-6);

    app.play_stop();
    assert!(!app.playing());
    app.locate(1920.0);
    assert_eq!(app.position(), 1920.0);
    app.toggle_cycle();
    assert!(!app.cycle_on());
}
