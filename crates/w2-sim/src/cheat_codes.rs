//! Typed in-match cheat words recovered from original `0x444270`, `0x4455b0`
//! and the core controller's `0x3f5` case in `0x428650`.
//!
//! `0x444270` reads one queued `WM_CHAR` byte per visit, but only while the
//! scheme's secret-weapons byte (GAME `c4b`, shared `9d33`) is set and the
//! match is not a mission (shared `9d3e`). Lowercase letters and `*` append to
//! a 63-byte buffer; byte 8 (Backspace) hashes the buffer with `0x403c10` and
//! clears it; any other byte, or a byte arriving at a full buffer, clears it.
//! A matching hash sets one pending flag and shows the `*** OK ***` caption.
//! Every code except [`CheatCode::Four`] also requires a non-network match
//! (shared `311c` zero). `0x4455b0` then sends each pending flag as message
//! `0x3f5` with its code, and `0x428650` sets one shared word per code.
//! Code 2 has no `0x428650` case and changes nothing beyond its caption.
//!
//! The original words, as typed, hash to: `**suicidebomber**` 1,
//! `**supershopper**` 2, `**sheepheaven**` 3, `**redblood**` 4,
//! `**highjump**` 5, `**backflip**` 6 and `**godmode**` 7.
//!
//! Departure: the original hashes every byte typed since the last reset, so a
//! lowercase letter pressed as a control just before a word spoils it. The
//! original binds no letters, but the port's layouts walk, cycle weapons,
//! skip and pause with them. A `**` that does not continue an open word
//! therefore restarts the buffer at `**`. A word typed from an empty buffer
//! hashes exactly as in the original.

/// Buffer capacity checked by `0x444270` before appending (`0x3f`).
pub const MAX_CHEAT_BYTES: usize = 0x3f;

/// Caption selector and text sent with message `0x42d` on a match.
pub const CHEAT_CAPTION_SELECTOR: u32 = 0x17;
pub const CHEAT_CAPTION: &[u8] = b"*** OK ***";

/// `0x403c10`: rotate the running word left by three and add each byte.
pub fn cheat_hash(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0_u32, |hash, &byte| {
        hash.rotate_left(3).wrapping_add(u32::from(byte))
    })
}

/// The value carried by message `0x3f5`; the name is its raw code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CheatCode {
    One = 1,
    Two = 2,
    Three = 3,
    Four = 4,
    Five = 5,
    Six = 6,
    Seven = 7,
}

/// The shared word `0x428650` sets to 1 for a code, as its byte offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheatEffect {
    Shared(u16),
    /// Code 2: the controller's jump table sends it to the default case.
    None,
}

impl CheatCode {
    pub const ALL: [Self; 7] = [
        Self::One,
        Self::Two,
        Self::Three,
        Self::Four,
        Self::Five,
        Self::Six,
        Self::Seven,
    ];

    pub const fn raw(self) -> u8 {
        self as u8
    }

    pub const fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            1 => Some(Self::One),
            2 => Some(Self::Two),
            3 => Some(Self::Three),
            4 => Some(Self::Four),
            5 => Some(Self::Five),
            6 => Some(Self::Six),
            7 => Some(Self::Seven),
            _ => None,
        }
    }

    /// The seven hash constants compared by `0x444270`.
    pub const fn hash(self) -> u32 {
        match self {
            Self::One => 0xd36a_d5ed,
            Self::Two => 0x5202_11c7,
            Self::Three => 0xe6cd_8c16,
            Self::Four => 0x8345_e8dc,
            Self::Five => 0x37bd_47dc,
            Self::Six => 0xff46_afdb,
            Self::Seven => 0x46ae_52c6,
        }
    }

    pub fn from_hash(hash: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|code| code.hash() == hash)
    }

    /// Only `0x8345e8dc` skips the `311c` network test in `0x444270`.
    pub const fn network_permitted(self) -> bool {
        matches!(self, Self::Four)
    }

    /// `0x428650` case `0x3f5`, through its seven-entry table.
    pub const fn effect(self) -> CheatEffect {
        match self {
            Self::One => CheatEffect::Shared(0x1140),
            Self::Two => CheatEffect::None,
            Self::Three => CheatEffect::Shared(0x1144),
            Self::Four => CheatEffect::Shared(0x1154),
            Self::Five => CheatEffect::Shared(0x1148),
            Self::Six => CheatEffect::Shared(0x114c),
            Self::Seven => CheatEffect::Shared(0x1150),
        }
    }
}

