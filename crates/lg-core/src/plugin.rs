//! Plug-in settings: an AuCU chunk (a plug-in in a channel strip) and a .pst preset file share
//! one parameter block — "GAMETSPP" (little-endian, newer) or "EMAGPPST" (big-endian, older),
//! a u32 size, two u32 header fields, then one float per parameter, in the plug-in's own order.
//! AuCU also holds the preset name ("#default.pst"), the plug-in's display name ("Channel EQ")
//! and its maker tag ("GAME" = Logic's own).

#[derive(Clone, Debug, PartialEq)]
pub struct Plugin {
    pub name: String,
    pub preset: String,
    pub params: Vec<f32>,
    /// The channel strip it's on (AuCU header u32 @12 >> 16) and its slot there (@16 >> 16: 2 the
    /// instrument, 3 on the Audio FX in order).
    pub channel: u32,
    pub slot: u32,
    /// Bypassed in the Mixer (the slot's power button).
    pub bypass: bool,
    /// The plug-in format it is inserted as (lg_fx::plugfmt::encode; 0: the strip's default),
    /// chosen in the plug-in menu's format submenu.
    pub format: u32,
    /// The AuCU payload as read, for the plug-ins whose settings aren't a GAMETSPP float block
    /// (STATE_UNITS: Sampler, Quick Sampler, Drum Kit Designer, Sample Alchemy, Alchemy; their
    /// stand-in reads it through lg-synth logic_state). A save writes it back when it changed.
    pub state: Option<std::sync::Arc<Vec<u8>>>,
}

/// The plug-ins whose settings are kept as their whole saved state (Plugin::state).
pub const STATE_UNITS: &[&str] = &["Sampler", "Quick Sampler", "Drum Kit Designer", "Sample Alchemy", "Alchemy"];

/// The slot's power button is off (N10: an AuCU's payload byte 0x70 goes 0 -> 1).
pub fn bypassed(payload: &[u8]) -> bool {
    payload.get(0x70) == Some(&1)
}

/// The insert-slot table of a strip's AuCO (chunk offsets, header included): a u32 per slot
/// from 0xA8, 1 while the slot holds a plug-in (N08: removing the Channel EQ in slot 3 clears
/// @0xB4).
pub fn slot_flag_at(slot: u32) -> usize {
    0xA8 + 4 * slot as usize
}

/// Each AuCU's slot as Studio numbers them (by chunk start): the slots of the strip (AuCO)
/// before it laid out as Logic 12 / GarageBand do (the strip's first plug-in slot @0x40 = 2, its
/// insert slot count @0x42; the instrument in 2, effects from 3, the channel strip setting
/// and data units from 2 + count + 3). Logic 13's own projects and its conversions of
/// GarageBand start a slot later (@0x40 = 3: an instrument strip's instrument in 3, effects
/// from 4; other strips' effects from 3): an instrument strip's units are read one lower,
/// every strip's setting and data units from 16 as GarageBand's.
pub fn studio_slots<'a, 'b: 'a>(chunks: impl IntoIterator<Item = &'a crate::chunks::Chunk<'b>>) -> std::collections::HashMap<usize, u32> {
    let mut out = std::collections::HashMap::new();
    let mut layout: Option<(u32, u32, bool)> = None;
    for c in chunks {
        if c.is("AuCO") {
            layout = (c.raw.len() > 0x42 && (2..=4).contains(&c.raw[0x40])).then(|| (u32::from(c.raw[0x40]), u32::from(c.raw[0x42]), c.raw[0x28] == 0x43));
        } else if c.is("AuCU") {
            let raw = c.u32_at(16).unwrap_or(0) >> 16;
            let slot = match layout {
                Some((first, count, _)) if raw >= first + count + 3 => raw - (first + count + 3) + 16,
                // (an instrument strip's instrument in its first slot, effects after it; any
                // other strip's effects from slot 3 in either layout)
                Some((first, _, true)) if raw >= first => raw - (first - 2),
                _ => raw,
            };
            out.insert(c.start, slot);
        } else if !c.is("AuCn") {
            layout = None;
        }
    }
    out
}

