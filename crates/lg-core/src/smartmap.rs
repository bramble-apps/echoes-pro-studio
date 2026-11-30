//! Smart Controls mappings of an instrument channel strip (Smart Controls inspector ▸ the
//! mapping pop-up), decoded from N4x-baseline-E04-resaved -> N67 ('Stereo', Smart Knob 7, from
//! Vintage Electric Piano > Stereo to Automation > Volume):
//!
//! - Two AuCU units of the strip's channel hold Apple NSKeyedArchiver plists (payload u32 @16 the
//!   plist's size, the plist from @20, a 16-byte UUID after it):
//!   - the mapping archive: $top "dictionary" = an NSMutableDictionary from the knob's index
//!     (0 = Smart Knob 1) to an array of mappings; a plug-in parameter is an
//!     MAPlugInParameterMapping (keys slot, isMIDIPlugIn, parameterIndex_1, kSavedValue…), a
//!     channel strip parameter an MABaseplateParameterMapping: the same keys less slot and
//!     isMIDIPlugIn, with isSendMuteMapping false; Volume has parameterIndex_1 7 (in N67 the
//!     same 7 as Stereo's: the index is kept) and its saved value the fader's position / 127
//!     (0 dB: 90/127, float and double);
//!   - the label archive: kLgControlLabelLookupKey maps a control's identity (WsPluginIdentity
//!     "Smart Knob n") to its label dictionary; a re-mapped control gets an empty one (its
//!     label follows the new target: "Volume").
//!   Objects are written in Logic's encoding order: a new class object right after the mapping
//!   that first uses it; a new key's identity and text after the dictionary's last key's, its
//!   value after the last value's; every later reference renumbered.
//! - The strip's AuCO @0x74 |= 4 (N67; the meaning of the bit isn't known).
//!
//! A re-map of a mapped knob to any target is written (`remap`): the mapping object keeps its
//! keys and values, its class, slot, parameterIndex_1 (integer objects are shared: an index the
//! archive hasn't got is a new integer object after the mapping, before a new class) and keys
//! follow the target. Only plug-in parameter -> Volume is checked against Logic (N67); every
//! other target is UNTESTED (see `SmartTarget`). New mappings on unmapped knobs, removed
//! mappings, several mappings on one knob and Bypass targets are left out.

use crate::chunks::Chunk;
use crate::writeback::{before_of, current, Edits};
use crate::Project;
use plist::{Dictionary, Uid, Value};

/// A Smart Control's target.
#[derive(Clone, Debug, PartialEq)]
pub enum SmartTarget {
    /// A plug-in parameter (MAPlugInParameterMapping): `slot` 0 the instrument, n the n-th Audio
    /// FX (the plug-in's AuCU slot - 2: every sample's mappings with slot >= 1 have that unit),
    /// `param` Logic's parameter index. Read from every sample; written UNTESTED (only the
    /// re-map away from it is checked, N67).
    PlugIn { slot: u64, param: u64 },
    /// The channel strip's Volume (MABaseplateParameterMapping, parameterIndex_1 7: N67).
    Volume,
    /// Another channel strip parameter (MABaseplateParameterMapping, its index). UNTESTED: no
    /// sample has one but Volume; `PAN` and `send` are guesses (Logic's channel strip numbers
    /// its parameters as MIDI controllers: Volume 7, so Pan 10).
    Channel(u64),
    /// A plug-in's bypass (MABypassParameterMapping: slot, parameterIndex_1 as in the samples).
    /// Read only.
    Bypass { slot: u64, param: u64 },
}

/// The channel strip's Pan as a baseplate parameter (UNTESTED guess: MIDI controller 10).
pub const PAN: u64 = 10;

/// Send `k`'s level as a baseplate parameter (UNTESTED guess: Logic's channel strip sends follow
/// its MIDI controller list, Send 1 = 28).
pub fn send(k: u64) -> u64 {
    28 + k
}

const PLUGIN_CLASSES: &[&str] = &["MAPlugInParameterMapping", "MAAbstractChannelParameterMapping", "MAParameterMapping", "MAMapping", "NSObject"];
const BASEPLATE_CLASSES: &[&str] = &["MABaseplateParameterMapping", "MAAbstractChannelParameterMapping", "MAParameterMapping", "MAMapping", "NSObject"];

