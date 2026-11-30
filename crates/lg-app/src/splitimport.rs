//! Importing split multichannel files: files whose names end in the Bounce Extensions' channel
//! identifiers ("Song.L.wav", "Song.R.wav", "Song.C.wav"...) are grouped, their channels assigned
//! by those identifiers, and converted to one interleaved multichannel file in the project's
//! Audio Files folder (the Project Audio Browser's import: projaudio::add_files).

use std::path::{Path, PathBuf};

use lg_audio::file::AudioFile;
use lg_dsp::surround::{Ch, Format};

use crate::app::App;

/// A set of split files that belong together.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    /// The shared name before the identifiers.
    pub name: String,
    pub dir: PathBuf,
    /// Each file with the channel its identifier assigns, in Logic's channel order.
    pub parts: Vec<(Ch, PathBuf)>,
}

impl Set {
    /// The surround format these channels make (None: a split stereo pair or an odd set).
    pub fn format(&self) -> Option<Format> {
        let chans: Vec<Ch> = self.parts.iter().map(|p| p.0).collect();
        Format::of_channels(&chans).filter(|_| chans.len() > 2)
    }
}

fn order(f: Option<Format>, parts: &mut [(Ch, PathBuf)]) {
    match f {
        Some(f) => parts.sort_by_key(|p| f.index(p.0).unwrap_or(99)),
        None => parts.sort_by_key(|p| Ch::ALL.iter().position(|c| *c == p.0).unwrap_or(99) + if p.0 == Ch::R { 1 } else { 0 }),
    }
}

/// Splits `files` into sets of split files (by the identifiers `ext_of` gives each channel, the
/// Bounce Extensions) and the other files.
pub fn group(files: &[PathBuf], ext_of: &dyn Fn(Ch) -> String) -> (Vec<Set>, Vec<PathBuf>) {
    let mut sets: Vec<Set> = Vec::new();
    let mut rest = Vec::new();
    let mut taken = vec![false; files.len()];
    let mut found: Vec<(usize, String, PathBuf, Ch)> = Vec::new();
    for (i, f) in files.iter().enumerate() {
        let stem = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        // the longest identifier the name ends with
        let hit = Ch::ALL.into_iter().filter_map(|c| {
            let e = ext_of(c);
            (!e.is_empty() && stem.len() > e.len() && stem.ends_with(&e)).then(|| (e.len(), c))
        }).max_by_key(|x| x.0);
        if let Some((n, c)) = hit {
            found.push((i, stem[..stem.len() - n].to_string(), f.parent().map(Path::to_path_buf).unwrap_or_default(), c));
        }
    }
    let mut names: Vec<(String, PathBuf)> = found.iter().map(|x| (x.1.clone(), x.2.clone())).collect();
    names.sort();
    names.dedup();
    for (name, dir) in names {
        let mut parts: Vec<(Ch, PathBuf)> = Vec::new();
        let mut idx = Vec::new();
        for (i, n, d, c) in &found {
            if *n == name && *d == dir && !parts.iter().any(|p| p.0 == *c) {
                parts.push((*c, files[*i].clone()));
                idx.push(*i);
            }
        }
        if parts.len() >= 2 {
            for i in idx {
                taken[i] = true;
            }
            let f = Format::of_channels(&parts.iter().map(|p| p.0).collect::<Vec<_>>());
            order(f.filter(|_| parts.len() > 2), &mut parts);
            sets.push(Set { name, dir, parts });
        }
    }
    for (i, f) in files.iter().enumerate() {
        if !taken[i] {
            rest.push(f.clone());
        }
    }
    (sets, rest)
}

