//! Numeric sliders and drag values.
use super::*;

pub trait Numeric: Copy + PartialEq + PartialOrd + ToString {
    fn to_f64(self) -> f64;
    fn from_f64(value: f64) -> Self;
    const INTEGRAL: bool;
}
macro_rules! number { ($($ty:ty),*) => { $(impl Numeric for $ty { fn to_f64(self) -> f64 { self as f64 } fn from_f64(v: f64) -> Self { v.round().clamp(<$ty>::MIN as f64, <$ty>::MAX as f64) as Self } const INTEGRAL: bool = true; })* }; }
number!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);
impl Numeric for f32 {
    fn to_f64(self) -> f64 {
        self as f64
    }
    fn from_f64(v: f64) -> Self {
        v as Self
    }
    const INTEGRAL: bool = false;
}
impl Numeric for f64 {
    fn to_f64(self) -> f64 {
        self
    }
    fn from_f64(v: f64) -> Self {
        v
    }
    const INTEGRAL: bool = false;
}
#[derive(Clone, Copy, Default)]
pub enum SliderClamping {
    Never,
    #[default]
    Always,
    Edits,
}
pub struct Slider<'a, T> {
    value: &'a mut T,
    range: RangeInclusive<T>,
    text: String,
    logarithmic: bool,
    show_value: bool,
    clamping: SliderClamping,
}
/// Apply accessible increment, decrement and finite set-value requests.
fn consume_numeric_actions(ui: &mut Ui, id: Id, step: f64, value: &mut f64) -> bool {
    let mut edited = false;
    ui.input_mut(|i| {
        i.consume_accesskit_action_requests(id, |request| {
            match request.action {
                accesskit::Action::Increment => *value += step,
                accesskit::Action::Decrement => *value -= step,
                accesskit::Action::SetValue => match request.data.as_ref() {
                    Some(accesskit::ActionData::NumericValue(number)) if number.is_finite() => {
                        *value = *number;
                    }
                    _ => return true,
                },
                _ => return false,
            }
            edited = true;
            true
        })
    });
    edited
}

impl<'a, T: Numeric> Slider<'a, T> {
    pub fn new(value: &'a mut T, range: RangeInclusive<T>) -> Self {
        Self {
            value,
            range,
            text: String::new(),
            logarithmic: false,
            show_value: true,
            clamping: SliderClamping::Always,
        }
    }
    pub fn text(mut self, text: impl ToString) -> Self {
        self.text = text.to_string();
        self
    }
    pub fn logarithmic(mut self, logarithmic: bool) -> Self {
        self.logarithmic = logarithmic;
        self
    }
    pub fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }
    pub fn clamping(mut self, clamping: SliderClamping) -> Self {
        self.clamping = clamping;
        self
    }
}
impl<T: Numeric> Widget for Slider<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let min = self.range.start().to_f64();
        let max = self.range.end().to_f64();
        let old = *self.value;
        let width = ui
            .spacing()
            .slider_width
            .min(ui.available_width())
            .max(20.0);
        let (rect, mut response) = ui.allocate_exact_size(
            vec2(width, ui.spacing().interact_size.y),
            Sense::click_and_drag(),
        );
        let mut value = old.to_f64();
        let mut edited = false;
        if response.enabled() {
            let step = if T::INTEGRAL {
                1.0
            } else {
                (max - min) / 100.0
            };
            edited = consume_numeric_actions(ui, response.id, step, &mut value);
        }
        if response.enabled()
            && (response.clicked() || response.dragged() || response.is_pointer_button_down_on())
            && let Some(pos) = response.interact_pointer_pos()
        {
            let t = ((pos.x - rect.min.x) / rect.width()).clamp(0.0, 1.0) as f64;
            value = if self.logarithmic && min > 0.0 && max > 0.0 {
                (min.ln() + (max.ln() - min.ln()) * t).exp()
            } else {
                min + (max - min) * t
            };
            edited = true;
            response.request_focus();
        }
        if response.has_focus() && response.enabled() {
            let step = if T::INTEGRAL {
                1.0
            } else {
                (max - min) / 100.0
            };
            ui.input_mut(|i| {
                if i.consume_key(Modifiers::NONE, Key::ArrowLeft)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown)
                {
                    value -= step;
                    edited = true;
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowRight)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp)
                {
                    value += step;
                    edited = true;
                }
                if i.consume_key(Modifiers::NONE, Key::Home) {
                    value = min;
                    edited = true;
                }
                if i.consume_key(Modifiers::NONE, Key::End) {
                    value = max;
                    edited = true;
                }
            });
        }
        // Imported scheme words can lie outside the editor's suggested range.
        // Merely displaying or focusing one must preserve the original word.
        if edited {
            *self.value = T::from_f64(if matches!(self.clamping, SliderClamping::Never) {
                value
            } else {
                value.clamp(min, max)
            });
        }
        if *self.value != old {
            response.mark_changed();
        }
        let t = if max == min {
            0.0
        } else {
            ((*self.value).to_f64() - min) / (max - min)
        } as f32;
        paint_trackbar(ui, &response, rect, t.clamp(0.0, 1.0));
        let caption = if self.show_value {
            format!("{} {}", self.text, self.value.to_string())
        } else {
            self.text.clone()
        };
        if !caption.trim().is_empty() {
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                caption,
                FontId::proportional(12.0),
                ui.visuals().text_color(),
            );
        }
        response
            .widget_info(|| WidgetInfo::slider(response.enabled(), self.value.to_f64(), self.text));
        ui.ctx().accesskit_node_builder(response.id, |n| {
            n.set_min_numeric_value(min);
            n.set_max_numeric_value(max);
            n.set_numeric_value_step(if T::INTEGRAL {
                1.0
            } else {
                (max - min) / 100.0
            });
            n.add_action(accesskit::Action::Increment);
            n.add_action(accesskit::Action::Decrement);
            n.add_action(accesskit::Action::SetValue);
        });
        response
    }
}