fn archive(pl: &[u8]) -> Option<Value> {
    let n = u32::from_le_bytes(pl.get(16..20)?.try_into().ok()?) as usize;
    let b = pl.get(20..20 + n)?;
    if !b.starts_with(b"bplist00") {
        return None;
    }
    Value::from_reader(std::io::Cursor::new(b)).ok()
}

fn with_archive(pl: &[u8], v: &Value) -> Option<Vec<u8>> {
    let n = u32::from_le_bytes(pl.get(16..20)?.try_into().ok()?) as usize;
    let mut b = Vec::new();
    v.to_writer_binary(&mut b).ok()?;
    let mut out = pl[..16].to_vec();
    out.extend((b.len() as u32).to_le_bytes());
    out.extend(b);
    out.extend_from_slice(pl.get(20 + n..)?);
    Some(out)
}

fn objects(v: &Value) -> Option<&Vec<Value>> {
    v.as_dictionary()?.get("$objects")?.as_array()
}

fn uid(v: Option<&Value>) -> Option<usize> {
    v?.as_uid().map(|u| u.get() as usize)
}

fn class_name(objs: &[Value], o: &Dictionary) -> Option<String> {
    objs.get(uid(o.get("$class"))?)?.as_dictionary()?.get("$classname")?.as_string().map(str::to_string)
}

/// The NS.keys / NS.objects of a dictionary object.
fn ns_pairs(objs: &[Value], i: usize) -> Option<Vec<(usize, usize)>> {
    let d = objs.get(i)?.as_dictionary()?;
    let k = d.get("NS.keys")?.as_array()?;
    let o = d.get("NS.objects")?.as_array()?;
    Some(k.iter().zip(o).filter_map(|(a, b)| Some((uid(Some(a))?, uid(Some(b))?))).collect())
}

/// The mapping archive's knobs: (knob index, the first mapping's object index).
fn knob_mappings(v: &Value) -> Option<Vec<(u64, usize)>> {
    let objs = objects(v)?;
    let top = uid(v.as_dictionary()?.get("$top")?.as_dictionary()?.get("dictionary"))?;
    let mut out = Vec::new();
    for (k, o) in ns_pairs(objs, top)? {
        let knob = objs.get(k)?.as_unsigned_integer()?;
        let arr = objs.get(o)?.as_dictionary()?.get("NS.objects")?.as_array()?;
        if let Some(m) = uid(arr.first()) {
            out.push((knob, m));
        }
    }
    out.sort_unstable();
    Some(out)
}

fn target_of(objs: &[Value], m: usize) -> Option<SmartTarget> {
    let d = objs.get(m)?.as_dictionary()?;
    let p = objs.get(uid(d.get("parameterIndex_1"))?)?.as_unsigned_integer()?;
    let slot = || objs.get(uid(d.get("slot"))?)?.as_unsigned_integer();
    Some(match class_name(objs, d)?.as_str() {
        "MAPlugInParameterMapping" => SmartTarget::PlugIn { slot: slot()?, param: p },
        "MABypassParameterMapping" => SmartTarget::Bypass { slot: slot()?, param: p },
        "MABaseplateParameterMapping" if p == 7 => SmartTarget::Volume,
        "MABaseplateParameterMapping" => SmartTarget::Channel(p),
        _ => return None,
    })
}

/// The Smart Controls of a channel: (knob index, target), from its mapping unit's payload.
pub fn read_unit(pl: &[u8]) -> Option<Vec<(u64, SmartTarget)>> {
    let v = archive(pl)?;
    let objs = objects(&v)?;
    knob_mappings(&v)?.into_iter().map(|(k, m)| Some((k, target_of(objs, m)?))).collect()
}

fn is_label_unit(pl: &[u8]) -> bool {
    archive(pl).is_some_and(|v| objects(&v).is_some_and(|o| o.iter().any(|x| x.as_string() == Some("kLgControlLabelLookupKey"))))
}