/// The channel strip each older channel object (Envi version 5: GarageBand for iOS 2.0 / 2.2,
/// before the strip's UUID was in it) plays through: the u16 after its name (padded to an
/// even length) is the strip's AuCO header channel + 1. By channel object: (strip channel,
/// strip kind byte @0x28), audio (0x40) and instrument (0x43) strips only.
pub fn old_strip_links(live: &[&crate::chunks::Chunk]) -> std::collections::HashMap<u32, (u32, u8)> {
    let strips: std::collections::HashMap<u32, u8> = live.iter().filter(|c| c.is("AuCO") && c.raw.len() > 0xC0 && matches!(c.raw[0x28], 0x40 | 0x43)).map(|c| (c.u32_at(12).unwrap_or(0) >> 16, c.raw[0x28])).collect();
    let mut out = std::collections::HashMap::new();
    for c in live.iter().filter(|c| c.is("Envi") && c.version < 12 && c.payload.len() > 162) {
        let n = u16::from_le_bytes([c.payload[158], c.payload[159]]) as usize;
        let o = 160 + n + (n & 1);
        let Some(b) = c.payload.get(o..o + 2) else { continue };
        let link = u32::from(u16::from_le_bytes([b[0], b[1]]));
        if let Some(&kind) = link.checked_sub(1).and_then(|ch| strips.get(&ch)) {
            out.insert(c.id >> 16, (link - 1, kind));
        }
    }
    out
}

/// The strip's slot offset Studio's numbering hides (its @0x40 − 2; 0 for Logic 12's layout).
pub fn slot_offset(strip_raw: &[u8]) -> u32 {
    strip_raw.get(0x40).map_or(0, |&b| u32::from(b).saturating_sub(2))
}

/// Logic's default Compressor unit (N09's AuCU payload), for a slot set to Compressor.
pub fn default_unit(name: &str) -> Option<&'static [u8]> {
    match name {
        "Compressor" => {
            let t = crate::tpl!("plugins/compressor-default.bin");
            if !t.is_empty() {
                return Some(t);
            }
            static OWN: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
            Some(OWN.get_or_init(|| crate::genproj::compressor_unit(0xC0A9_2E55)).as_slice())
        }
        _ => None,
    }
}

fn printable_runs(b: &[u8], min: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut s = None;
    for (i, &c) in b.iter().enumerate() {
        let ok = (0x20..0x7f).contains(&c);
        match (ok, s) {
            (true, None) => s = Some(i),
            (false, Some(a)) => {
                if i - a >= min {
                    out.push(String::from_utf8_lossy(&b[a..i]).into_owned());
                }
                s = None;
            }
            _ => {}
        }
    }
    out
}

/// The float parameters after a GAMETSPP / EMAGPPST tag (`count` given, or up to the block's size).
/// A project's plug-in floats (AuCU): "GAMETSPP", a u32 block id, a zero word, then the
/// parameters from 16 bytes after the tag (index = the parameter's id, as lg-fx and the
/// research maps number them).
pub fn params_after(b: &[u8], count: Option<usize>) -> Option<Vec<f32>> {
    params_at(b, count, 16)
}

/// A preset file's (.pst): the parameters 20 bytes after the tag (size and two zero words).
pub fn pst_params(b: &[u8], count: Option<usize>) -> Option<Vec<f32>> {
    params_at(b, count, 20)
}

fn params_at(b: &[u8], count: Option<usize>, offset: usize) -> Option<Vec<f32>> {
    let (at, big) = if let Some(i) = find(b, b"GAMETSPP") {
        (i, false)
    } else {
        (find(b, b"EMAGPPST")?, true)
    };
    let rd = |o: usize| -> Option<u32> {
        let x: [u8; 4] = b.get(o..o + 4)?.try_into().ok()?;
        Some(if big { u32::from_be_bytes(x) } else { u32::from_le_bytes(x) })
    };
    let start = at + offset;
    // (a preset gives its size at +8; in a project that word is the plug-in's code, and the
    // floats run on to the end of the chunk)
    // (a project's block: its size @tag−12 and its float count @tag−4: N73's Channel EQ 0xF0 / 52,
    // N74's Compressor 0x94 / 31)
    let own = if offset == 16 && at >= 12 { rd(at - 12).zip(rd(at - 4)).map(|(s, n)| (s as usize, n as usize)) } else { None }.filter(|&(size, n)| n > 0 && 24 + 4 * n <= size && size <= 32 + 4 * n).map(|x| x.1);
    let n = count.or(own).unwrap_or(if offset == 20 { (rd(at + 8)? as usize).saturating_sub(8) / 4 } else { (b.len().saturating_sub(start) / 4).min(1024) });
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let Some(v) = rd(start + 4 * k) else { break };
        out.push(f32::from_bits(v));
    }
    Some(out)
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