/// The typed bytes retained between visits (`+0x1a8` length, `+0x1ac` bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheatTyping {
    bytes: [u8; MAX_CHEAT_BYTES],
    len: usize,
}

impl Default for CheatTyping {
    fn default() -> Self {
        Self {
            bytes: [0; MAX_CHEAT_BYTES],
            len: 0,
        }
    }
}

impl CheatTyping {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether the buffer holds a word opened by `**`, which Backspace or any
    /// byte other than a lowercase letter or `*` will end.
    pub fn word_open(&self) -> bool {
        self.bytes[..self.len].starts_with(b"**")
    }

    /// One `WM_CHAR` byte. Returns the code whose hash the buffer matched
    /// when Backspace completes a word; the caller applies the gates.
    pub fn push(&mut self, byte: u8) -> Option<CheatCode> {
        if byte == 8 {
            let code = CheatCode::from_hash(cheat_hash(&self.bytes[..self.len]));
            self.len = 0;
            return code;
        }
        // Port departure (module notes): a fresh `**` drops letters typed as
        // controls before it.
        if byte == b'*' && !self.word_open() && self.bytes[..self.len].ends_with(b"*") {
            self.bytes[..2].copy_from_slice(b"**");
            self.len = 2;
            return None;
        }
        if self.len < MAX_CHEAT_BYTES && (byte.is_ascii_lowercase() || byte == b'*') {
            self.bytes[self.len] = byte;
            self.len += 1;
        } else {
            self.len = 0;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic preimages of the seven constants: the hash is all the original
    // compares, so any colliding word activates the same code.
    const PREIMAGES: [(&[u8], CheatCode); 7] = [
        (b"izzzwdzwvz", CheatCode::One),
        (b"yywxvapvzs", CheatCode::Two),
        (b"lvvsuamxts", CheatCode::Three),
        (b"ajyyuftsty", CheatCode::Four),
        (b"vwuwtdswtx", CheatCode::Five),
        (b"ovyywbwwtx", CheatCode::Six),
        (b"xvusvdxzyz", CheatCode::Seven),
    ];

    fn typed(word: &[u8]) -> Option<CheatCode> {
        let mut typing = CheatTyping::default();
        for &byte in word {
            assert_eq!(typing.push(byte), None);
        }
        typing.push(8)
    }

    #[test]
    fn hash_rotates_left_three_bits_before_adding_each_byte() {
        assert_eq!(cheat_hash(b""), 0);
        assert_eq!(cheat_hash(b"a"), 0x61);
        assert_eq!(cheat_hash(b"ab"), (0x61 << 3) + 0x62);
        // The eleventh byte rotates the first byte's high bits back to bit 0.
        let mut word = [b'z'; 11];
        word[0] = 0xff;
        // Independently computed with 64-bit arithmetic and an explicit wrap.
        assert_eq!(cheat_hash(&word), 0x1b6d_b70e);
    }

    #[test]
    fn backspace_after_a_matching_word_returns_its_code_and_clears_the_buffer() {
        for (word, code) in PREIMAGES {
            assert_eq!(cheat_hash(word), code.hash());
            assert_eq!(typed(word), Some(code));
        }
        let mut typing = CheatTyping::default();
        for &byte in PREIMAGES[3].0 {
            typing.push(byte);
        }
        assert_eq!(typing.len(), 10);
        assert_eq!(typing.push(8), Some(CheatCode::Four));
        assert!(typing.is_empty());
        assert_eq!(typing.push(8), None);
    }

    #[test]
    fn other_bytes_and_a_full_buffer_reset_without_matching() {
        // Enter, a space, a capital or a digit clears the partial word.
        for reset in *b"\r A7" {
            let mut typing = CheatTyping::default();
            for &byte in &PREIMAGES[0].0[..4] {
                typing.push(byte);
            }
            typing.push(reset);
            assert!(typing.is_empty());
            for &byte in &PREIMAGES[0].0[4..] {
                typing.push(byte);
            }
            assert_eq!(typing.push(8), None);
        }
        // A prefix typed before the word is part of the hash.
        assert_eq!(typed(b"aizzzwdzwvz"), None);
        // The 64th byte clears a full buffer instead of appending.
        let mut typing = CheatTyping::default();
        for _ in 0..MAX_CHEAT_BYTES {
            typing.push(b'*');
        }
        assert_eq!(typing.len(), MAX_CHEAT_BYTES);
        typing.push(b'a');
        assert!(typing.is_empty());
    }

    /// The original words, typed as `**word**` then Backspace.
    const WORDS: [(&[u8], CheatCode); 7] = [
        (b"**suicidebomber**", CheatCode::One),
        (b"**supershopper**", CheatCode::Two),
        (b"**sheepheaven**", CheatCode::Three),
        (b"**redblood**", CheatCode::Four),
        (b"**highjump**", CheatCode::Five),
        (b"**backflip**", CheatCode::Six),
        (b"**godmode**", CheatCode::Seven),
    ];

    #[test]
    fn the_original_words_hash_to_the_seven_constants() {
        for (word, code) in WORDS {
            assert_eq!(cheat_hash(word), code.hash(), "{}", word.escape_ascii());
            assert_eq!(typed(word), Some(code), "{}", word.escape_ascii());
            // Without the stars the hash differs.
            assert_eq!(
                CheatCode::from_hash(cheat_hash(&word[2..word.len() - 2])),
                None
            );
        }
    }

    #[test]
    fn a_fresh_double_star_drops_letters_typed_as_controls() {
        let mut typing = CheatTyping::default();
        // Modern A/D walking and Q/E weapon cycling leave letters behind.
        for &byte in b"adqe" {
            typing.push(byte);
        }
        assert!(!typing.word_open());
        typing.push(b'*');
        assert!(!typing.word_open());
        typing.push(b'*');
        assert!(typing.word_open());
        assert_eq!(typing.len(), 2);
        for &byte in &b"godmode**"[..] {
            assert_eq!(typing.push(byte), None);
            assert!(typing.word_open());
        }
        // The closing stars continue the open word instead of restarting it.
        assert_eq!(typing.len(), b"**godmode**".len());
        assert_eq!(typing.push(8), Some(CheatCode::Seven));
        assert!(!typing.word_open());
        // A space ends an open word.
        for &byte in b"**god " {
            typing.push(byte);
        }
        assert!(typing.is_empty());
    }

    #[test]
    fn codes_map_to_their_controller_words_and_network_permission() {
        let effects: [CheatEffect; 7] = CheatCode::ALL.map(CheatCode::effect);
        assert_eq!(
            effects,
            [
                CheatEffect::Shared(0x1140),
                CheatEffect::None,
                CheatEffect::Shared(0x1144),
                CheatEffect::Shared(0x1154),
                CheatEffect::Shared(0x1148),
                CheatEffect::Shared(0x114c),
                CheatEffect::Shared(0x1150),
            ]
        );
        for code in CheatCode::ALL {
            assert_eq!(CheatCode::from_raw(code.raw()), Some(code));
            assert_eq!(code.network_permitted(), code == CheatCode::Four);
        }
        assert_eq!(CheatCode::from_raw(0), None);
        assert_eq!(CheatCode::from_raw(8), None);
        assert_eq!(CheatCode::from_hash(0), None);
    }
}
