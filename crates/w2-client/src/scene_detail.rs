//! A user presentation choice shared by normal and replay views in one UI context.
//! Revisions count accepted settings changes, never draws, work ticks or time.
use w2_ui as ui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Selection {
    revision: u64,
    detail: u8,
}

impl Default for Selection {
    fn default() -> Self {
        // Original dialog195 missing-profile fallback.
        Self {
            revision: 1,
            detail: 3,
        }
    }
}

impl Selection {
    pub(crate) fn new(revision: u64, detail: u8) -> Result<Self, String> {
        if detail > 5 {
            return Err("Video detail must be between 0 and 5.".to_owned());
        }
        Ok(Self { revision, detail })
    }

    pub(crate) fn detail(self) -> u8 {
        self.detail
    }

    pub(crate) fn changed(self, detail: u8) -> Result<Self, String> {
        Self::new(
            self.revision
                .checked_add(1)
                .ok_or("Video settings revision overflow")?,
            detail,
        )
    }

    pub(crate) fn publish(self, ctx: &ui::Context) {
        ctx.data_mut(|data| data.insert_temp(ui::Id::new("normal-video-detail-choice"), self));
    }

    pub(crate) fn current(ctx: &ui::Context) -> Option<Self> {
        ctx.data(|data| data.get_temp(ui::Id::new("normal-video-detail-choice")))
    }
}
