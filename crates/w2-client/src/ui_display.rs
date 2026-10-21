//! Presentation-only user choices shared by normal frontend, match and replay.
//! Revisions are settings transactions, never simulation or frame counters.
use w2_ui as ui;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum UiSize {
    #[default]
    Auto,
    Integer(u8),
}
impl UiSize {
    pub(crate) fn policy(self) -> ui::UiScalePolicy {
        match self {
            Self::Auto => ui::UiScalePolicy::Automatic,
            Self::Integer(n) => ui::UiScalePolicy::Integer(n),
        }
    }
    pub(crate) fn validate(self) -> Result<(), String> {
        if matches!(self, Self::Integer(0)) {
            Err("UI size must be Auto or an integer from 1x to 255x.".to_owned())
        } else {
            Ok(())
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum WorldZoom {
    #[default]
    Original,
    MoreLandscape,
    Wide,
}
impl WorldZoom {
    pub(crate) fn factor(self) -> f64 {
        match self {
            Self::Original => 1.0,
            Self::MoreLandscape => 0.75,
            Self::Wide => 0.5,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Selection {
    revision: u64,
    ui_size: UiSize,
    world_zoom: WorldZoom,
}
impl Default for Selection {
    fn default() -> Self {
        Self {
            revision: 1,
            ui_size: UiSize::Auto,
            world_zoom: WorldZoom::Original,
        }
    }
}
impl Selection {
    pub(crate) fn ui_size(self) -> UiSize {
        self.ui_size
    }
    pub(crate) fn world_zoom(self) -> WorldZoom {
        self.world_zoom
    }

    pub(crate) fn changed(self, ui_size: UiSize, world_zoom: WorldZoom) -> Result<Self, String> {
        ui_size.validate()?;
        if (ui_size, world_zoom) == (self.ui_size, self.world_zoom) {
            return Ok(self);
        }
        Ok(Self {
            revision: self
                .revision
                .checked_add(1)
                .ok_or("Display settings revision overflow")?,
            ui_size,
            world_zoom,
        })
    }
    pub(crate) fn publish(self, ctx: &ui::Context) {
        if ctx.ui_scale_policy() != Some(self.ui_size.policy()) {
            ctx.set_ui_scale_policy(self.ui_size.policy());
        }
        ctx.data_mut(|data| data.insert_temp(ui::Id::new("normal-ui-display-choice"), self));
    }
    pub(crate) fn current(ctx: &ui::Context) -> Option<Self> {
        ctx.data(|data| data.get_temp(ui::Id::new("normal-ui-display-choice")))
    }
    pub(crate) fn reference_world_scale(ctx: &ui::Context) -> f64 {
        f64::from(Self::max_integer(ctx))
    }
    pub(crate) fn max_integer(ctx: &ui::Context) -> u8 {
        let ppp = ctx.pixels_per_point();
        let logical = ctx
            .ui_scale_resolution()
            .map(|r| r.logical_size)
            .unwrap_or([ctx.content_rect().width(), ctx.content_rect().height()]);
        let physical =
            logical.map(|value| (value * ppp).round().clamp(1.0, u32::MAX as f32) as u32);
        ui::UiScalePolicy::max_integer(physical).unwrap_or(1)
    }
}
/// Comfort and accessibility choices. Every field is presentation
/// only: none changes simulation, timing, input or what a peer receives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Comfort {
    /// A settings-transaction revision, never a frame or tick counter.
    pub(crate) revision: u64,
    /// No camera shake, follow-camera glide or interpolated motion.
    pub(crate) reduced_motion: bool,
    /// No palette whiteouts or alternating flashes (clock, banners, labels,
    /// triggered mines); each shows its steady state.
    pub(crate) reduce_flashing: bool,
    /// Sound descriptions and match events shown over the match view.
    pub(crate) captions: bool,
    pub(crate) smooth_motion: bool,
    pub(crate) follow_action: bool,
    /// White-on-black modern controls with a thick yellow focus ring. The
    /// original pages keep their own audited palette.
    pub(crate) high_contrast: bool,
    /// Modern (non-original) text size, 100 to 200 percent.
    pub(crate) text_percent: u16,
}
impl Default for Comfort {
    fn default() -> Self {
        Self {
            revision: 1,
            reduced_motion: false,
            reduce_flashing: false,
            captions: false,
            smooth_motion: true,
            follow_action: true,
            high_contrast: false,
            text_percent: 100,
        }
    }
}
impl Comfort {
    pub(crate) const TEXT_PERCENTS: [u16; 5] = [100, 125, 150, 175, 200];

    /// The same choices with a new revision, or `self` when nothing changed.
    pub(crate) fn changed(self, next: Self) -> Result<Self, String> {
        if !Self::TEXT_PERCENTS.contains(&next.text_percent) {
            return Err("Text size must be 100, 125, 150, 175 or 200 percent.".to_owned());
        }
        let same = Self {
            revision: self.revision,
            ..next
        };
        if same == self {
            return Ok(self);
        }
        Ok(Self {
            revision: self
                .revision
                .checked_add(1)
                .ok_or("Comfort settings revision overflow")?,
            ..next
        })
    }
    pub(crate) fn publish(self, ctx: &ui::Context) {
        crate::comfort_flag::set_flashing_reduced(self.reduce_flashing);
        ctx.data_mut(|data| data.insert_temp(ui::Id::new("normal-ui-comfort-choice"), self));
    }
    pub(crate) fn current(ctx: &ui::Context) -> Option<Self> {
        ctx.data(|data| data.get_temp(ui::Id::new("normal-ui-comfort-choice")))
    }
}