/// Every UID >= `at` in `v` moved `by` on.
fn shift(v: &mut Value, at: usize, by: usize) {
    match v {
        Value::Uid(u) if u.get() as usize >= at => *u = Uid::new(u.get() + by as u64),
        Value::Array(a) => a.iter_mut().for_each(|x| shift(x, at, by)),
        Value::Dictionary(d) => d.values_mut().for_each(|x| shift(x, at, by)),
        _ => {}
    }
}

/// `new` objects put into the archive at `at`, every reference renumbered.
fn insert(v: &mut Value, at: usize, new: Vec<Value>) {
    let n = new.len();
    shift(v, at, n);
    let objs = v.as_dictionary_mut().unwrap().get_mut("$objects").unwrap().as_array_mut().unwrap();
    for (k, o) in new.into_iter().enumerate() {
        objs.insert(at + k, o);
    }
}

/// The highest object index reachable from object `i` (its encoded subtree's end).
fn subtree_end(objs: &[Value], i: usize) -> usize {
    fn walk(objs: &[Value], v: &Value, seen: &mut std::collections::HashSet<usize>, max: &mut usize) {
        match v {
            Value::Uid(u) => {
                let k = u.get() as usize;
                if seen.insert(k) {
                    *max = (*max).max(k);
                    if let Some(o) = objs.get(k) {
                        walk(objs, o, seen, max);
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(objs, x, seen, max)),
            Value::Dictionary(d) => d.values().for_each(|x| walk(objs, x, seen, max)),
            _ => {}
        }
    }
    let mut max = i;
    let mut seen = std::collections::HashSet::from([i]);
    if let Some(o) = objs.get(i) {
        walk(objs, o, &mut seen, &mut max);
    }
    max
}

/// The archive's integer object `n` (shared, as NSKeyedArchiver uniques them).
fn integer_at(objs: &[Value], n: u64) -> Option<usize> {
    objs.iter().position(|o| matches!(o, Value::Integer(_)) && o.as_unsigned_integer() == Some(n))
}

fn class_at(objs: &[Value], name: &str) -> Option<usize> {
    objs.iter().position(|o| o.as_dictionary().and_then(|d| d.get("$classname")).and_then(Value::as_string) == Some(name))
}

/// The mapping archive with knob `knob` (its first mapping) re-mapped to `target`; `saved`: the
/// new saved value (0..1; None: the mapping's kept). None: not a target Studio writes (Bypass) or
/// the knob isn't mapped.
pub fn remap(v: &Value, knob: u64, target: &SmartTarget, saved: Option<f64>) -> Option<Value> {
    let (class, classes, param, slot) = match *target {
        SmartTarget::Volume => ("MABaseplateParameterMapping", BASEPLATE_CLASSES, 7, None),
        SmartTarget::Channel(p) => ("MABaseplateParameterMapping", BASEPLATE_CLASSES, p, None),
        SmartTarget::PlugIn { slot, param } => ("MAPlugInParameterMapping", PLUGIN_CLASSES, param, Some(slot)),
        SmartTarget::Bypass { .. } => return None,
    };
    let mut v = v.clone();
    let (_, m) = knob_mappings(&v)?.into_iter().find(|x| x.0 == knob)?;
    // objects the archive hasn't got, encoded where this mapping first uses them: right after it
    // (N67: the class; the integers' place before it is UNTESTED)
    let objs = objects(&v)?;
    let mut new = Vec::new();
    for n in slot.into_iter().chain([param]) {
        if integer_at(objs, n).is_none() && !new.contains(&Value::Integer(n.into())) {
            new.push(Value::Integer(n.into()));
        }
    }
    if class_at(objs, class).is_none() {
        new.push(Value::Dictionary(Dictionary::from_iter([
            ("$classname".to_string(), Value::String(class.into())),
            ("$classes".to_string(), Value::Array(classes.iter().map(|s| Value::String(s.to_string())).collect())),
        ])));
    }
    if !new.is_empty() {
        insert(&mut v, m + 1, new);
    }
    let objs = objects(&v)?;
    let (class_i, param_i) = (class_at(objs, class)?, integer_at(objs, param)?);
    let slot_i = match slot {
        Some(s) => Some(integer_at(objs, s)?),
        None => None,
    };
    let mut d = objs.get(m)?.as_dictionary()?.clone();
    match slot_i {
        Some(si) => {
            d.remove("isSendMuteMapping");
            d.insert("slot".into(), Value::Uid(Uid::new(si as u64)));
            d.insert("isMIDIPlugIn".into(), Value::Boolean(false));
        }
        None => {
            d.remove("slot");
            d.remove("isMIDIPlugIn");
            d.insert("isSendMuteMapping".into(), Value::Boolean(false));
        }
    }
    d.insert("parameterIndex_1".into(), Value::Uid(Uid::new(param_i as u64)));
    if let Some(pos) = saved {
        d.insert("kSavedValueFloatKey".into(), Value::Real(pos as f32 as f64));
        d.insert("kSavedValueDoubleKey".into(), Value::Real(pos));
    }
    d.insert("$class".into(), Value::Uid(Uid::new(class_i as u64)));
    v.as_dictionary_mut()?.get_mut("$objects")?.as_array_mut()?[m] = Value::Dictionary(d);
    Some(v)
}

/// The label archive with Smart Knob `knob + 1`'s label reset (an empty dictionary).
fn reset_label(v: &Value, knob: u64) -> Option<Value> {
    let mut v = v.clone();
    let name = format!("Smart Knob {}", knob + 1);
    let objs = objects(&v)?.clone();
    let top = v.as_dictionary()?.get("$top")?.as_dictionary()?.get("dictionary").and_then(|x| x.as_uid()).map(|u| u.get() as usize)?;
    let pairs = ns_pairs(&objs, top)?;
    let (_, lookup) = *pairs.iter().find(|(k, _)| objs.get(*k).and_then(Value::as_string) == Some("kLgControlLabelLookupKey"))?;
    let entries = ns_pairs(&objs, lookup)?;
    let ident = |k: usize| objs.get(k)?.as_dictionary().and_then(|d| objs.get(uid(d.get("uuidString"))?)?.as_string().map(str::to_string));
    if entries.iter().any(|(k, _)| ident(*k).as_deref() == Some(name.as_str())) {
        // (already there: its label emptied)
        let (_, val) = *entries.iter().find(|(k, _)| ident(*k).as_deref() == Some(name.as_str()))?;
        let dict_class = uid(objs.get(lookup)?.as_dictionary()?.get("$class"))?;
        v.as_dictionary_mut()?.get_mut("$objects")?.as_array_mut()?[val] = empty_dict(dict_class);
        return Some(v);
    }
    let first_key = entries.first()?.0;
    let ident_class = uid(objs.get(first_key)?.as_dictionary()?.get("$class"))?;
    let dict_class = uid(objs.get(lookup)?.as_dictionary()?.get("$class"))?;
    // the identity and its text after the last key's subtree
    let key_at = entries.iter().map(|(k, _)| subtree_end(&objs, *k)).max()? + 1;
    let identity = Value::Dictionary(Dictionary::from_iter([("uuidString".to_string(), Value::Uid(Uid::new(key_at as u64 + 1))), ("autogenerated".to_string(), Value::Boolean(false)), ("$class".to_string(), Value::Uid(Uid::new(ident_class as u64)))]));
    let val_end = entries.iter().map(|(_, o)| subtree_end(&objs, *o)).max()?;
    insert(&mut v, key_at, vec![identity, Value::String(name)]);
    // its value after the last value's subtree (moved by the 2 just inserted when after them)
    let val_at = if val_end >= key_at { val_end + 2 + 1 } else { val_end + 1 };
    let dict_class = if dict_class >= key_at { dict_class + 2 } else { dict_class };
    let dict_class = if dict_class >= val_at { dict_class + 1 } else { dict_class };
    insert(&mut v, val_at, vec![empty_dict(dict_class)]);
    let lookup = if lookup >= key_at { lookup + 2 } else { lookup };
    let lookup = if lookup >= val_at { lookup + 1 } else { lookup };
    let d = v.as_dictionary_mut()?.get_mut("$objects")?.as_array_mut()?.get_mut(lookup)?.as_dictionary_mut()?;
    d.get_mut("NS.keys")?.as_array_mut()?.push(Value::Uid(Uid::new(key_at as u64)));
    d.get_mut("NS.objects")?.as_array_mut()?.push(Value::Uid(Uid::new(val_at as u64)));
    Some(v)
}

fn empty_dict(class: usize) -> Value {
    Value::Dictionary(Dictionary::from_iter([("NS.keys".to_string(), Value::Array(vec![])), ("NS.objects".to_string(), Value::Array(vec![])), ("$class".to_string(), Value::Uid(Uid::new(class as u64)))]))
}

/// The AuCU chunks (indices) of channel `ch`: (mapping unit, label unit).
fn units_of(chunks: &[Chunk], ch: u32) -> (Option<usize>, Option<usize>) {
    let mine: Vec<usize> = (0..chunks.len()).filter(|&i| chunks[i].is("AuCU") && crate::writeback::not_undo(&chunks[i]) && chunks[i].u32_at(12).unwrap_or(0) >> 16 == ch).collect();
    let map = mine.iter().copied().find(|&i| archive(chunks[i].payload).is_some_and(|v| knob_mappings(&v).is_some_and(|k| !k.is_empty())));
    let label = mine.iter().copied().find(|&i| is_label_unit(chunks[i].payload));
    (map, label)
}

pub(crate) fn read(live: &[&Chunk], p: &mut Project) {
    for (t, s) in p.mixer.track_strip.clone().iter().enumerate() {
        let Some(st) = s.and_then(|s| p.mixer.strips.get(s)) else { continue };
        let ch = st.channel;
        let unit = live.iter().filter(|c| c.is("AuCU") && c.u32_at(12).unwrap_or(0) >> 16 == ch).filter_map(|c| read_unit(c.payload)).find(|k| !k.is_empty());
        if let (Some(u), Some(tr)) = (unit, p.tracks.get_mut(t)) {
            tr.extra.smart_controls = u;
        }
    }
}

/// Writes re-mapped Smart Controls (N67; see the module notes).
pub(crate) fn pass(p: &Project, before: &Project, chunks: &[Chunk], e: &mut Edits, left: &mut Vec<String>) {
    let objs = crate::writeback::strip_chunks(chunks);
    for t in &p.tracks {
        let Some(b) = before_of(before, t) else { continue };
        let (now, was) = (&t.extra.smart_controls, &before.tracks[b].extra.smart_controls);
        if now == was || now.is_empty() {
            continue;
        }
        let si = before.mixer.track_strip.get(b).copied().flatten();
        let Some(st) = si.and_then(|s| before.mixer.strips.get(s)) else { continue };
        let (Some(mu), Some(lu)) = units_of(chunks, st.channel) else {
            left.push(format!("Smart Controls of “{}”", t.name));
            continue;
        };
        let mut ok = true;
        for (knob, target) in now {
            let old = was.iter().find(|x| x.0 == *knob).map(|x| &x.1);
            if old == Some(target) {
                continue;
            }
            if old.is_none() {
                // (a knob that had no mapping: Logic's new mapping isn't sampled)
                ok = false;
                continue;
            }
            // the saved value: the fader's position / 127 for Volume (N67), else the mapping's
            let saved = (*target == SmartTarget::Volume).then(|| crate::mixer::db_to_fader(t.volume_db) as f64 / 127.0);
            let m = current(e, chunks, mu).to_vec();
            let l = current(e, chunks, lu).to_vec();
            let (Some(mv), Some(lv)) = (archive(&m).and_then(|v| remap(&v, *knob, target, saved)), archive(&l).and_then(|v| reset_label(&v, *knob))) else {
                ok = false;
                continue;
            };
            let (Some(m2), Some(l2)) = (with_archive(&m, &mv), with_archive(&l, &lv)) else {
                ok = false;
                continue;
            };
            e.payload.insert(mu, m2);
            e.payload.insert(lu, l2);
            if let Some(&i) = si.and_then(|s| objs.get(s)).filter(|_| objs.len() == before.mixer.strips.len()) {
                let mut pl = current(e, chunks, i).to_vec();
                if let Some(x) = pl.get_mut(0x74 - 36) {
                    *x |= 4;
                    e.payload.insert(i, pl);
                }
            }
        }
        if !ok || now.len() != was.len() {
            left.push(format!("Smart Controls of “{}” (only re-maps of mapped knobs are written)", t.name));
        }
    }
}
