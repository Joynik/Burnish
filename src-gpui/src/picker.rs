//! A dialog owns the unsaved HEX string and HSV coordinates, including hue at zero saturation.
use super::*;
use accent::{Palette, RED, hex, parse};
use gpui_kit::component::{
    Colorize, Icon, IconName, WindowExt,
    input::Input,
    slider::{Slider, SliderEvent, SliderState},
};

fn hsv(value: u32) -> [f32; 3] {
    let color: Hsla = rgb(value).into();
    let v = color.l + color.s * color.l.min(1. - color.l);
    let s = if v > 0. { 2. * (1. - color.l / v) } else { 0. };
    [360. * color.h, 100. * s.clamp(0., 1.), 100. * v]
}

fn color([h, s, v]: [f32; 3]) -> Hsla {
    let l = v / 100. * (1. - s / 200.);
    let span = l.min(1. - l);
    let saturation = if span > 0. { (v / 100. - l) / span } else { 0. };
    hsla((h / 360.).fract(), saturation.clamp(0., 1.), l, 1.)
}

impl Workspace {
    fn accept_accents(&mut self, next: accent::Accents, w: &mut Window, c: &mut Cx) {
        let dark = c.theme().is_dark();
        let changed = next.get(dark) != self.accents.get(dark);
        self.accents = next;
        if changed {
            self.apply_theme(w, c);
        }
        self.desk.notice = self.locale.t("Saved", "Сохранено").into();
        c.notify();
    }

    pub fn open_picker(&self, dark: bool, w: &mut Window, c: &mut Cx) {
        let owner = c.weak_entity();
        let l = self.locale;
        let editor = c.new(|cx| Picker::new(owner, l, dark, self.accents.get(dark), w, cx));
        w.open_dialog(c, move |dialog, _, _| {
            let confirm = editor.clone();
            dialog
                .centered()
                .width(px(408.))
                .title(
                    h_flex()
                        .gap_2()
                        .child(Icon::new(if dark { IconName::Moon } else { IconName::Sun }).small())
                        .child(if dark {
                            l.t("Dark theme accent", "Акцент тёмной темы")
                        } else {
                            l.t("Light theme accent", "Акцент светлой темы")
                        }),
                )
                .child(editor.clone())
                .on_ok(move |_, w, c| confirm.update(c, |s, c| s.apply(w, c)))
        });
    }
}

struct Picker {
    owner: WeakEntity<Workspace>,
    locale: Locale,
    dark: bool,
    sliders: [Entity<SliderState>; 3],
    input: Entity<InputState>,
    value: u32,
    _events: Vec<Subscription>,
}

impl Picker {
    fn new(
        owner: WeakEntity<Workspace>,
        locale: Locale,
        dark: bool,
        value: u32,
        w: &mut Window,
        c: &mut Context<Self>,
    ) -> Self {
        let input = c.new(|c| InputState::new(w, c).default_value(hex(value)));
        let coords = hsv(value);
        let sliders = std::array::from_fn(|i| {
            c.new(|_| {
                SliderState::new()
                    .max(if i == 0 { 360. } else { 100. })
                    .default_value(coords[i])
            })
        });
        let mut events = vec![c.subscribe_in(&input, w, |s, field, event, w, c| {
            if matches!(event, InputEvent::Change) {
                let parsed = parse(&field.read(c).value());
                if let Some(value) = parsed {
                    s.set_color(value, w, c);
                }

                c.notify();
            }
        })];
        for slider in &sliders {
            events.push(c.subscribe_in(slider, w, |s, _, event, w, c| {
                if matches!(event, SliderEvent::Change(_)) {
                    let text = color(s.coords(c)).to_hex();
                    if let Some(value) = parse(&text) {
                        s.value = value;
                        s.input.update(c, |input, c| input.set_value(text, w, c));

                        c.notify();
                    }
                }
            }));
        }
        Self {
            owner,
            locale,
            dark,
            sliders,
            input,
            value,
            _events: events,
        }
    }

    fn coords(&self, c: &App) -> [f32; 3] {
        std::array::from_fn(|i| self.sliders[i].read(c).value().end())
    }

    fn set_color(&mut self, value: u32, w: &mut Window, c: &mut Context<Self>) {
        let mut next = hsv(value);
        if next[1] == 0. {
            next[0] = self.coords(c)[0];
        }
        for (slider, v) in self.sliders.iter().zip(next) {
            slider.update(c, |state, c| state.set_value(v, w, c));
        }
        self.value = value;
    }

    fn apply(&mut self, w: &mut Window, c: &mut Context<Self>) -> bool {
        let Some(value) = parse(&self.input.read(c).value()) else {
            return false;
        };
        self.owner
            .update(c, |s, c| {
                let next = s.accents.with(self.dark, value);
                if !s.desk.persistent {
                    s.accept_accents(next, w, c);
                    return;
                }
                s.desk.busy = true;
                c.spawn_in(w, async move |owner, c| {
                    let result = c
                        .background_spawn(async move { next.save(&engine::home()?) })
                        .await;
                    owner
                        .update_in(c, |s, w, c| {
                            s.desk.busy = false;
                            match result {
                                Ok(()) => s.accept_accents(next, w, c),
                                Err(err) => {
                                    s.error = Some(format!(
                                        "{} · {err}",
                                        s.locale.t(
                                            "Could not save accents",
                                            "Не удалось сохранить цвета"
                                        )
                                    ))
                                }
                            }
                            c.notify();
                        })
                        .ok();
                })
                .detach();
                c.notify();
            })
            .is_ok()
    }

