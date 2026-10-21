//! Fixed-seed byte mutation for the malformed-input corpus.

pub const CASES_PER_SEED: u32 = 3000;

pub struct Rng(pub u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*: a fixed-seed generator keeps every failure reproducible.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

pub fn mutate(seed: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut bytes = seed.to_vec();
    for _ in 0..1 + rng.below(3) {
        let len = bytes.len();
        match rng.below(7) {
            0 if len > 0 => {
                let i = rng.below(len);
                bytes[i] ^= 1 << rng.below(8);
            }
            1 if len > 0 => {
                let i = rng.below(len);
                bytes[i] = [0x00, 0xff, 0x7f, 0x80, 0x01][rng.below(5)];
            }
            2 if len >= 4 => {
                let i = rng.below(len - 3);
                let value = [u32::MAX, 0x7fff_ffff, 0x8000_0000, 0x0001_0000, 0][rng.below(5)];
                bytes[i..i + 4].copy_from_slice(&value.to_le_bytes());
            }
            3 => bytes.truncate(rng.below(len + 1)),
            4 => {
                for _ in 0..1 + rng.below(64) {
                    bytes.push(rng.next() as u8);
                }
            }
            5 if len >= 2 => {
                let (a, b) = (rng.below(len), rng.below(len));
                let (start, end) = (a.min(b), a.max(b).min(a.min(b) + 256));
                let chunk = bytes[start..end].to_vec();
                bytes.splice(end..end, chunk);
            }
            _ if len > 0 => {
                let i = rng.below(len);
                bytes.remove(i);
            }
            _ => bytes.push(0),
        }
    }
    bytes
}