pub struct DragValue<'a, T> {
    value: &'a mut T,
    range: Option<RangeInclusive<T>>,
    clamp: bool,
    speed: f64,
    prefix: String,
    hexadecimal: Option<(usize, bool, bool)>,
}
impl<'a, T: Numeric> DragValue<'a, T> {
    pub fn new(value: &'a mut T) -> Self {
        Self {
            value,
            range: None,
            clamp: true,
            speed: 1.0,
            prefix: String::new(),
            hexadecimal: None,
        }
    }
    pub fn range(mut self, range: RangeInclusive<T>) -> Self {
        self.range = Some(range);
        self
    }
    pub fn clamp_existing_to_range(mut self, clamp: bool) -> Self {
        self.clamp = clamp;
        self
    }
    pub fn speed(mut self, speed: impl Into<f64>) -> Self {
        self.speed = speed.into();
        self
    }
    pub fn prefix(mut self, prefix: impl ToString) -> Self {
        self.prefix = prefix.to_string();
        self
    }
    pub fn suffix(self, _: impl ToString) -> Self {
        self
    }
    pub fn hexadecimal(mut self, digits: usize, twos_complement: bool, upper: bool) -> Self {
        self.hexadecimal = Some((digits, twos_complement, upper));
        self
    }
}
impl<T: Numeric> Widget for DragValue<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let old = *self.value;
        let id = ui.next_auto_id();
        let draft_id = id.with("numeric-draft");
        let focused = ui.ctx().memory(|m| m.focused() == Some(id));
        let enabled = ui.is_enabled()
            && ui.ctx().memory(|memory| {
                memory
                    .top_modal_layer()
                    .is_none_or(|layer| layer == ui.layer_id())
            });
        let mut value = old.to_f64();
        let mut edited = false;
        if enabled {
            edited = consume_numeric_actions(ui, id, self.speed, &mut value);
        }
        if focused && enabled {
            ui.input_mut(|i| {
                if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    value += self.speed;
                    edited = true;
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    value -= self.speed;
                    edited = true;
                }
            });
        }
        let canonical = if let Some((digits, _, upper)) = self.hexadecimal {
            if upper {
                format!("{:0digits$X}", value as u64)
            } else {
                format!("{:0digits$x}", value as u64)
            }
        } else {
            T::from_f64(value).to_string()
        };
        let mut text = if focused && value == old.to_f64() {
            ui.ctx()
                .data(|d| d.get_temp::<String>(draft_id))
                .unwrap_or(canonical)
        } else {
            canonical
        };
        let mut response = TextEdit::singleline(&mut text).desired_width(100.0).ui(ui);
        if response.changed() {
            if self.hexadecimal.is_some() {
                if let Ok(parsed) = u64::from_str_radix(text.trim().trim_start_matches("0x"), 16) {
                    value = parsed as f64;
                    edited = true;
                }
            } else if let Ok(parsed) = text.trim().parse::<f64>()
                && parsed.is_finite()
            {
                value = parsed;
                edited = true;
            }
        }
        if response.enabled() && response.dragged() && !response.drag_started() {
            value += f64::from(response.drag_delta().x) * self.speed;
            edited = true;
        }
        let range = self
            .range
            .as_ref()
            .map(|range| (range.start().to_f64(), range.end().to_f64()));
        if let Some((minimum, maximum)) = range
            && edited
            && (self.clamp || value != old.to_f64())
        {
            value = value.clamp(minimum, maximum);
        }
        if edited {
            *self.value = T::from_f64(value);
        }
        response.changed = *self.value != old;
        ui.ctx().data_mut(|d| d.insert_temp(draft_id, text));
        response.widget_info(|| {
            let mut info = WidgetInfo::drag_value(response.enabled(), self.value.to_f64());
            if !self.prefix.is_empty() {
                info.label = Some(self.prefix);
            }
            info
        });
        ui.ctx().accesskit_node_builder(response.id, |n| {
            n.add_action(accesskit::Action::Increment);
            n.add_action(accesskit::Action::Decrement);
            n.add_action(accesskit::Action::SetValue);
            n.set_numeric_value_step(self.speed);
            if let Some((minimum, maximum)) = range {
                n.set_min_numeric_value(minimum);
                n.set_max_numeric_value(maximum);
            }
        });
        response
    }
}
