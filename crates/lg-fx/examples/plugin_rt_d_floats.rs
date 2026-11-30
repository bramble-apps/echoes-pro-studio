//! plugin_rt_d_floats <maps.tsv> <out-dir>: the float blocks Studio writes for the round-trip
//! packages of mapping group D (lg-core's plugin_rt_d example builds the .logicx files from them).
//!
//! For each plug-in in the maps (the Mac's verified parameter maps, every float of the block as
//! Logic saved it, tied rows with the value one nudge in Logic gave): Logic's default block is
//! loaded into Studio's stand-in, every tied parameter is set to its nudged value through the
//! stand-in (Plugin::set, as an edit in the plug-in window), and the block is written back as a
//! save does (the stand-in's values over Logic's floats, the rest untouched). Tied floats the
//! stand-in leaves to Logic, and plug-ins without a stand-in, get the nudged float directly.
//!
//! Writes <out-dir>/floats.tsv (plug-in, real float count, the floats as hex bits) and
//! <out-dir>/expected.tsv (plug-in, float, parameter, the value, what Logic should show).

use std::fmt::Write as _;

struct Row {
    idx: i64,
    kind: String,
    param: String,
    start: Option<f32>,
    nudge: Option<f32>,
    display: String,
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (maps, out) = (std::fs::read_to_string(&a[1]).expect("maps.tsv"), std::path::PathBuf::from(&a[2]));
    std::fs::create_dir_all(&out).unwrap();
    let mut plugs: Vec<(String, usize, Vec<Row>)> = Vec::new();
    for l in maps.lines().skip(1) {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() < 7 {
            continue;
        }
        let idx: i64 = c[1].parse().unwrap();
        if idx == -1 {
            if c[2] == "block" {
                plugs.push((c[0].to_string(), c[4].parse().unwrap_or(0), Vec::new()));
            }
            continue;
        }
        let f = |s: &str| s.parse::<f32>().ok();
        if let Some(p) = plugs.last_mut().filter(|p| p.0 == c[0]) {
            p.2.push(Row { idx, kind: c[2].into(), param: c[3].into(), start: f(c[4]), nudge: f(c[5]), display: c[6].split('|').next().unwrap_or("").into() });
        }
    }
    let (mut floats, mut expected) = (String::new(), String::from("plugin\tfloat\tparameter\tvalue\tLogic shows\tvia\n"));
    for (name, block, rows) in &plugs {
        // (the block's last five words are the unit's UUID and a zero, not parameters)
        let real = block.saturating_sub(5);
        let mut base = vec![0f32; real];
        for r in rows.iter().filter(|r| r.idx >= 0 && (r.idx as usize) < real) {
            if let Some(s) = r.start {
                base[r.idx as usize] = s;
            }
        }
        let tiedk = |r: &Row| matches!(r.kind.as_str(), "slider" | "toggle" | "pop-up");
        let tied: Vec<&Row> = rows.iter().filter(|r| tiedk(r) && r.idx >= 0 && (r.idx as usize) < real && rows.iter().filter(|o| tiedk(o) && o.idx == r.idx).count() == 1 && r.nudge.is_some()).collect();
        let mut fx = lg_fx::by_logic_name(name, 48000.0);
        let mut block_out = base.clone();
        if let Some(fx) = fx.as_mut() {
            fx.load_floats(&base);
        }
        let mut via = Vec::new();
        for r in &tied {
            let v = r.nudge.unwrap();
            match fx.as_mut().filter(|f| f.params().iter().any(|p| p.id as i64 == r.idx)) {
                Some(f) => {
                    f.set(r.idx as u32, v);
                    via.push("Studio");
                }
                None => {
                    block_out[r.idx as usize] = v;
                    via.push("kept");
                }
            }
        }
        if let Some(f) = fx.as_ref() {
            for p in f.params() {
                if let Some(x) = block_out.get_mut(p.id as usize) {
                    *x = f.get(p.id);
                }
            }
        }
        let _ = writeln!(floats, "{name}\t{real}\t{}", block_out.iter().map(|v| format!("{:08x}", v.to_bits())).collect::<Vec<_>>().join(" "));
        for (r, how) in tied.iter().zip(&via) {
            let got = block_out[r.idx as usize];
            let shows = if r.display.is_empty() { if got >= 0.5 { "on".to_string() } else { "off".to_string() } } else { r.display.clone() };
            let _ = writeln!(expected, "{name}\t{}\t{}\t{got}\t{shows}\t{how}", r.idx, r.param);
        }
    }
    std::fs::write(out.join("floats.tsv"), floats).unwrap();
    std::fs::write(out.join("expected.tsv"), expected).unwrap();
    eprintln!("{} plug-ins", plugs.len());
}