/// Writes the set as one interleaved file at `out` (channels in the set's order); the frames.
pub fn interleave(set: &Set, out: &Path) -> std::io::Result<usize> {
    let mut chans: Vec<Vec<f32>> = Vec::new();
    let mut rate = 48000;
    let mut bits = 24;
    for (k, (_, p)) in set.parts.iter().enumerate() {
        let f = AudioFile::read(p)?;
        if k == 0 {
            rate = f.rate;
            bits = f.bits;
        }
        chans.push(f.mono());
    }
    let n = chans.iter().map(|c| c.len()).max().unwrap_or(0);
    let k = chans.len();
    let mut data = vec![0f32; n * k];
    for (c, buf) in chans.iter().enumerate() {
        for (i, x) in buf.iter().enumerate() {
            data[i * k + c] = *x;
        }
    }
    let mut a = AudioFile::new(rate, k, data);
    a.bits = bits;
    a.write(out)?;
    Ok(n)
}

/// The files to import: every split set replaced by its interleaved file (written into the
/// project's Audio Files folder), other files as they are.
pub fn convert(app: &App, files: Vec<PathBuf>) -> Vec<PathBuf> {
    let (sets, mut rest) = group(&files, &|c| crate::surround_ui::extension(app, c));
    if sets.is_empty() {
        return files;
    }
    let dir = crate::recording::audio_dir(app);
    let _ = std::fs::create_dir_all(&dir);
    for s in sets {
        let mut out = dir.join(format!("{}.wav", s.name));
        let mut n = 1;
        while out.exists() {
            n += 1;
            out = dir.join(format!("{} {n}.wav", s.name));
        }
        match interleave(&s, &out) {
            Ok(_) => rest.push(out),
            // (a set that can't be read stays as the separate files)
            Err(_) => rest.extend(s.parts.iter().map(|p| p.1.clone())),
        }
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mono(path: &Path, v: f32) {
        AudioFile::new(48000, 1, vec![v; 100]).write(path).unwrap();
    }

    #[test]
    fn split_files_are_assigned_by_suffix_and_interleaved() {
        let dir = std::env::temp_dir().join(format!("lg-split-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ext = |c: Ch| c.ext();
        // written out of order, with a stray file and a lone .L
        let mut files = Vec::new();
        for (c, v) in [(Ch::Lfe, 0.6f32), (Ch::Ls, 0.4), (Ch::C, 0.2), (Ch::R, 0.3), (Ch::Rs, 0.5), (Ch::L, 0.1)] {
            let p = dir.join(format!("Song{}.wav", c.ext()));
            mono(&p, v);
            files.push(p);
        }
        let other = dir.join("Other.wav");
        mono(&other, 0.9);
        files.push(other.clone());
        let lone = dir.join("Lonely.L.wav");
        mono(&lone, 0.9);
        files.push(lone.clone());
        let (sets, rest) = group(&files, &ext);
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].name, "Song");
        assert_eq!(sets[0].format(), Some(Format::S51));
        assert!(rest.contains(&other) && rest.contains(&lone));
        let out = dir.join("Song.wav");
        assert_eq!(interleave(&sets[0], &out).unwrap(), 100);
        let f = AudioFile::read(&out).unwrap();
        assert_eq!(f.channels, 6);
        // Logic's 5.1 order: L C R Ls Rs LFE
        let at = |c: usize| (f.at(10, c) * 10.0).round() / 10.0;
        assert_eq!((at(0), at(1), at(2), at(3), at(4), at(5)), (0.1, 0.2, 0.3, 0.4, 0.5, 0.6));
        // changed Bounce Extensions are read too
        let ext2 = |c: Ch| if c == Ch::L { "_Left".to_string() } else if c == Ch::R { "_Right".to_string() } else { c.ext() };
        let a = dir.join("Pair_Left.wav");
        let b = dir.join("Pair_Right.wav");
        mono(&a, 0.2);
        mono(&b, 0.4);
        let (sets, _) = group(&[b, a], &ext2);
        assert_eq!(sets[0].parts.iter().map(|p| p.0).collect::<Vec<_>>(), vec![Ch::L, Ch::R]);
        assert_eq!(sets[0].format(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
