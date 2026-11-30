//! Throwaway: the round-trip MANIFEST.tsv columns as lg-core reads each sample project, with a
//! match column. `echoes_read <MANIFEST.tsv> <samples dir> <out.tsv>`
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let manifest = std::fs::read_to_string(&a[1]).unwrap();
    let dir = Path::new(&a[2]);
    let mut lines = manifest.lines();
    let head: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let mut out = format!("{}\topened\tactive alternative (what Studio opens)\tmatch\tmismatches (column: manifest / echoes; read from alternative 000, as the manifest)\n", head.join("\t"));
    let (mut ok, mut n) = (0, 0);
    for l in lines.filter(|l| !l.trim().is_empty()) {
        n += 1;
        let want: Vec<&str> = l.split('\t').collect();
        let pkg = dir.join(want[0]);
        let mut got: Vec<String> = vec![want[0].to_string()];
        // (the manifest describes alternative 000; Studio opens the active one, named here)
        let alt0 = pkg.join("Alternatives/000");
        let pd = std::fs::read(alt0.join("ProjectData")).unwrap_or_default();
        let opened = lg_core::project::open_alternative(&pkg, &alt0, &pd);
        let active = lg_core::package::active(&pkg).map(|a| format!("{:03} {}", a.key, a.name)).unwrap_or_default();
        let ch = lg_core::chunks::walk(&pd).unwrap_or_default();
        let count = |t: &str| ch.iter().filter(|c| c.is(t)).count().to_string();
        let p = opened.as_ref().ok();
        let (key, gender) = p.map(|p| p.key.split_once(' ').map(|(k, g)| (k.to_string(), g.to_string())).unwrap_or((p.key.clone(), String::new()))).unwrap_or_default();
        let used = lg_core::package::used_audio(&pkg).len();
        let unused = lg_core::package::unused_audio(&pkg, &[]).len();
        for col in &head[1..] {
            let v = match *col {
                "alternatives" => lg_core::package::list(&pkg).len().to_string(),
                "BeatsPerMinute" => p.map(|p| format!("{:.1}", p.tempo)).unwrap_or_default(),
                "SongKey" => key.clone(),
                "SongGenderKey" => gender.clone(),
                "SongSignatureNumerator" => p.map(|p| p.signature.0.to_string()).unwrap_or_default(),
                "SongSignatureDenominator" => p.map(|p| p.signature.1.to_string()).unwrap_or_default(),
                "NumberOfTracks" => p.map(|p| p.tracks.len().to_string()).unwrap_or_default(),
                "SampleRate" => p.map(|p| p.sample_rate.to_string()).unwrap_or_default(),
                "Version" => "-".into(),
                "audio_files" => format!("({used} used)"),
                "sampler_files" => format!("({unused} unused)"),
                "pd_bytes" => pd.len().to_string(),
                "pd_version" => pd.get(4..6).map(|b| format!("{:#x}", u16::from_le_bytes([b[0], b[1]]))).unwrap_or_default(),
                c if c.starts_with("n_") => count(&c[2..]),
                _ => "?".into(),
            };
            got.push(v);
        }
        let mism: Vec<String> = head.iter().enumerate().skip(1).filter(|(i, c)| !matches!(**c, "Version" | "audio_files" | "sampler_files") && want.get(*i).copied() != Some(got[*i].as_str())).map(|(i, c)| format!("{c}: {} / {}", want.get(i).unwrap_or(&""), got[i])).collect();
        if mism.is_empty() && opened.is_ok() {
            ok += 1;
        }
        let o = match &opened {
            Ok(_) => "yes".to_string(),
            Err(e) => format!("no ({e:?})"),
        };
        out += &format!("{}\t{}\t{}\t{}\t{}\n", got.join("\t"), o, active, if mism.is_empty() { "match" } else { "mismatch" }, mism.join("; "));
    }
    std::fs::write(&a[3], out).unwrap();
    println!("{ok}/{n} match");
}
