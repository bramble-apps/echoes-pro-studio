//! Open Sound Control messages for OSC control surfaces (as Logic's Controller Assignments OSC
//! tab uses them: UDP over IPv4, a path and its arguments). Values go as normalized floats
//! 0.0–1.0 for parameters, non-normalized for global and control surface group parameters
//! (a fader bank 0.0, 1.0, 2.0 …); Touch/Release is 1.0 touched, 0.0 released; Label and
//! Value String messages carry text.

#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Float(f32),
    Int(i32),
    Str(String),
}

impl Arg {
    /// A number argument as a float.
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Arg::Float(f) => Some(*f),
            Arg::Int(i) => Some(*i as f32),
            Arg::Str(_) => None,
        }
    }
}

fn pad_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

/// An OSC message: the path, the type tag string and the arguments, each 4-byte aligned.
pub fn encode(path: &str, args: &[Arg]) -> Vec<u8> {
    let mut out = Vec::new();
    pad_str(&mut out, path);
    let tags: String = std::iter::once(',').chain(args.iter().map(|a| match a {
        Arg::Float(_) => 'f',
        Arg::Int(_) => 'i',
        Arg::Str(_) => 's',
    })).collect();
    pad_str(&mut out, &tags);
    for a in args {
        match a {
            Arg::Float(f) => out.extend_from_slice(&f.to_be_bytes()),
            Arg::Int(i) => out.extend_from_slice(&i.to_be_bytes()),
            Arg::Str(s) => pad_str(&mut out, s),
        }
    }
    out
}

fn read_str(b: &[u8], at: &mut usize) -> Option<String> {
    let rest = b.get(*at..)?;
    let end = rest.iter().position(|&c| c == 0)?;
    let s = String::from_utf8_lossy(&rest[..end]).into_owned();
    *at += (end + 4) & !3;
    Some(s)
}

/// Reads an OSC message (bundles: their first message).
pub fn decode(b: &[u8]) -> Option<(String, Vec<Arg>)> {
    if b.starts_with(b"#bundle\0") {
        // #bundle, time tag (8), then size-prefixed elements
        let size = u32::from_be_bytes(b.get(16..20)?.try_into().ok()?) as usize;
        return decode(b.get(20..20 + size)?);
    }
    let mut at = 0;
    let path = read_str(b, &mut at)?;
    if !path.starts_with('/') {
        return None;
    }
    let tags = if at < b.len() { read_str(b, &mut at)? } else { ",".into() };
    let mut args = Vec::new();
    for t in tags.chars().skip(1) {
        match t {
            'f' => {
                args.push(Arg::Float(f32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?)));
                at += 4;
            }
            'i' => {
                args.push(Arg::Int(i32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?)));
                at += 4;
            }
            's' => args.push(Arg::Str(read_str(b, &mut at)?)),
            'T' => args.push(Arg::Int(1)),
            'F' => args.push(Arg::Int(0)),
            _ => return None,
        }
    }
    Some((path, args))
}

/// The OSC value sent for a parameter: normalized (0–1) unless the parameter is global or a
/// control surface group one, which go non-normalized (`lo`..`hi`).
pub fn feedback_value(v01: f32, normalized: bool, lo: i32, hi: i32) -> f32 {
    if normalized {
        v01.clamp(0.0, 1.0)
    } else {
        (lo as f32 + v01 * (hi - lo) as f32).round()
    }
}

/// An incoming OSC value as an assignment value in `min`..`max` (normalized floats scaled).
pub fn to_value(x: f32, normalized: bool, min: i32, max: i32) -> i32 {
    if normalized {
        (min as f32 + x.clamp(0.0, 1.0) * (max - min) as f32).round() as i32
    } else {
        (x.round() as i32).clamp(min.min(max), max.max(min))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let m = encode("/track/1/volume", &[Arg::Float(0.5)]);
        assert_eq!(m.len() % 4, 0);
        assert_eq!(&m[..16], b"/track/1/volume\0");
        assert_eq!(decode(&m), Some(("/track/1/volume".into(), vec![Arg::Float(0.5)])));
        let t = encode("/label", &[Arg::Str("Volume".into()), Arg::Int(3)]);
        assert_eq!(decode(&t).unwrap().1, vec![Arg::Str("Volume".into()), Arg::Int(3)]);
        assert!(decode(b"nope\0\0\0\0").is_none());
    }

    #[test]
    fn values() {
        // a fader bank goes as 0.0, 1.0, 2.0 …; parameters as 0–1
        assert_eq!(feedback_value(0.5, false, 0, 4), 2.0);
        assert_eq!(feedback_value(1.5, true, 0, 4), 1.0);
        assert_eq!(to_value(1.0, true, 0, 127), 127);
        assert_eq!(to_value(3.0, false, 0, 9), 3);
    }
}
