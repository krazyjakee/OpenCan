//! One presentation-only policy for the original 640x480 frontend surface.
//! Physical output, OS DPI and an explicit user choice are inputs. There is no
//! simulation, host clock, camera or independent per-layer transform here.

pub const ORIGINAL_UI_SIZE: [f32; 2] = [636.0, 431.0];
///The whole recovered match surface also bounds dialogs/HUD aroundthat canvas.
pub const ORIGINAL_SURFACE_SIZE: [f32; 2] = [640.0, 480.0];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UiScalePolicy {
    ///Largest fitting whole source-pixel factor; sub-reference surfaces retain 1x.
    #[default]
    Automatic,
    ///Percentage of the OS logical scale (100,150,200 are ordinary choices).
    Percent(u16),
    ///A source-pixel factor, independent of OS DPI; capped to a fitting whole factor.
    Integer(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiScaleResolution {
    pub requested_pixels_per_point: f32,
    pub pixels_per_point: f32,
    pub fit_limited: bool,
    pub logical_size: [f32; 2],
}

impl UiScalePolicy {
    /// Largest complete640x480 integer factor. A sub-reference window retains
    ///1x rather than introducing fractional art; its existing scroll owners
    ///remain responsible for the smaller available surface.
    pub fn max_integer(physical: [u32; 2]) -> Option<u8> {
        if physical.contains(&0) {
            return None;
        }
        Some(
            (physical[0] / 640)
                .min(physical[1] / 480)
                .clamp(1, u32::from(u8::MAX)) as u8,
        )
    }

    ///Resolve once for the entire native surface before pointer conversion,
    ///layout, clipping, text rasterization and GPU screen uniforms. A request
    ///larger than the complete original composition is visibly fit-limited;
    ///no modal or essential action is silently placed outside the viewport.
    pub fn resolve(self, physical: [u32; 2], native_dpi: f32) -> Option<UiScaleResolution> {
        if physical.contains(&0) || !native_dpi.is_finite() || native_dpi <= 0.0 {
            return None;
        }
        let width = physical[0] as f32;
        let height = physical[1] as f32;
        let fit = (width / ORIGINAL_SURFACE_SIZE[0]).min(height / ORIGINAL_SURFACE_SIZE[1]);
        let requested = match self {
            Self::Automatic => fit.floor().max(1.0),
            Self::Percent(percent @ 50..=300) => native_dpi * f32::from(percent) / 100.0,
            Self::Percent(_) => return None,
            Self::Integer(0) => return None,
            Self::Integer(factor) => f32::from(factor),
        };
        let applied = match self {
            Self::Automatic | Self::Integer(_) => {
                requested.min(f32::from(Self::max_integer(physical)?))
            }
            Self::Percent(_) => requested.min(fit),
        };
        if !applied.is_finite() || applied <= 0.0 {
            return None;
        }
        Some(UiScaleResolution {
            requested_pixels_per_point: requested,
            pixels_per_point: applied,
            fit_limited: applied < requested || fit < 1.0,
            logical_size: [width / applied, height / applied],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native1440p_automatic_and_explicit_percent_have_one_complete_composition() {
        let auto = UiScalePolicy::Automatic.resolve([2560, 1440], 1.0).unwrap();
        assert_eq!(auto.pixels_per_point, 3.0);
        assert!(!auto.fit_limited);
        assert_eq!(
            ORIGINAL_UI_SIZE.map(|side| side * auto.pixels_per_point),
            [1908.0, 1293.0]
        );
        for (percent, expected) in [(100, 1.0), (150, 1.5), (200, 2.0)] {
            let resolved = UiScalePolicy::Percent(percent)
                .resolve([2560, 1440], 1.0)
                .unwrap();
            assert_eq!(resolved.pixels_per_point, expected);
            assert!(!resolved.fit_limited);
        }
        assert_eq!(
            UiScalePolicy::Automatic
                .resolve([640, 480], 1.0)
                .unwrap()
                .pixels_per_point,
            1.0
        );
    }
    #[test]
    fn dpi_requests_resize_and_odd_aspects_never_clip_original_canvas_or_make_nonfinite_inputs() {
        for physical in [
            [640, 480],
            [800, 600],
            [1280, 800],
            [2560, 1440],
            [2559, 1365],
            [480, 360],
        ] {
            for dpi in [1.0, 1.5, 2.0] {
                for policy in [
                    UiScalePolicy::Automatic,
                    UiScalePolicy::Percent(100),
                    UiScalePolicy::Percent(150),
                    UiScalePolicy::Percent(200),
                ] {
                    let result = policy.resolve(physical, dpi).unwrap();
                    if physical[0] >= 640 && physical[1] >= 480
                        || matches!(policy, UiScalePolicy::Percent(_))
                    {
                        assert!(result.logical_size[0] + 0.001 >= ORIGINAL_SURFACE_SIZE[0]);
                        assert!(result.logical_size[1] + 0.001 >= ORIGINAL_SURFACE_SIZE[1]);
                    } else {
                        assert_eq!(result.pixels_per_point, 1.0);
                    }
                    assert!(result.pixels_per_point <= result.requested_pixels_per_point);
                    assert_eq!(
                        result.fit_limited,
                        result.pixels_per_point < result.requested_pixels_per_point
                            || physical[0] < 640
                            || physical[1] < 480
                    );
                }
            }
        }
        assert!(UiScalePolicy::Automatic.resolve([0, 480], 1.0).is_none());
        for dpi in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(UiScalePolicy::Automatic.resolve([640, 480], dpi).is_none());
        }
        assert!(UiScalePolicy::Percent(0).resolve([640, 480], 1.0).is_none());
        assert!(
            UiScalePolicy::Percent(301)
                .resolve([640, 480], 1.0)
                .is_none()
        );
    }
}

///Queued pointer positions were converted with the preceding pass's scale.
///A resize/scale request reprojects those same physical positions once before
///input dispatch. Keyboard/text/focus/AccessKit events retain their identity.
pub(crate) fn reproject_queued_pointer_input(
    input: &mut crate::RawInput,
    previous: f32,
    current: f32,
) {
    if !previous.is_finite()
        || !current.is_finite()
        || previous <= 0.0
        || current <= 0.0
        || previous == current
    {
        return;
    }
    let ratio = previous / current;
    for event in &mut input.events {
        match event {
            crate::Event::PointerMoved(pos) | crate::Event::PointerButton { pos, .. } => {
                *pos = crate::pos2(pos.x * ratio, pos.y * ratio);
            }
            crate::Event::MouseWheel {
                unit: crate::MouseWheelUnit::Point,
                delta,
                ..
            } => {
                *delta = *delta * ratio;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod pointer_tests {
    use super::*;
    use crate::{
        Event, Key, Modifiers, MouseWheelUnit, PointerButton, RawInput, TouchPhase, pos2, vec2,
    };
    #[test]
    fn queued_physical_click_and_point_scroll_follow_the_same_new_pass_transform() {
        let key = Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut input = RawInput {
            events: vec![
                Event::PointerMoved(pos2(900.0, 300.0)),
                Event::PointerButton {
                    pos: pos2(900.0, 300.0),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(6.0, 12.0),
                    modifiers: Modifiers::NONE,
                    phase: TouchPhase::Move,
                },
                Event::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    delta: vec2(0.0, 2.0),
                    modifiers: Modifiers::NONE,
                    phase: TouchPhase::Move,
                },
                key,
                Event::Text("Player 2".to_owned()),
                Event::WindowFocused(false),
            ],
            ..RawInput::default()
        };
        reproject_queued_pointer_input(&mut input, 1.0, 3.0);
        assert!(matches!(input.events[0],Event::PointerMoved(p) if p==pos2(300.0,100.0)));
        assert!(
            matches!(input.events[1],Event::PointerButton {pos,pressed:true,..} if pos==pos2(300.0,100.0))
        );
        assert!(matches!(input.events[2],Event::MouseWheel {delta,..} if delta==vec2(2.0,4.0)));
        assert!(matches!(input.events[3],Event::MouseWheel {delta,..} if delta==vec2(0.0,2.0)));
        assert!(matches!(
            input.events[4],
            Event::Key {
                key: Key::Enter,
                pressed: true,
                ..
            }
        ));
        assert!(matches!(&input.events[5],Event::Text(text) if text=="Player 2"));
        assert!(matches!(input.events[6], Event::WindowFocused(false)));
    }
}
