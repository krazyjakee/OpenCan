//! Caller-prepared resource metadata for the selected movement owner.
//!
//! Original40c030 accepts signed resource IDs in1..0x400, and4031d0 supplies
//! raw rate, normalized loop0/1, and a signed interpretation of its count word.
//! This owned table performs no asset lookup, decoding, allocation, I/O or timing.

use crate::provider_phase::ProviderPhaseEntry;
use core::fmt;

// Seventeen ordinary providers plus actual Teleport13b/Parachute78 returns.
// They share this table and provider; there is no separate tool animation store.
pub const MAX_MOVEMENT_RESOURCES: usize = 19;

/// Prepared metadata only; initial phase is supplied by the entry consumer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementResourceRecord {
    pub resource: u32,
    pub rate: i32,
    pub loop_word: u32,
    pub divisor: i32,
}

impl MovementResourceRecord {
    /// Project the already proved loaded-SPR4031d0 values using its actual
    /// metadata helper. The caller owns successful resource loading and the
    /// nonzero native directory guard; the table constructor checks the ID.
    pub const fn from_loaded_sprite(resource: u32, rate: u32, flags: u16, count: u16) -> Self {
        let entry = ProviderPhaseEntry::from_loaded_sprite(resource, 0, rate, flags, count);
        Self {
            resource: entry.resource_8,
            rate: entry.rate_10,
            loop_word: entry.loop_14,
            divisor: entry.divisor_18,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementResourceError {
    CapacityExceeded {
        count: usize,
    },
    InvalidResource {
        index: usize,
        resource: u32,
    },
    InvalidLoopWord {
        index: usize,
        loop_word: u32,
    },
    DuplicateResource {
        index: usize,
        previous_index: usize,
        resource: u32,
    },
    MissingResource {
        resource: u32,
    },
}

impl fmt::Display for MovementResourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CapacityExceeded { count } => write!(
                f,
                "movement metadata has {count} records; maximum is {MAX_MOVEMENT_RESOURCES}"
            ),
            Self::InvalidResource { index, resource } => write!(
                f,
                "movement metadata record {index} has unsupported resource {resource:#x}"
            ),
            Self::InvalidLoopWord { index, loop_word } => write!(
                f,
                "movement metadata record {index} has non-normalized loop word {loop_word:#x}"
            ),
            Self::DuplicateResource {
                index,
                previous_index,
                resource,
            } => write!(
                f,
                "movement metadata resource {resource:#x} repeats record {previous_index} at {index}"
            ),
            Self::MissingResource { resource } => {
                write!(
                    f,
                    "movement metadata resource {resource:#x} is not supplied"
                )
            }
        }
    }
}

impl core::error::Error for MovementResourceError {}

/// Bounded physical storage in the caller's order. Unused trailing slots are
/// explicitNone and are exposed so the enclosing canonical owner retains every
/// physical slot. Raw rates/divisors, including zero and negative, are preserved;
/// arithmetic validation belongs to the provider when those words are reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementResources {
    records: [Option<MovementResourceRecord>; MAX_MOVEMENT_RESOURCES],
    count: usize,
}

impl MovementResources {
    /// Validate the complete supplied slice before returning any owned table.
    /// No existing owner or caller storage is changed on an invalid record.
    pub const fn new(records: &[MovementResourceRecord]) -> Result<Self, MovementResourceError> {
        if records.len() > MAX_MOVEMENT_RESOURCES {
            return Err(MovementResourceError::CapacityExceeded {
                count: records.len(),
            });
        }
        let mut physical = [None; MAX_MOVEMENT_RESOURCES];
        let mut index = 0;
        while index < records.len() {
            let record = records[index];
            // Both comparisons precede any narrowing or resource-based indexing.
            if record.resource == 0 || record.resource >= 0x400 {
                return Err(MovementResourceError::InvalidResource {
                    index,
                    resource: record.resource,
                });
            }
            if record.loop_word > 1 {
                return Err(MovementResourceError::InvalidLoopWord {
                    index,
                    loop_word: record.loop_word,
                });
            }
            let mut previous_index = 0;
            while previous_index < index {
                if records[previous_index].resource == record.resource {
                    return Err(MovementResourceError::DuplicateResource {
                        index,
                        previous_index,
                        resource: record.resource,
                    });
                }
                previous_index += 1;
            }
            physical[index] = Some(record);
            index += 1;
        }
        Ok(Self {
            records: physical,
            count: records.len(),
        })
    }

    pub const fn len(&self) -> usize {
        self.count
    }

    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub const fn physical_records(
        &self,
    ) -> &[Option<MovementResourceRecord>; MAX_MOVEMENT_RESOURCES] {
        &self.records
    }

