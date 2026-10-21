//! One bounded byte snapshot for all resource families in a Start transaction.
//! The native factory revalidates retained entries before and after reuse.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use w2_assets::{AssetData, AssetError, AssetPath, AssetSource};

pub(super) const MAX_PREPARATION_BYTES: usize = 64 * 1024 * 1024;
pub(super) const MAX_PREPARATION_FILES: usize = 256;
pub(super) type Reads = BTreeMap<String, Result<AssetData, AssetError>>;

pub(super) struct PreparationReads<'a> {
    source: &'a dyn AssetSource,
    reads: RefCell<Reads>,
    bytes: Cell<usize>,
}

impl<'a> PreparationReads<'a> {
    pub(super) fn new(source: &'a dyn AssetSource) -> Self {
        Self::retained(source, Reads::new())
    }

    pub(super) fn retained(source: &'a dyn AssetSource, reads: Reads) -> Self {
        let bytes = reads
            .values()
            .filter_map(|value| value.as_ref().ok())
            .map(|data| data.bytes.len())
            .sum();
        Self {
            source,
            reads: RefCell::new(reads),
            bytes: Cell::new(bytes),
        }
    }

    pub(super) fn into_reads(self) -> Reads {
        self.reads.into_inner()
    }

    pub(super) fn validate(
        source: &w2_assets::NativeDirectory,
        reads: &Reads,
    ) -> Result<(), String> {
        for (path, retained) in reads {
            match (source.validate(path), retained) {
                (Ok(()), Ok(_))
                | (Err(AssetError::Missing { .. }), Err(AssetError::Missing { .. })) => {}
                (Err(error), _) => return Err(error.to_string()),
                _ => return Err(format!("Match resource {path} changed during preparation.")),
            }
        }
        Ok(())
    }
}

impl AssetSource for PreparationReads<'_> {
    fn read(&self, path: &str) -> Result<AssetData, AssetError> {
        let key = AssetPath::parse(path)?.case_key().to_owned();
        if let Some(retained) = self.reads.borrow().get(&key) {
            return retained.clone();
        }
        let result = self.source.read(path);
        if let Ok(data) = &result {
            let bytes = self
                .bytes
                .get()
                .checked_add(data.bytes.len())
                .ok_or(AssetError::AllocationFailed)?;
            if bytes > MAX_PREPARATION_BYTES || self.reads.borrow().len() >= MAX_PREPARATION_FILES {
                return Err(AssetError::IndexLimit {
                    limit: "match preparation cache",
                    path: key,
                });
            }
            self.bytes.set(bytes);
        }
        // Only a real missing optional input is stable; IO/security errors are
        // never hidden by a transaction cache or carried to another attempt.
        if result.is_ok() || matches!(&result, Err(AssetError::Missing { .. })) {
            if self.reads.borrow().len() >= MAX_PREPARATION_FILES {
                return Err(AssetError::IndexLimit {
                    limit: "match preparation cache",
                    path: key,
                });
            }
            self.reads.borrow_mut().insert(key, result.clone());
        }
        result
    }
}
