//! "Consolidated" saving of a Sampler instrument: the samples of all its zones merged into as
//! few CAF files as possible (one per channel count and sample rate); each zone then names the
//! CAF and reads its stretch with the Sample Start / End offsets.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::sampler::{Pcm, SampleData};
use crate::sampler_doc::SamplerDoc;

/// A CAF file (Core Audio Format): 32-bit float linear PCM, big-endian.
pub fn caf_float(rate: u32, chans: &[Vec<f32>]) -> Vec<u8> {
    let c = chans.len().max(1);
    let n = chans.iter().map(|x| x.len()).max().unwrap_or(0);
    let mut out = Vec::with_capacity(n * c * 4 + 64);
    out.extend_from_slice(b"caff");
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(b"desc");
    out.extend_from_slice(&32i64.to_be_bytes());
    out.extend_from_slice(&(rate as f64).to_be_bytes());
    out.extend_from_slice(b"lpcm");
    out.extend_from_slice(&1u32.to_be_bytes()); // float, big-endian
    out.extend_from_slice(&((4 * c) as u32).to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&(c as u32).to_be_bytes());
    out.extend_from_slice(&32u32.to_be_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&((4 + n * c * 4) as i64).to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    for f in 0..n {
        for ch in chans {
            out.extend_from_slice(&ch.get(f).copied().unwrap_or(0.0).to_be_bytes());
        }
    }
    out
}

/// Saves `doc` as an SFZ at `path` with its samples consolidated into CAF files in `dir`.
/// `doc` itself is left as it is. Returns the CAF files written.
pub fn save_consolidated(doc: &SamplerDoc, path: &Path, dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut d = doc.clone();
    std::fs::create_dir_all(dir)?;
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Samples".into());
    let mut groups: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
    for (i, z) in d.zones.iter().enumerate() {
        if let Some(a) = &z.audio {
            groups.entry((a.ch.len().clamp(1, 2), a.rate as u32)).or_default().push(i);
        }
    }
    let many = groups.len() > 1;
    let mut written = Vec::new();
    for ((nch, rate), idxs) in groups {
        let mut chans: Vec<Vec<f32>> = vec![Vec::new(); nch];
        let mut bases = Vec::new();
        for &i in &idxs {
            let a = d.zones[i].audio.clone().unwrap_or_else(|| Arc::new(SampleData { rate: 0.0, ch: vec![] }));
            let n = a.ch.first().map(|c| c.len()).unwrap_or(0);
            bases.push(chans[0].len());
            for (c, out) in chans.iter_mut().enumerate() {
                let src = &a.ch[c.min(a.ch.len() - 1)];
                out.extend((0..n).map(|k| src.at(k)));
            }
        }
        let file = dir.join(if many { format!("{stem} {nch}ch {rate}.caf") } else { format!("{stem}.caf") });
        std::fs::write(&file, caf_float(rate, &chans))?;
        let merged = Arc::new(SampleData { rate: rate as f32, ch: chans.into_iter().map(Pcm::F32).collect() });
        for (&i, base) in idxs.iter().zip(bases) {
            let z = &mut d.zones[i];
            let n = z.audio.as_ref().and_then(|a| a.ch.first()).map(|c| c.len()).unwrap_or(0);
            let end = if z.end == 0 { n } else { z.end.min(n) };
            z.start += base;
            z.end = base + end;
            z.loop_start += base;
            z.loop_end += base;
            z.anchor += base;
            z.audio = Some(merged.clone());
            z.file = Some(file.clone());
        }
        written.push(file);
    }
    // a tail's audio file goes next to the CAFs
    for z in d.zones.iter_mut() {
        if let Some(t) = z.tail.as_mut()
            && t.file.exists()
            && let Some(name) = t.file.file_name()
        {
            let dest = dir.join(name);
            if dest != t.file {
                std::fs::copy(&t.file, &dest)?;
            }
            t.file = dest;
        }
    }
    d.save(path, None)?;
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampler_doc::Drop;

    fn tone(hz: f32, n: usize, stereo: bool) -> Arc<SampleData> {
        let v: Vec<f32> = (0..n).map(|i| (std::f32::consts::TAU * hz * i as f32 / 48000.0).sin() * 0.4).collect();
        Arc::new(SampleData { rate: 48000.0, ch: if stereo { vec![Pcm::F32(v.clone()), Pcm::F32(v)] } else { vec![Pcm::F32(v)] } })
    }

    #[test]
    fn zones_share_few_caf_files_and_read_back_the_same() {
        let dir = std::env::temp_dir().join(format!("bs-cons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut d = SamplerDoc::new();
        let files = vec![
            (PathBuf::from("a.wav"), tone(220.0, 3000, false), None, None),
            (PathBuf::from("b.wav"), tone(330.0, 2000, false), None, None),
            (PathBuf::from("c.wav"), tone(440.0, 1000, true), None, None),
        ];
        d.add_loaded(files, Drop::Chromatic);
        d.zones[1].start = 100;
        d.zones[1].end = 1900;
        let path = dir.join("Inst.sfz");
        let written = save_consolidated(&d, &path, &dir.join("Samples")).unwrap();
        assert_eq!(written.len(), 2, "one mono and one stereo CAF");
        assert!(written.iter().all(|f| f.extension().is_some_and(|e| e == "caf")));
        let back = SamplerDoc::load(&path).unwrap();
        assert_eq!(back.zones.len(), 3);
        // every zone plays the stretch it had
        for (i, z) in back.zones.iter().enumerate() {
            let (a, b) = (&d.zones[i], z);
            let (sa, ea) = (a.start, if a.end == 0 { a.frames() } else { a.end });
            assert_eq!(b.end - b.start, ea - sa, "zone {i} length");
            let (orig, now) = (a.audio.as_ref().unwrap(), b.audio.as_ref().unwrap());
            for k in [0usize, 10, 500] {
                assert!((orig.ch[0].at(sa + k) - now.ch[0].at(b.start + k)).abs() < 1e-6, "zone {i} at {k}");
            }
        }
        // the original instrument is untouched
        assert_eq!((d.zones[1].start, d.zones[1].end), (100, 1900));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