    /// Return the supplied metadata with the movement entry's explicit phase0.
    /// Missing IDs, including invalid full words, never alias a low-bit ID.
    pub const fn lookup(&self, resource: u32) -> Result<ProviderPhaseEntry, MovementResourceError> {
        let mut index = 0;
        while index < self.count {
            if let Some(record) = self.records[index]
                && record.resource == resource
            {
                return Ok(ProviderPhaseEntry {
                    phase_c: 0,
                    resource_8: record.resource,
                    rate_10: record.rate,
                    loop_14: record.loop_word,
                    divisor_18: record.divisor,
                });
            }
            index += 1;
        }
        Err(MovementResourceError::MissingResource { resource })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORD: MovementResourceRecord = MovementResourceRecord {
        resource: 0x18,
        rate: 0x10000,
        loop_word: 0,
        divisor: 7,
    };

    #[test]
    fn rejects_full_word_resource_bounds_without_aliasing_valid_ids() {
        for resource in [0, 0x400, 0x80000018, u32::MAX] {
            let records = [RECORD, MovementResourceRecord { resource, ..RECORD }];
            let before = records;
            assert_eq!(
                MovementResources::new(&records),
                Err(MovementResourceError::InvalidResource { index: 1, resource })
            );
            assert_eq!(records, before);
        }
        for resource in [1, 0x3ff] {
            let table =
                MovementResources::new(&[MovementResourceRecord { resource, ..RECORD }]).unwrap();
            assert_eq!(table.lookup(resource).unwrap().resource_8, resource);
        }
    }

    #[test]
    fn rejects_non_normalized_loops_and_duplicate_ids_atomically() {
        let accepted = MovementResources::new(&[RECORD]).unwrap();
        let before = accepted;
        for loop_word in [2, 0x80000000, u32::MAX] {
            assert_eq!(
                MovementResources::new(&[MovementResourceRecord {
                    loop_word,
                    ..RECORD
                }]),
                Err(MovementResourceError::InvalidLoopWord {
                    index: 0,
                    loop_word
                })
            );
        }
        assert_eq!(
            MovementResources::new(&[
                RECORD,
                MovementResourceRecord {
                    resource: 0x25,
                    ..RECORD
                },
                MovementResourceRecord {
                    rate: -1,
                    loop_word: 1,
                    divisor: -7,
                    ..RECORD
                },
            ]),
            Err(MovementResourceError::DuplicateResource {
                index: 2,
                previous_index: 0,
                resource: 0x18,
            })
        );
        assert_eq!(accepted, before);
        assert_eq!(accepted.lookup(0x18).unwrap().rate_10, 0x10000);
    }

    #[test]
    fn owns_at_most_nineteen_ordered_records_and_exposes_unused_physical_slots() {
        let records = core::array::from_fn::<_, 20, _>(|index| MovementResourceRecord {
            resource: index as u32 + 1,
            ..RECORD
        });
        assert_eq!(
            MovementResources::new(&records),
            Err(MovementResourceError::CapacityExceeded { count: 20 })
        );
        let table = MovementResources::new(&records[..19]).unwrap();
        assert_eq!(table.len(), 19);
        for (index, record) in table.physical_records().iter().enumerate() {
            assert_eq!(*record, Some(records[index]));
        }
        let shorter = MovementResources::new(&records[..3]).unwrap();
        assert_eq!(shorter.len(), 3);
        assert!(shorter.physical_records()[3..].iter().all(Option::is_none));
    }

    #[test]
    fn preserves_order_and_all_raw_arithmetic_metadata_without_phase_defaults() {
        let records = [
            MovementResourceRecord {
                resource: 0x25,
                rate: i32::MIN,
                loop_word: 0,
                divisor: 0,
            },
            MovementResourceRecord {
                resource: 0x18,
                rate: i32::MAX,
                loop_word: 1,
                divisor: -7,
            },
        ];
        let table = MovementResources::new(&records).unwrap();
        assert_eq!(table.physical_records()[0], Some(records[0]));
        assert_eq!(table.physical_records()[1], Some(records[1]));
        assert_eq!(
            table.lookup(0x25).unwrap(),
            ProviderPhaseEntry {
                phase_c: 0,
                resource_8: 0x25,
                rate_10: i32::MIN,
                loop_14: 0,
                divisor_18: 0,
            }
        );
        assert_eq!(table.lookup(0x18).unwrap().divisor_18, -7);
        assert_eq!(table.lookup(0x18).unwrap().rate_10, i32::MAX);
        assert_eq!(table.lookup(0x18).unwrap().loop_14, 1);
    }

    #[test]
    fn missing_and_explicitly_empty_tables_return_the_full_requested_id() {
        let empty = MovementResources::new(&[]).unwrap();
        assert!(empty.is_empty());
        assert!(empty.physical_records().iter().all(Option::is_none));
        let supplied = MovementResources::new(&[RECORD]).unwrap();
        for resource in [0, 0x1b, 0x10018, u32::MAX] {
            for table in [empty, supplied] {
                assert_eq!(
                    table.lookup(resource),
                    Err(MovementResourceError::MissingResource { resource })
                );
            }
        }
    }

    #[test]
    fn loaded_sprite_bridge_uses_actual_flags_and_preserves_zero_mirrored_count() {
        for (resource, rate, flags, count) in [
            (0x18, u32::MAX, 0, 0),
            (0x1b, 0x80000000, 2, 0),
            (0x1e, 0x10000, 3, 3),
            (0x14b, 0, u16::MAX, u16::MAX),
        ] {
            let record = MovementResourceRecord::from_loaded_sprite(resource, rate, flags, count);
            let table = MovementResources::new(&[record]).unwrap();
            assert_eq!(
                table.lookup(resource).unwrap(),
                ProviderPhaseEntry::from_loaded_sprite(resource, 0, rate, flags, count)
            );
        }
        let mirrored = MovementResourceRecord::from_loaded_sprite(0x1b, 7, 2, 0);
        assert_eq!(mirrored.divisor, -1);
        assert_eq!(mirrored.loop_word, 0);
    }
}
