//! render_tracks <project> <out dir> [stems|mix|time|info]: renders a project through the app's own
//! engine, as playback hears it (the substitution, instruments, inserts, sends, mixer and
//! automation the app gives the engine), not the simplified engine of `bounce`.
//!
//! Writes 32-bit float WAVs (so overs above 0 dBFS stay visible): `mix.wav`, and with `stems`
//! one file per track (`NN.wav`, the other tracks muted, fader/pan/inserts/sends on); prints the
//! substitution sheet, each track's inserts and how long the engine takes per block (its load),
//! the whole song and each track alone.
//!
//! Run it with XDG_CONFIG_HOME pointing at a copy of the settings: the app may write there.
use lg_app::{app::App, audio, substitution};
use std::time::Instant;

const BLOCK: usize = 64;

fn write_wav(path: &std::path::Path, s: &[f32]) {
    let rate = audio::rate();
    let data = (s.len() * 4) as u32;
    let mut b = Vec::with_capacity(44 + s.len() * 4);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&3u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 8).to_le_bytes());
    b.extend_from_slice(&8u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for x in s {
        b.extend_from_slice(&x.to_le_bytes());
    }
    std::fs::write(path, b).expect("write wav");
}

/// Renders from..to plus a tail; returns the samples and each block's render time (µs).
fn render(mut e: audio::Engine, from: u32, to: u32, tail_secs: f32) -> (Vec<f32>, Vec<f32>) {
    e.end = None;
    e.pos = from as f64;
    e.playing = true;
    let mut out = Vec::new();
    let mut times = Vec::new();
    let mut buf = vec![0f32; 2 * BLOCK];
    while e.pos < to as f64 {
        let t = Instant::now();
        lg_app::share::render_block(&mut e, &mut buf);
        times.push(t.elapsed().as_secs_f32() * 1e6);
        out.extend_from_slice(&buf);
    }
    e.playing = false;
    e.all_off();
    for _ in 0..(tail_secs * audio::rate() as f32) as usize / BLOCK {
        lg_app::share::render_block(&mut e, &mut buf);
        out.extend_from_slice(&buf);
    }
    (out, times)
}

fn load(times: &[f32]) -> String {
    let block_us = BLOCK as f32 / audio::rate() as f32 * 1e6;
    let mut s = times.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let avg = s.iter().sum::<f32>() / s.len().max(1) as f32;
    let p = |q: f32| s.get(((s.len() as f32 * q) as usize).min(s.len().saturating_sub(1))).copied().unwrap_or(0.0);
    // (the device asks for bigger buffers: the worst 512-frame stretch too)
    let w = 512 / BLOCK;
    let worst512 = times.windows(w).map(|x| x.iter().sum::<f32>()).fold(0.0f32, f32::max);
    format!("avg {:.0}% p99 {:.0}% max {:.0}% of real time per {BLOCK}-frame block; worst 512 frames {:.0}%", 100.0 * avg / block_us, 100.0 * p(0.99) / block_us, 100.0 * p(1.0) / block_us, 100.0 * worst512 / (block_us * w as f32))
}

