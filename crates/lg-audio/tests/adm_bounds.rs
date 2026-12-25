use std::path::PathBuf;

fn temp_caf(tag: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lg-audio-bounds-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{tag}.caf"));
    std::fs::write(&p, bytes).unwrap();
    p
}

fn caf_header() -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"caff");
    b.extend_from_slice(&1u16.to_be_bytes());
    b.extend_from_slice(&0u16.to_be_bytes());
    b
}

fn push_chunk(b: &mut Vec<u8>, id: &[u8; 4], size: i64, body: &[u8]) {
    b.extend_from_slice(id);
    b.extend_from_slice(&size.to_be_bytes());
    b.extend_from_slice(body);
}

fn desc_body(rate: f64, flags: u32, channels: u32, bits: u32) -> Vec<u8> {
    let mut d = vec![0u8; 32];
    d[0..8].copy_from_slice(&rate.to_be_bytes());
    d[8..12].copy_from_slice(b"lpcm");
    d[12..16].copy_from_slice(&flags.to_be_bytes());
    d[24..28].copy_from_slice(&channels.to_be_bytes());
    d[28..32].copy_from_slice(&bits.to_be_bytes());
    d
}

#[test]
fn read_caf_rejects_overflowing_chunk_size() {
    let mut b = caf_header();
    push_chunk(&mut b, b"free", i64::MAX, &[0u8; 4]);
    let p = temp_caf("overflow-size", &b);
    assert!(lg_audio::adm::read_caf(&p).is_err());
    let _ = std::fs::remove_file(&p);
}

#[test]
fn read_caf_rejects_truncated_data_chunk() {
    let mut b = caf_header();
    let desc = desc_body(48_000.0, 0, 2, 16);
    push_chunk(&mut b, b"desc", desc.len() as i64, &desc);
    // Data chunk shorter than the 4-byte edit-count header.
    push_chunk(&mut b, b"data", 2, &[0, 0]);
    let p = temp_caf("short-data", &b);
    assert!(lg_audio::adm::read_caf(&p).is_err());
    let _ = std::fs::remove_file(&p);
}

#[test]
fn read_caf_rejects_excessive_channel_count() {
    let mut b = caf_header();
    let desc = desc_body(48_000.0, 0, u32::MAX, 16);
    push_chunk(&mut b, b"desc", desc.len() as i64, &desc);
    push_chunk(&mut b, b"data", 8, &[0u8; 8]);
    let p = temp_caf("huge-channels", &b);
    assert!(lg_audio::adm::read_caf(&p).is_err());
    let _ = std::fs::remove_file(&p);
}

#[test]
fn wav_and_aiff_parsers_reject_overflowing_chunk_lengths() {
    // AIFF with u32::MAX chunk length in apple_loop::parse and file::from_bytes.
    let mut aiff = Vec::new();
    aiff.extend_from_slice(b"FORM");
    aiff.extend_from_slice(&100u32.to_be_bytes());
    aiff.extend_from_slice(b"AIFF");
    aiff.extend_from_slice(b"JUNK");
    aiff.extend_from_slice(&u32::MAX.to_be_bytes());
    aiff.extend_from_slice(&[0u8; 8]);
    assert!(lg_audio::apple_loop::parse(&aiff).is_none());
    assert!(lg_audio::file::AudioFile::parse(&aiff).is_err());

    // CAF with overflowing valid_frames in pakt.
    let mut caf = caf_header();
    let desc = desc_body(48_000.0, 0, 1, 16);
    push_chunk(&mut caf, b"desc", desc.len() as i64, &desc);
    let mut pakt = vec![0u8; 24];
    pakt[8..16].copy_from_slice(&i64::MAX.to_be_bytes());
    pakt[16..20].copy_from_slice(&4i32.to_be_bytes());
    push_chunk(&mut caf, b"pakt", pakt.len() as i64, &pakt);
    push_chunk(&mut caf, b"data", 8, &[0u8; 8]);
    let decoded = lg_audio::caf::decode(&caf).unwrap();
    assert_eq!(decoded.channels, 1);
}