/// A plug-in from an AuCU chunk's payload: its display name (a NUL-ended field at 0x78, Logic's
/// short form, e.g. "Space D"), its preset and, when it has one, its parameter block (Logic's own
/// plug-ins; instruments such as Drum Kit Designer keep their state another way). None for units
/// that aren't plug-ins.
pub fn read_unit(payload: &[u8]) -> Option<Plugin> {
    let field = payload.get(0x78..0x98).map(|f| f.split(|b| *b == 0).next().unwrap_or(&[]))?;
    if field.len() < 2 || !field.iter().all(|b| (0x20..0x7f).contains(b)) {
        return None;
    }
    // (not a name: mostly a run of consecutive byte values, as some GarageBand for iOS units
    // hold there)
    let steps = field.windows(2).filter(|w| w[1] == w[0].wrapping_add(1)).count();
    let rising = field.windows(2).filter(|w| w[1] > w[0]).count();
    if field.len() >= 12 && (steps * 5 >= (field.len() - 1) * 3 || rising * 5 >= (field.len() - 1) * 4) {
        return None;
    }
    let name = String::from_utf8_lossy(field).into_owned();
    let at = find(payload, b"GAMETSPP").or_else(|| find(payload, b"EMAGPPST"));
    let params = params_after(payload, None).unwrap_or_default();
    let runs = printable_runs(&payload[..at.unwrap_or(payload.len().min(0x78))], 3);
    let preset = runs.iter().find(|r| r.ends_with(".pst")).map(|r| r.rfind('#').map_or(r.as_str(), |i| &r[i..]).to_string()).unwrap_or_default();
    let state = STATE_UNITS.contains(&name.as_str()).then(|| std::sync::Arc::new(payload.to_vec()));
    Some(Plugin { name, preset, params, channel: 0, slot: 0, bypass: false, format: 0, state })
}

/// A .pst preset file: u32 file size, u32 1, u32 parameter count, then the parameter block.
pub fn read_pst(bytes: &[u8]) -> Option<Vec<f32>> {
    let count = u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?) as usize;
    let count = if count > 0 && count < 10_000 { Some(count) } else { None };
    pst_params(bytes, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_of_byte_values_is_not_a_name() {
        let mut b = vec![0u8; 0x98];
        b[0x78..0x98].copy_from_slice(b"-./012345YZ[\\]^_`abcdefghijklmno");
        assert!(read_unit(&b).is_none());
        b[0x78..0x98].copy_from_slice(b"-./01237?KLMNOUVX\\]abfghijkSU$nu");
        assert!(read_unit(&b).is_none());
        b[0x78..0x98].fill(0);
        b[0x78..0x82].copy_from_slice(b"Channel EQ");
        assert_eq!(read_unit(&b).unwrap().name, "Channel EQ");
    }

    #[test]
    fn reads_a_parameter_block() {
        let mut b = vec![0u8; 0x98];
        b[0x0C..0x18].copy_from_slice(b"#default.pst");
        b[0x78..0x82].copy_from_slice(b"Channel EQ");
        b.extend_from_slice(b"GAMETSPP");
        b.extend_from_slice(&236u32.to_le_bytes());
        b.extend_from_slice(&[0; 4]);
        for v in [20.0f32, 2.0, 0.71] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        let p = read_unit(&b).unwrap();
        assert_eq!(p.name, "Channel EQ");
        assert_eq!(p.preset, "#default.pst");
        assert_eq!(p.params, vec![20.0, 2.0, 0.71]);
    }
}
