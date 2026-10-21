//! Portable exact nine-word preference record; no original registry or game writes.
pub(super) const MAX_BYTES: usize = 44;
const MAGIC: &[u8; 8] = b"W2CDORD\x01";
pub(super) fn encode(words: [u32; 9]) -> [u8; MAX_BYTES] {
    let mut bytes = [0; MAX_BYTES];
    bytes[..8].copy_from_slice(MAGIC);
    for (word, chunk) in words
        .into_iter()
        .zip(bytes[8..].as_chunks_mut::<4>().0.iter_mut())
    {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    bytes
}
pub(super) fn decode(bytes: &[u8]) -> Result<[u32; 9], String> {
    if bytes.len() != MAX_BYTES || bytes.get(..8) != Some(MAGIC.as_slice()) {
        return Err("CD preferences have an unsupported version or length.".to_owned());
    }
    let mut words = [0; 9];
    for (word, chunk) in words.iter_mut().zip(bytes[8..].as_chunks::<4>().0.iter()) {
        *word = u32::from_le_bytes(*chunk);
    }
    Ok(words)
}
