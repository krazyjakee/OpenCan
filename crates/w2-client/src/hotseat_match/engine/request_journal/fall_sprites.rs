//! Incremental fall23/24 DTO transport into the existing task7 record owner,
//! interleaved with 41a850's worm-hit packets at their place among the rows.
//! The journal is append-only; a fresh staged journal owns a fresh cursor.
//! No packet history, entity owner, clock or RNG is duplicated here.

use super::MAX_COMMITTED_REQUESTS;
use w2_sim::common_effects::{CommonExplosion, CommonSpriteRecords};
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::worm_movement::{MovementRequest, MovementSessionError};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct FallSpriteCursor {
    next: usize,
    next_hit: usize,
}

impl FallSpriteCursor {
    ///Drain only the newly appended suffix of this same journal. Non-fall
    ///requests remain in place and do not create sprite records. Distinct
    ///complete pairs may have identical words; request identity is their row
    ///position, never content deduplication.
    ///
    ///An observer uses complete=false while appending a producer's rows. A
    ///trailing23 then stays at the cursor, requiring no pending-packet sidecar.
    ///After flushing services, synchronous sprite barriers and final commit
    ///use complete=true so an incomplete pair rejects the transaction.
    ///
    ///Both cursor and existing64-record pool install only after this entire
    ///suffix validates. The original65th append refusal still consumes the
    ///pair exactly once and can never become a delayed append after retirement.
    ///
    ///Each hit packet carries the row count observed when it was produced; it
    ///enters the pool before any row appended after it.
    pub(super) fn drain(
        &mut self,
        rows: &[(usize, MovementRequest)],
        hits: &[(usize, CommonExplosion)],
        records: &mut CommonSpriteRecords,
        complete: bool,
    ) -> Result<usize, MovementSessionError> {
        if rows.len() > MAX_COMMITTED_REQUESTS {
            return Err(MovementSessionError::Bounds("fall sprite request budget"));
        }
        if self.next > rows.len() || self.next_hit > hits.len() {
            return Err(MovementSessionError::Bounds("fall sprite journal cursor"));
        }
        let mut next = self.next;
        let mut next_hit = self.next_hit;
        let mut staged = *records;
        let mut retained = 0;
        loop {
            while let Some(&(anchor, packet)) = hits.get(next_hit)
                && anchor <= next
            {
                retained += usize::from(staged.append(packet));
                next_hit += 1;
            }
            let Some(&(slot, request)) = rows.get(next) else {
                break;
            };
            match request.tag {
                23 => {
                    if slot >= MATCH_WORMS {
                        return Err(MovementSessionError::Bounds("fall sprite actor slot"));
                    }
                    if !matches!(request.words[2], 0x297..=0x299) {
                        return Err(MovementSessionError::Bounds("fall sprite resource"));
                    }
                    let Some(&(parameter_slot, parameters)) = rows.get(next + 1) else {
                        if complete {
                            return Err(MovementSessionError::Bounds("truncated fall sprite pair"));
                        }
                        break;
                    };
                    if parameters.tag != 24 {
                        return Err(MovementSessionError::Bounds("fall sprite pair adjacency"));
                    }
                    if parameter_slot >= MATCH_WORMS {
                        return Err(MovementSessionError::Bounds("fall sprite actor slot"));
                    }
                    if parameter_slot != slot {
                        return Err(MovementSessionError::Bounds("fall sprite pair actor"));
                    }
                    if parameters.words[0] != 0xc0000 {
                        return Err(MovementSessionError::Bounds("fall sprite order"));
                    }
                    //45c920 forwards these twelve words unchanged to task7/0.
                    //Coordinates already contain the producer's wrapping Y+7;
                    //limit/delta stay raw signed-word bit patterns.
                    retained += usize::from(staged.append(CommonExplosion {
                        words: [
                            parameters.words[0],
                            request.words[0],
                            request.words[1],
                            0,
                            0,
                            0,
                            0,
                            0,
                            request.words[2],
                            0,
                            parameters.words[1],
                            parameters.words[2],
                        ],
                    }));
                    next += 2;
                }
                24 => {
                    return Err(MovementSessionError::Bounds(
                        "orphan fall sprite parameters",
                    ));
                }
                _ => next += 1,
            }
        }
        *records = staged;
        self.next = next;
        self.next_hit = next_hit;
        Ok(retained)
    }
}
