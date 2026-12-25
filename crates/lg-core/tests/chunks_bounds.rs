use lg_core::chunks::{short_string, walk, Error, MAGIC};

const HEADER: usize = 24;
const CHUNK_HEADER: usize = 36;

#[test]
fn walk_rejects_overflowing_chunk_length_without_panicking() {
    let mut data = vec![0u8; HEADER + CHUNK_HEADER];
    data[..4].copy_from_slice(&MAGIC);
    // Tag "Song" (stored reversed), length = u64::MAX - 10 so CHUNK_HEADER + len overflows usize.
    data[HEADER..HEADER + 4].copy_from_slice(b"gnoS");
    data[HEADER + 28..HEADER + 36].copy_from_slice(&(u64::MAX - 10).to_le_bytes());

    let err = walk(&data).expect_err("overflowing chunk length must return Err(Truncated)");
    assert!(matches!(err, Error::Truncated(p) if p == HEADER));
}

#[test]
fn walk_rejects_large_u64_chunk_length_and_extreme_offsets() {
    let mut data = vec![0u8; HEADER + CHUNK_HEADER + 8];
    data[..4].copy_from_slice(&MAGIC);
    data[HEADER..HEADER + 4].copy_from_slice(b"gnoS");
    data[HEADER + 28..HEADER + 36].copy_from_slice(&(u64::MAX).to_le_bytes());
    assert!(matches!(walk(&data), Err(Error::Truncated(_))));

    assert_eq!(short_string(&[0, 0, 1, 2], usize::MAX - 1), None);
    assert_eq!(short_string(&[0xff, 0xff, b'a'], 0), None);
}
