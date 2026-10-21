//!404930 task[7,0], category10: bounded42e records and404ad0 draw/update.
//!
//! Membership and broadcast order belong to the existing common task owner.
//! This value owns no registry, resource decoder, clock or random stream.

use super::CommonExplosion;

pub const MAX_COMMON_SPRITE_RECORDS: usize = 64;
pub const COMMON_SPRITE_TASK_ADDRESS: [u32; 2] = [7, 0];
pub const COMMON_SPRITE_TASK_CATEGORY: u32 = 10;

///The twelve retained words at404930+78, after42e input-field reordering.
///Words0..7: order,x,y,draw_word,vx,vy,ax,ay;8..11:phase,limit,delta,resource.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommonSpriteRecord {
    pub words: [u32; 12],
}

impl CommonSpriteRecord {
    ///404bed copies input9/10/11 into retained8/9/10, and input8 LAST into11.
    pub const fn from_packet(packet: CommonExplosion) -> Self {
        let input = packet.words;
        Self {
            words: [
                input[0], input[1], input[2], input[3], input[4], input[5], input[6], input[7],
                input[9], input[10], input[11], input[8],
            ],
        }
    }

    ///404afa's six45ce80 arguments. No flags, phase advance or RNG added.
    pub const fn presentation_words(&self) -> [i32; 6] {
        [
            self.words[0] as i32,
            self.words[1] as i32,
            self.words[2] as i32,
            self.words[3] as i32,
            self.words[11] as i32,
            self.words[8] as i32,
        ]
    }

    fn advance(&mut self) {
        self.words[8] = self.words[8].wrapping_add(self.words[10]);
        self.words[1] = self.words[1].wrapping_add(self.words[4]);
        self.words[2] = self.words[2].wrapping_add(self.words[5]);
        self.words[4] = self.words[4].wrapping_add(self.words[6]);
        self.words[5] = self.words[5].wrapping_add(self.words[7]);
    }

    fn retired(&self) -> bool {
        //404bb1 JL retains only SIGNED phase<limit. Equality retires.
        self.words[8] as i32 >= self.words[9] as i32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommonSpriteRecords {
    records: [CommonSpriteRecord; MAX_COMMON_SPRITE_RECORDS],
    count: usize,
}

impl Default for CommonSpriteRecords {
    fn default() -> Self {
        Self::new()
    }
}

impl CommonSpriteRecords {
    pub const fn new() -> Self {
        Self {
            records: [CommonSpriteRecord { words: [0; 12] }; MAX_COMMON_SPRITE_RECORDS],
            count: 0,
        }
    }

    pub const fn len(&self) -> usize {
        self.count
    }

    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    ///404bed ignores a65th42e packet without changing any retained record.
    ///Append does not retire a new packet early;3ed owns that comparison.
    pub fn append(&mut self, packet: CommonExplosion) -> bool {
        if self.count == MAX_COMMON_SPRITE_RECORDS {
            return false;
        }
        self.records[self.count] = CommonSpriteRecord::from_packet(packet);
        self.count += 1;
        true
    }

    pub fn records(&self) -> &[CommonSpriteRecord] {
        &self.records[..self.count]
    }

    ///404b41 first integrates EVERY record, then swap-removes expired entries.
    ///A last record moved into a hole is rechecked, never integrated twice.
    ///Returns removed count; task[7,0] itself remains registered when empty.
    pub fn advance(&mut self) -> usize {
        let before = self.count;
        for record in &mut self.records[..self.count] {
            record.advance();
        }
        let mut index = 0;
        while index < self.count {
            if self.records[index].retired() {
                self.count -= 1;
                self.records[index] = self.records[self.count];
            } else {
                index += 1;
            }
        }
        before - self.count
    }

    ///Count followed by every active retained word in exact draw order.
    ///Inactive allocation bytes have no behavioral contract or draw submission.
    pub fn canonical_words(&self) -> impl Iterator<Item = u32> + '_ {
        core::iter::once(self.count as u32)
            .chain(self.records().iter().flat_map(|record| record.words))
    }
}

#[cfg(test)]
mod tests;