    fn track(&self, i: usize, c: &App) -> Div {
        let l = self.locale;
        let [h, s, v] = self.coords(c);
        let (id, label, number) = match i {
            0 => ("accent-hue", l.t("Hue", "Тон"), format!("{h:.0}°")),
            1 => (
                "accent-saturation",
                l.t("Saturation", "Насыщенность"),
                format!("{s:.0}%"),
            ),
            _ => (
                "accent-brightness",
                l.t("Brightness", "Яркость"),
                format!("{v:.0}%"),
            ),
        };
        let track = h_flex()
            .absolute()
            .left_0()
            .right_0()
            .h_2_5()
            .rounded_full()
            .overflow_hidden();
        let ramp = |a: Hsla, b: Hsla| {
            linear_gradient(90., linear_color_stop(a, 0.), linear_color_stop(b, 1.))
        };
        let thumb = accent::ink(if i == 0 {
            color([h, 100., 100.])
        } else {
            color([h, s, v])
        });
        let track = match i {
            0 => track.children((0..6).map(|n| {
                let tone = |index: i32| color([index as f32 * 60., 100., 100.]);
                div().flex_1().h_full().bg(ramp(tone(n), tone(n + 1)))
            })),
            1 => track.bg(ramp(color([h, 0., v]), color([h, 100., v]))),
            _ => track.bg(ramp(color([h, s, 0.]), color([h, s, 100.]))),
        };
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .justify_between()
                    .child(label)
                    .child(hint(number, c)),
            )
            .child(
                h_flex().relative().h_6().child(track).child(
                    div().id(id).flex_1().child(
                        Slider::new(&self.sliders[i])
                            .accessibility_label(label)
                            .w_full()
                            .bg(c.theme().transparent)
                            .text_color(thumb),
                    ),
                ),
            )
    }

    fn preview(&self) -> Div {
        let p = Palette::new(self.value, self.dark);
        let l = self.locale;
        let sample = || {
            h_flex()
                .h_8()
                .rounded_md()
                .px_3()
                .justify_center()
                .font_weight(FontWeight::MEDIUM)
        };
        h_flex()
            .p_3()
            .gap_3()
            .rounded_lg()
            .bg(p.background)
            .child(
                sample()
                    .bg(p.base)
                    .text_color(p.on_base)
                    .border_1()
                    .border_color(p.primary.opacity(0.6))
                    .child(l.level("standard")),
            )
            .child(
                sample()
                    .id("accent-preview")
                    .bg(p.primary.opacity(0.16))
                    .text_color(p.primary)
                    .hover(|s| s.bg(p.hover).text_color(p.foreground))
                    .active(|s| s.bg(p.active).text_color(p.foreground))
                    .gap_1()
                    .child(Icon::new(IconName::Play).small())
                    .child(l.t("Run check", "Проверить")),
            )
            .child(
                sample()
                    .flex_1()
                    .border_2()
                    .border_color(p.primary)
                    .text_color(p.primary)
                    .child(Icon::new(IconName::Search).small()),
            )
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, c: &mut Context<Self>) -> impl IntoElement {
        let l = self.locale;
        let invalid = parse(&self.input.read(c).value()).is_none();
        v_flex()
            .gap_3()
            .text_sm()
            .children((0..3).map(|i| self.track(i, c)))
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        div()
                            .size_6()
                            .rounded_full()
                            .bg(rgb(self.value))
                            .border_1()
                            .border_color(c.theme().foreground.opacity(0.3)),
                    )
                    .child(
                        div().id("accent-hex").flex_1().child(
                            Input::new(&self.input)
                                .aria_label("HEX")
                                .suffix(hint("HEX", c)),
                        ),
                    ),
            )
            .when(invalid, |v| {
                v.child(
                    hint(
                        l.t(
                            "Use six HEX digits, e.g. #F43206",
                            "Введите шесть цифр HEX, например #F43206",
                        ),
                        c,
                    )
                    .text_color(c.theme().danger),
                )
            })
            .child(
                v_flex()
                    .gap_1()
                    .child(hint(l.t("Preview", "Предпросмотр"), c).text_xs())
                    .child(self.preview()),
            )
            .child(
                h_flex()
                    .gap_2()
                    .pt_1()
                    .child(
                        Button::new("accent-reset")
                            .small()
                            .ghost()
                            .h_8()
                            .text_color(c.theme().primary)
                            .label(l.t("Reset", "По умолчанию"))
                            .tooltip(hex(RED))
                            .on_click(c.listener(|s, _, w, c| {
                                s.set_color(RED, w, c);
                                s.input
                                    .update(c, |input, c| input.set_value(hex(RED), w, c));

                                c.notify()
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("accent-cancel")
                            .small()
                            .ghost()
                            .h_8()
                            .label(l.t("Cancel", "Отмена"))
                            .on_click(|_, w, c| w.close_dialog(c)),
                    )
                    .child(
                        Button::new("accent-apply")
                            .small()
                            .primary()
                            .h_8()
                            .px_3()
                            .label(l.t("Apply", "Применить"))
                            .disabled(invalid)
                            .on_click(c.listener(|s, _, w, c| {
                                if s.apply(w, c) {
                                    w.close_dialog(c)
                                }
                            })),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Colorize, color, hex, hsv};

    #[test]
    fn hsv_preserves_exact_hex_including_black_and_achromatic_colors() {
        for v in [
            0, 0xffffff, 0x555555, 0xf43206, 0x030201, 0x16cfbd, 0x0044ff, 0xff00ff,
        ] {
            assert_eq!(color(hsv(v)).to_hex(), hex(v));
        }
    }
}