fn peak_db(s: &[f32]) -> f32 {
    20.0 * s.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-9).log10()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (src, out) = (std::path::PathBuf::from(args.first().expect("project")), std::path::PathBuf::from(args.get(1).expect("out dir")));
    let mode = args.get(2).map(String::as_str).unwrap_or("stems");
    std::fs::create_dir_all(&out).expect("out dir");
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx), None);
    app.open_path(&src);
    // (audio regions are read in the background: wait until they're all in)
    let want: usize = app.project.as_ref().map(|p| p.tracks.iter().flat_map(|t| t.regions.iter()).filter(|r| r.audio.as_ref().is_some_and(|a| a.file.exists())).count()).unwrap_or(0);
    let started = Instant::now();
    let mut last = (0usize, Instant::now());
    loop {
        let have: usize = app.engine.lock().map(|e| e.tracks.iter().map(|t| t.audio.len()).sum()).unwrap_or(0);
        if have != last.0 {
            last = (have, Instant::now());
        }
        if have >= want || last.1.elapsed().as_secs() > 20 || started.elapsed().as_secs() > 300 {
            println!("audio regions loaded: {have} of {want} with files ({:.1} s)", started.elapsed().as_secs_f32());
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let p = app.project.as_ref().expect("project");
    let end = p.tracks.iter().flat_map(|t| t.regions.iter()).filter(|r| !r.muted).map(|r| r.start + r.length).max().unwrap_or(3840);
    println!("rate {} Hz, tempo {:.2}, end tick {end}, {} tracks", audio::rate(), p.tempo, p.tracks.len());
    println!("-- substitution sheet");
    for r in substitution::rows(&app) {
        println!("  {:>2} {:<28} -> {:<28} {:?}{}", r.track + 1, r.logic, if r.studio.is_empty() { "(nothing)" } else { &r.studio }, r.kind, if r.instrument { "" } else { " (effect/loop)" });
    }
    // (RT_MUTE="4,18": tracks muted on top of the song's own mutes, for comparing with a
    // reference that leaves them out)
    let extra_mute: Vec<usize> = std::env::var("RT_MUTE").unwrap_or_default().split(',').filter_map(|x| x.trim().parse::<usize>().ok()).collect();
    let engine = || {
        let mut e = lg_app::surround_ui::offline(&app).expect("engine");
        for k in &extra_mute {
            if let Some(t) = e.tracks.get_mut(k.wrapping_sub(1)) {
                t.mute = true;
            }
        }
        e
    };
    let base = engine();
    println!("-- tracks as the engine has them");
    for (i, t) in base.tracks.iter().enumerate() {
        let notes = t.notes.len();
        let secs: f32 = t.audio.iter().map(|(_, a)| a.len() as f32 / 2.0 / audio::rate() as f32).sum();
        println!("  {:>2} vol {:+.1} dB pan {:+.2}{}{} instr {:?} ({} floats) notes {notes} audio {} ({secs:.1} s) sends {:?} autovol {} autopan {}", i + 1, 20.0 * t.volume.max(1e-6).log10(), t.pan, if t.mute { " MUTE" } else { "" }, if t.solo { " SOLO" } else { "" }, t.instrument, t.instrument_floats.len(), t.audio.len(), t.sends.iter().map(|s| (s.bus, (20.0 * s.gain.max(1e-6).log10() * 10.0).round() / 10.0, s.pre)).collect::<Vec<_>>(), t.auto_volume.len(), t.auto_pan.len());
        for (n, v) in &t.inserts {
            println!("       insert {n}: {:?}", v.iter().map(|x| (x * 1000.0).round() / 1000.0).collect::<Vec<_>>());
        }
    }
    println!("master {:+.1} dB", 20.0 * base.master.max(1e-6).log10());
    println!("master inserts {:?}", base.master_inserts.iter().map(|(n, v)| format!("{n} {:?}", v.iter().take(12).collect::<Vec<_>>())).collect::<Vec<_>>());
    for a in &base.auxes {
        println!("aux bus {} vol {:+.1} dB mute {} out {:?} inserts {:?}", a.bus, 20.0 * a.volume.max(1e-6).log10(), a.mute, a.output, a.inserts.iter().map(|(n, _)| n).collect::<Vec<_>>());
    }
    println!("-- mixer strips (file)");
    for (k, s) in p.mixer.strips.iter().enumerate() {
        println!("  {k:>2} {:?} #{} ch {} {:?} vol {:+.1} pan {:+.2} in {:?} out {:?} plugins {:?} sends {:?}", s.kind, s.number, s.channel, s.name, s.volume_db, s.pan, s.input_bus, s.output_bus, s.plugins.iter().map(|u| (u.slot, u.name.as_str())).collect::<Vec<_>>(), p.mixer.sends_of(k).iter().map(|x| (x.bus, x.level_db, x.pre)).collect::<Vec<_>>());
    }
    println!("-- plug-in units (code, Sampler instrument)");
    for u in &p.units {
        let exs = u.exs.as_ref().and_then(|b| lg_synth::sampler::parse_exs(b)).map(|i| format!(" exs {:?} ({} samples, e.g. {:?})", i.name, i.samples.len(), i.samples.first().map(|s| format!("{}/{}", s.path, if s.file.is_empty() { &s.name } else { &s.file }))));
        println!("  ch {:>3} slot {} {:<14} {:?}{}", u.channel, u.slot, u.name, u.code.as_ref().map(|c| format!("{} {} v{}", c.mfr, c.subtype_text(), c.version)), exs.unwrap_or_default());
    }
    if mode == "info" {
        return;
    }
    if mode == "time" {
        for _ in 0..3 {
            let (_, t) = render(engine(), 0, end, 0.0);
            println!("full song: {}", load(&t));
        }
        return;
    }
    let t0 = Instant::now();
    let (mix, times) = render(engine(), 0, end, 4.0);
    println!("-- mix: {:.1} s rendered in {:.1} s, peak {:+.2} dBFS; {}", mix.len() as f32 / 2.0 / audio::rate() as f32, t0.elapsed().as_secs_f32(), peak_db(&mix), load(&times));
    write_wav(&out.join("mix.wav"), &mix);
    if mode != "stems" {
        return;
    }
    let n = base.tracks.len();
    // (nothing playing: what the engine costs by itself)
    let mut e = engine();
    for t in &mut e.tracks {
        t.mute = true;
        t.solo = false;
    }
    let (_, idle) = render(e, 0, end, 0.0);
    let idle_avg = idle.iter().sum::<f32>() / idle.len().max(1) as f32;
    println!("-- all muted: {}", load(&idle));
    let block_us = BLOCK as f32 / audio::rate() as f32 * 1e6;
    for i in 0..n {
        let mut e = engine();
        let was_muted = e.tracks[i].mute;
        for (k, t) in e.tracks.iter_mut().enumerate() {
            t.mute = k != i;
            t.solo = false;
        }
        let (s, times) = render(e, 0, end, 4.0);
        let avg = times.iter().sum::<f32>() / times.len().max(1) as f32;
        let mx = times.iter().fold(0.0f32, |m, x| m.max(*x));
        println!("  stem {:>2}{}: peak {:+.2} dBFS, cost avg {:+.1}% (over idle) max {:.0}% of a block", i + 1, if was_muted { " (muted in song)" } else { "" }, peak_db(&s), 100.0 * (avg - idle_avg) / block_us, 100.0 * mx / block_us);
        write_wav(&out.join(format!("{:02}.wav", i + 1)), &s);
    }
}
