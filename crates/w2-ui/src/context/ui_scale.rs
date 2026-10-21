//! Native opt-in scale binding. One immutable scale applies to a whole pass.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) struct ScaleBinding {
    requested: UiScalePolicy,
    active: UiScalePolicy,
    physical: [u32; 2],
    resolution: Option<UiScaleResolution>,
}

impl Context {
    ///Request a policy for the next native pass. A mid-frame settings action
    ///never changes the transform of already laid-out controls or world layers.
    pub fn set_ui_scale_policy(&self, policy: UiScalePolicy) -> bool {
        if matches!(policy,UiScalePolicy::Percent(percent) if !(50..=300).contains(&percent))
            || matches!(policy, UiScalePolicy::Integer(0))
        {
            return false;
        }
        let mut binding = lock(&self.0.ui_scale);
        if let Some(binding) = binding.as_mut() {
            binding.requested = policy;
        } else {
            *binding = Some(ScaleBinding {
                requested: policy,
                active: policy,
                physical: [0, 0],
                resolution: None,
            });
        }
        drop(binding);
        self.request_repaint();
        true
    }

    pub fn ui_scale_policy(&self) -> Option<UiScalePolicy> {
        lock(&self.0.ui_scale).map(|binding| binding.requested)
    }

    pub fn ui_scale_resolution(&self) -> Option<UiScaleResolution> {
        lock(&self.0.ui_scale).and_then(|binding| binding.resolution)
    }

    ///The native adapter calls this once BEFORE converting physical pointer
    ///coordinates, deriving RawInput.screen_rect or sampling logic for a frame.
    ///Headless/embedded contexts keep their explicit existing zoom until opt-in.
    pub fn begin_ui_scale_surface(&self, physical: [u32; 2]) {
        let native = self.native_pixels_per_point().unwrap_or(1.0);
        if let Some(binding) = lock(&self.0.ui_scale).as_mut() {
            binding.physical = physical;
            binding.active = binding.requested;
            binding.resolution = binding.active.resolve(physical, native);
        }
    }

    pub(super) fn bound_ui_pixels_per_point(&self) -> Option<f32> {
        lock(&self.0.ui_scale)
            .and_then(|binding| binding.resolution)
            .map(|resolved| resolved.pixels_per_point)
    }

    ///Bridge the existing zoom API without changing its non-native semantics.
    pub(super) fn request_bound_zoom(&self, value: f32) {
        let percent = (value * 100.0).round();
        if (50.0..=300.0).contains(&percent)
            && let Some(binding) = lock(&self.0.ui_scale).as_mut()
        {
            binding.requested = match binding.requested {
                UiScalePolicy::Automatic | UiScalePolicy::Integer(_) => {
                    UiScalePolicy::Integer(value.round().clamp(1.0, f32::from(u8::MAX)) as u8)
                }
                UiScalePolicy::Percent(_) => UiScalePolicy::Percent(percent as u16),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_and_resize_switch_one_pass_atomically_without_changing_focus_or_input() {
        let context = Context::default();
        context.set_pixels_per_point(1.0);
        assert_eq!(context.pixels_per_point(), 1.0);
        let focused = Id::new("retained-original-ui-action");
        context.memory_mut(|memory| memory.request_focus(focused));
        context.set_ui_scale_policy(UiScalePolicy::Automatic);
        context.begin_ui_scale_surface([2560, 1440]);
        assert_eq!(context.pixels_per_point(), 3.0);
        assert!(context.set_ui_scale_policy(UiScalePolicy::Percent(150)));
        assert_eq!(
            context.pixels_per_point(),
            3.0,
            "same pass must retain its earlier input/layout transform"
        );
        context.begin_ui_scale_surface([2560, 1440]);
        assert_eq!(context.pixels_per_point(), 1.5);
        assert_eq!(context.memory(|memory| memory.focused()), Some(focused));
        context.begin_ui_scale_surface([640, 480]);
        assert_eq!(context.pixels_per_point(), 1.0);
        assert!(context.ui_scale_resolution().unwrap().fit_limited);
        assert_eq!(context.memory(|memory| memory.focused()), Some(focused));
        assert!(!context.set_ui_scale_policy(UiScalePolicy::Percent(0)));
    }
    #[test]
    fn os_dpi_and_legacy_zoom_keep_their_explicit_owners_until_native_policy_is_bound() {
        let context = Context::default();
        context.set_pixels_per_point(2.0);
        context.set_zoom_factor(1.5);
        assert_eq!(context.pixels_per_point(), 3.0);
        assert_eq!(context.native_pixels_per_point(), Some(2.0));
        context.set_ui_scale_policy(UiScalePolicy::Automatic);
        context.begin_ui_scale_surface([2560, 1440]);
        assert_eq!(context.pixels_per_point(), 3.0);
        context.set_zoom_factor(1.0);
        assert_eq!(context.pixels_per_point(), 3.0);
        context.begin_ui_scale_surface([2560, 1440]);
        assert_eq!(context.pixels_per_point(), 1.0);
        assert_eq!(context.ui_scale_policy(), Some(UiScalePolicy::Integer(1)));
        assert_eq!(context.native_pixels_per_point(), Some(2.0));
    }
}
