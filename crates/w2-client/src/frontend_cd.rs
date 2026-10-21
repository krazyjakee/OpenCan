//! Pure original frontend208 order/check editor. Titles stay external; this
//! owns no playback, volume, persistence, implicit defaults or random seed.
use w2_content::FrontendRandom;

pub const ORDER_WORDS: usize = 9;
const CHECKED: u32 = 0x8000_0000;
const INITIAL_INDEX: u32 = 0xff;
//Native scaled DWORD indexing wraps before the table base is added.
const REORDER_INDEX: u32 = 0x3fff_ffff;
const SHUFFLE_INDEX: u32 = 0x07ff_ffff;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub title_index: usize,
    pub checked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editor {
    words: [u32; ORDER_WORDS],
    rows: [Row; ORDER_WORDS],
    count: usize,
    selected: Option<usize>,
}

impl Editor {
    ///The caller supplies actual stored words and the external title count.
    ///Only active low-byte indices are validated; inactive words stay opaque.
    pub fn new(words: [u32; ORDER_WORDS], title_count: usize) -> Result<Self, String> {
        if title_count > ORDER_WORDS {
            return Err("Original CD editor supports at most nine active titles.".to_owned());
        }
        let mut rows = [Row {
            title_index: 0,
            checked: false,
        }; ORDER_WORDS];
        for (index, word) in words[..title_count].iter().copied().enumerate() {
            let title_index = title_index(word, INITIAL_INDEX, title_count)?;
            rows[index] = Row {
                title_index,
                checked: word & CHECKED != 0,
            };
        }
        Ok(Self {
            words,
            rows,
            count: title_count,
            selected: (title_count != 0).then_some(0),
        })
    }

    #[cfg(test)]
    pub fn words(&self) -> &[u32; ORDER_WORDS] {
        &self.words
    }
    pub fn rows(&self) -> &[Row] {
        &self.rows[..self.count]
    }
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn select(&mut self, selected: Option<usize>) -> Result<(), String> {
        if selected.is_some_and(|index| index >= self.count) {
            return Err("Original CD selection is outside the active title rows.".to_owned());
        }
        self.selected = selected;
        Ok(())
    }

    ///An individual checkbox changes only the visible check until a bulk
    ///action, Shuffle or Save applies that action's distinct word operation.
    pub fn set_checked(&mut self, index: usize, checked: bool) -> Result<(), String> {
        let row = self.rows[..self.count]
            .get_mut(index)
            .ok_or("Original CD checkbox is outside the active title rows.")?;
        row.checked = checked;
        Ok(())
    }

    pub fn move_selected_up(&mut self) -> Result<bool, String> {
        let Some(selected) = self.selected else {
            return Ok(false);
        };
        if selected == 0 {
            return Ok(false);
        }
        let previous = selected - 1;
        //40c83d looks up the preceding row being reinserted, not the selected
        //row already carried by the list control.
        let title = title_index(self.words[previous], REORDER_INDEX, self.count)?;
        self.words.swap(selected, previous);
        self.rows.swap(selected, previous);
        self.rows[selected].title_index = title;
        self.selected = Some(previous);
        Ok(true)
    }

    pub fn move_selected_down(&mut self) -> Result<bool, String> {
        let Some(selected) = self.selected else {
            return Ok(false);
        };
        if selected + 1 == self.count {
            return Ok(false);
        }
        let next = selected + 1;
        let title = title_index(self.words[selected], REORDER_INDEX, self.count)?;
        self.words.swap(selected, next);
        self.rows.swap(selected, next);
        self.rows[next].title_index = title;
        self.selected = Some(next);
        Ok(true)
    }

    pub fn check_all(&mut self) {
        for (word, row) in self.words[..self.count]
            .iter_mut()
            .zip(&mut self.rows[..self.count])
        {
            *word |= CHECKED;
            row.checked = true;
        }
    }

    pub fn check_none(&mut self) {
        for (word, row) in self.words[..self.count]
            .iter_mut()
            .zip(&mut self.rows[..self.count])
        {
            *word &= INITIAL_INDEX;
            row.checked = false;
        }
    }

    ///40cac7 performs4*count two-draw swaps. An unchecked row does not clear
    ///an old bit31 before Shuffle; rebuilding can therefore check it again.
    ///Unsupported rebuilt indices reject both the staged editor and RNG.
    pub fn shuffle(&mut self, random: &mut FrontendRandom) -> Result<(), String> {
        let mut staged = self.clone();
        let mut staged_random = *random;
        let count = staged.count;
        for (word, row) in staged.words[..count].iter_mut().zip(&staged.rows[..count]) {
            if row.checked {
                *word |= CHECKED;
            }
        }
        for _ in 0..4 * count {
            let first = usize::from(staged_random.next_u15()) % count;
            let second = usize::from(staged_random.next_u15()) % count;
            staged.words.swap(first, second);
        }
        for (word, row) in staged.words[..count]
            .iter_mut()
            .zip(&mut staged.rows[..count])
        {
            let title = title_index(*word, SHUFFLE_INDEX, count)?;
            *row = Row {
                title_index: title,
                checked: *word & CHECKED != 0,
            };
            *word &= !CHECKED;
        }
        staged.selected = (count != 0).then_some(0);
        *self = staged;
        *random = staged_random;
        Ok(())
    }

    ///Explicit Default action only; never a missing-profile fallback.
    pub fn restore_defaults(&mut self) {
        for index in 0..self.count {
            self.words[index] = u32::try_from(index).expect("at most nine CD rows") | CHECKED;
            self.rows[index] = Row {
                title_index: index,
                checked: true,
            };
        }
        self.selected = (self.count != 0).then_some(0);
    }

    ///40cf3c writes these active words before profile output. A caller with
    ///fallible persistence can stage a cloned editor and commit it on success.
    pub fn save_words(&mut self) -> [u32; ORDER_WORDS] {
        for (word, row) in self.words[..self.count]
            .iter_mut()
            .zip(&self.rows[..self.count])
        {
            *word = if row.checked {
                *word | CHECKED
            } else {
                *word & INITIAL_INDEX
            };
        }
        self.words
    }
}

fn title_index(word: u32, mask: u32, count: usize) -> Result<usize, String> {
    let index = usize::try_from(word & mask)
        .map_err(|_| "Original CD title index exceeds this platform.".to_owned())?;
    if index >= count {
        return Err(format!(
            "Original CD word {word:#010x} has an unsupported title index under mask{mask:#010x}."
        ));
    }
    Ok(index)
}

///Start-path42bb04 copies every checked word of the first EIGHT order words to
///game.dat0xc5d as the byte `(word & 0xff) + 3`, storing the count at0xc6d. The
///same Start path then calls42bd87: it stops the frontend CD (401bb3) and runs
///the496b00 byte swap-shuffle over that count. Unchecked and ninth words are
///not copied. Gameplay438720 receives these bytes as CD track numbers.
pub fn game_playlist(words: &[u32; ORDER_WORDS], random: &mut FrontendRandom) -> Vec<u8> {
    let mut tracks = words[..8]
        .iter()
        .filter(|word| *word & CHECKED != 0)
        .map(|word| (*word as u8).wrapping_add(3))
        .collect::<Vec<_>>();
    random
        .shuffle_bytes(&mut tracks)
        .expect("eight playlist bytes are within the frontend shuffle bound");
    tracks
}
