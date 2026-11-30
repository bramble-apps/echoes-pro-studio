//! Notes hidden by an advanced split (lg_core RegionExt.hidden) are saved in Studio's region
//! sidecar (regionparams.rs), so extending a border after reopening still brings them back.

use lg_core::events::Note;

pub const COMMANDS: &[&str] = &[];

pub fn extras_text(p: &lg_core::Project) -> String {
    let mut out = String::new();
    for (t, tr) in p.tracks.iter().enumerate() {
        for (r, rg) in tr.regions.iter().enumerate().filter(|(_, rg)| !rg.ext.hidden.is_empty()) {
            let v: Vec<String> = rg.ext.hidden.iter().map(|n| format!("{}:{}:{}:{}:{}", n.pos, n.pitch, n.velocity, n.len, n.channel)).collect();
            out += &format!("hid\t{t}\t{r}\t{}\t{}\n", rg.start, v.join(","));
        }
    }
    out
}

pub fn parse(l: &str) -> Option<(usize, usize, u32, Vec<Note>)> {
    let w: Vec<&str> = l.split('\t').collect();
    if w.first() != Some(&"hid") || w.len() < 5 {
        return None;
    }
    let notes = w[4]
        .split(',')
        .filter_map(|x| {
            let f: Vec<u32> = x.split(':').filter_map(|y| y.parse().ok()).collect();
            (f.len() == 5).then(|| Note { pos: f[0], pitch: f[1] as u8, velocity: f[2] as u8, len: f[3], channel: f[4] as u8, muted: false })
        })
        .collect();
    Some((w[1].parse().ok()?, w[2].parse().ok()?, w[3].parse().ok()?, notes))
}

pub fn apply_extras(p: &mut lg_core::Project, text: &str) -> bool {
    let mut any = false;
    for (t, r, start, notes) in text.lines().filter_map(parse) {
        if let Some(rg) = p.tracks.get_mut(t).and_then(|x| x.regions.get_mut(r)).filter(|x| x.start == start) {
            rg.ext.hidden = notes;
            any = true;
        }
    }
    any
}

#[cfg(test)]
mod tests {
    #[test]
    fn hidden_notes_round_trip() {
        let mut p = lg_core::Project::default();
        let mut tr = lg_core::Track::new("x", lg_core::TrackKind::Instrument);
        let mut rg = lg_core::Region { name: String::new(), start: 960, length: 960, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        rg.ext.hidden = vec![lg_core::events::Note { channel: 1, pitch: 62, velocity: 90, pos: 2000, len: 120, muted: false }];
        tr.regions.push(rg);
        p.tracks.push(tr);
        let text = super::extras_text(&p);
        let mut q = p.clone();
        q.tracks[0].regions[0].ext.hidden.clear();
        assert!(super::apply_extras(&mut q, &text));
        assert_eq!(q.tracks[0].regions[0].ext.hidden, p.tracks[0].regions[0].ext.hidden);
    }
}
