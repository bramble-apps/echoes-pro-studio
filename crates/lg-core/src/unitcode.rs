//! A plug-in's Audio Unit code in its AuCU chunk: after the display name (a NUL-ended field at
//! 0x78 of the payload) come the manufacturer tag byte-reversed ("GAME" = Apple's "EMAG", Logic's
//! own; "MELC" = "CLEM", its sampled instruments), a u32 version and the u32 subtype (little-
//! endian: Logic's numbered plug-ins as their number, four-letter subtypes as their bytes).
//! Seen in every sample project's plug-ins (Channel EQ = EMAG 236, Drum Kit Designer = CLEM
//! 'ANML', Studio Piano = CLEM 'InWr' version 4).

/// One strip slot's plug-in as the project names it: where it is, its shown name and code.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnitInfo {
    pub channel: u32,
    pub slot: u32,
    pub name: String,
    pub code: Option<UnitCode>,
    /// The Sampler's own instrument (an EXS instrument inside its state), when it has one.
    pub exs: Option<std::sync::Arc<Vec<u8>>>,
    /// The EXS instrument a Sampler names without carrying it (GarageBand for iOS keeps only
    /// the library instrument's file name): "Upright Bass".
    pub exs_name: Option<String>,
    /// The patch the channel was set up from (its Track Settings ".patch" file name), when the
    /// project names one.
    pub patch: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitCode {
    /// As Apple writes it: "EMAG", "CLEM", "appl", or a third party's.
    pub mfr: String,
    pub subtype: u32,
    pub version: u32,
}

impl UnitCode {
    /// The subtype as four letters when it is one ("ANML"), else its number.
    pub fn subtype_text(&self) -> String {
        let b = self.subtype.to_be_bytes();
        if b.iter().all(|c| c.is_ascii_graphic() || *c == b' ') {
            String::from_utf8_lossy(&b).into_owned()
        } else {
            self.subtype.to_string()
        }
    }
}

/// The code after the display name, if the payload has one.
pub fn read_code(payload: &[u8]) -> Option<UnitCode> {
    let field = payload.get(0x78..)?;
    let len = field.iter().position(|b| *b == 0)?;
    let from = 0x78 + len;
    let to = (from + 0x20).min(payload.len().saturating_sub(12));
    (from..to).find_map(|i| {
        let tag = &payload[i..i + 4];
        let ok = payload[i - 1] == 0 && tag.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b' ') && tag.iter().any(|c| c.is_ascii_alphabetic());
        if !ok {
            return None;
        }
        let u = |o: usize| u32::from_le_bytes(payload[o..o + 4].try_into().unwrap());
        let mfr: String = tag.iter().rev().map(|c| *c as char).collect();
        Some(UnitCode { mfr, version: u(i + 4), subtype: u(i + 8) })
    })
}

/// The EXS instrument inside a Sampler's state ("TBOS" chunks), when there is one.
pub fn embedded_exs(payload: &[u8]) -> Option<Vec<u8>> {
    let at = payload.windows(4).position(|w| matches!(w, b"TBOS" | b"SOBT"))?;
    (at >= 16).then(|| payload[at - 16..].to_vec())
}

/// The printable text run ending at `end` (exclusive), from the last non-printable byte.
fn text_before(payload: &[u8], end: usize) -> &str {
    let start = payload[..end].iter().rposition(|b| !(b.is_ascii_graphic() || *b == b' ')).map_or(0, |i| i + 1);
    std::str::from_utf8(&payload[start..end]).unwrap_or("")
}

/// A file name ending in `ext` inside a state blob (the last path component, without `ext`).
fn named_file(payload: &[u8], ext: &[u8], cut: &[&str]) -> Option<String> {
    payload.windows(ext.len()).enumerate().filter(|(_, w)| *w == ext).find_map(|(i, _)| {
        let mut t = text_before(payload, i);
        t = t.rsplit('/').next().unwrap_or(t);
        for c in cut {
            if let Some(k) = t.rfind(c) {
                t = &t[k + c.len()..];
            }
        }
        let t = t.trim();
        (!t.is_empty()).then(|| t.to_string())
    })
}

/// The library EXS instrument a Sampler's state names ("…1MASUpright Bass.exs" in
/// GarageBand for iOS projects), when it doesn't carry the instrument itself.
pub fn referenced_exs(payload: &[u8]) -> Option<String> {
    named_file(payload, b".exs", &["1MAS"])
}

/// The ".patch" file a channel's settings name ("…/Keys/Warm Pad.patch").
pub fn patch_file(payload: &[u8]) -> Option<String> {
    named_file(payload, b".patch", &[])
}

/// The channel strip setting a channel was loaded from: the name at payload offset 16 of its
/// settings unit (GarageBand for iOS: "Warm Pad.cst", "Upright Bass.patch").
pub fn setting_name(payload: &[u8]) -> Option<String> {
    let field = payload.get(16..)?;
    let end = field.iter().position(|b| *b == 0)?;
    let t = std::str::from_utf8(&field[..end]).ok()?;
    let n = t.strip_suffix(".cst").or_else(|| t.strip_suffix(".patch"))?.trim();
    (!n.is_empty() && !n.contains('/')).then(|| n.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(name: &str, tag: &[u8; 4], version: u32, subtype: u32) -> Vec<u8> {
        let mut b = vec![0u8; 0x78];
        b.extend_from_slice(name.as_bytes());
        b.extend_from_slice(&[0, 0]);
        b.extend_from_slice(tag);
        b.extend_from_slice(&version.to_le_bytes());
        b.extend_from_slice(&subtype.to_le_bytes());
        b.extend_from_slice(&[0; 16]);
        b
    }

    #[test]
    fn reads_codes() {
        let c = read_code(&payload("Channel EQ", b"GAME", 0, 236)).unwrap();
        assert_eq!((c.mfr.as_str(), c.subtype, c.version), ("EMAG", 236, 0));
        let c = read_code(&payload("Piano", b"MELC", 4, u32::from_le_bytes(*b"rWnI"))).unwrap();
        assert_eq!((c.mfr.as_str(), c.subtype_text(), c.version), ("CLEM", "InWr".to_string(), 4));
        assert_eq!(c.subtype, 1231968114);
        assert_eq!(read_code(&vec![0u8; 0x100]), None);
    }

    #[test]
    fn reads_named_files() {
        let mut b = vec![0u8, 0x78, 0, 0x6b, 0];
        b.extend_from_slice(b"MELCPMAS1MASUpright Bass.exs");
        b.push(0);
        assert_eq!(referenced_exs(&b).as_deref(), Some("Upright Bass"));
        let mut b = vec![0x10u8, 0x5f, 0x10];
        b.extend_from_slice(b"Library/Track Settings/Keys/Warm Pad.patch");
        b.extend_from_slice(&[0, 1]);
        assert_eq!(patch_file(&b).as_deref(), Some("Warm Pad"));
        assert_eq!(patch_file(b"no file here"), None);
        let mut b = vec![0xb4u8, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0x35, 0x12, 0, 0, 0xfe, 0xff];
        b.extend_from_slice(b"Warm Pad.cst\0\0Pianos");
        assert_eq!(setting_name(&b).as_deref(), Some("Warm Pad"));
        assert_eq!(setting_name(&[0u8; 40]), None);
    }
}
