use std::time::Instant;

use lg_fx::convolve::Convolver;

struct Lcg(u64);

impl Lcg {
    fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let bits = (self.0 >> 40) as u32;
        (bits as f32 / ((1u32 << 24) as f32)) * 2.0 - 1.0
    }
}

#[test]
fn convolver_matches_direct_across_all_levels_and_reloads() {
    let mut rng = Lcg(42);
    let ir: Vec<f32> = (0..10_000)
        .map(|i| rng.next_f32() * (-(i as f32) / 3000.0).exp())
        .collect();
    let x: Vec<f32> = (0..14_000).map(|_| rng.next_f32()).collect();

    let mut conv = Convolver::new(20_000);
    conv.load(&ir);
    let y: Vec<f32> = x.iter().map(|&v| conv.run(v)).collect();

    // Check every boundary transition (HEAD=128, B1=128..2175, B2=2176+) plus dense interior samples.
    let mut max_err = 0.0f64;
    for n in (0..x.len()).step_by(97).chain([0, 1, 127, 128, 129, 255, 256, 2175, 2176, 2177, 4095, 4096, 4223, 4224, 6272, 13999]) {
        let mut ref_y = 0.0f64;
        for k in 0..ir.len().min(n + 1) {
            ref_y += ir[k] as f64 * x[n - k] as f64;
        }
        let err = (y[n] as f64 - ref_y).abs();
        max_err = max_err.max(err);
        assert!(err < 1e-3, "sample {n}: got {}, expected {ref_y} (err {err})", y[n]);
    }

    // Reload with a shorter IR and verify stale partitions are cleared.
    let short_ir = vec![0.5f32; 200];
    conv.load(&short_ir);
    let y2: Vec<f32> = (0..3000).map(|i| conv.run(if i == 0 { 1.0 } else { 0.0 })).collect();
    for (i, &v) in y2.iter().enumerate() {
        let expect = if i < 200 { 0.5 } else { 0.0 };
        assert!((v - expect).abs() < 1e-4, "short ir impulse at {i}: got {v}, expected {expect}");
    }

    // Reload with empty IR produces exact silence.
    conv.load(&[]);
    for _ in 0..5000 {
        assert_eq!(conv.run(1.0), 0.0);
    }
    eprintln!("convolver max_err={max_err:.2e}");
}

#[test]
fn convolver_long_ir_block_timing() {
    let mut rng = Lcg(99);
    let taps = 240_000usize; // 5 seconds at 48 kHz
    let ir: Vec<f32> = (0..taps)
        .map(|i| rng.next_f32() * (-(i as f32) / 60_000.0).exp())
        .collect();
    let mut conv = Convolver::new(taps);
    conv.load(&ir);

    let block = 64usize;
    let blocks = 256usize; // 8 full Level-2 periods
    let input: Vec<f32> = (0..block * blocks).map(|_| rng.next_f32()).collect();

    // Warm up one full Level-2 period so caches and FDL are active.
    for &s in &input[..2048] {
        std::hint::black_box(conv.run(s));
    }

    let mut times_us = Vec::with_capacity(blocks);
    let mut checksum = 0.0f32;
    let total_t0 = Instant::now();
    for b in 0..blocks {
        let t0 = Instant::now();
        for &s in &input[b * block..(b + 1) * block] {
            checksum += conv.run(s);
        }
        times_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let total_ms = total_t0.elapsed().as_secs_f64() * 1e3;
    std::hint::black_box(checksum);

    let mean_us = times_us.iter().sum::<f64>() / times_us.len() as f64;
    let max_us = times_us.iter().copied().fold(0.0f64, f64::max);
    let mut sorted = times_us.clone();
    sorted.sort_by(f64::total_cmp);
    let p99_us = sorted[(sorted.len() * 99) / 100];
    eprintln!(
        "convolver 5s IR (240k taps, 256x64): total={total_ms:.2}ms mean={mean_us:.1}us p99={p99_us:.1}us max={max_us:.1}us spike={:.1}x",
        max_us / mean_us.max(1e-6)
    );
}
