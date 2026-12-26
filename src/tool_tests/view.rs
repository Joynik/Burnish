use super::*;
use gpui_kit::component::{Icon, IconName as I};

const STATUSES: [StepStatus; 6] = [
    StepStatus::Passed,
    StepStatus::Findings,
    StepStatus::ParseFailed,
    StepStatus::Partial,
    StepStatus::Failed,
    StepStatus::TimedOut,
];

fn status(s: StepStatus, l: Locale) -> &'static str {
    match s {
        StepStatus::Passed => l.t("Clean", "Без замечаний"),
        StepStatus::Findings => l.t("Findings", "Есть замечания"),
        StepStatus::TimedOut => l.t("Timeout", "Тайм-аут"),
        StepStatus::Failed => l.t("Command failed", "Ошибка команды"),
        _ => l.status(s),
    }
}
fn severity(key: &str, l: Locale) -> String {
    match key {
        "error" => l.t("Error", "Ошибка"),
        "warning" => l.t("Warning", "Предупреждение"),
        "info" => l.t("Info", "Информация"),
        "" => l.t("Any", "Любой"),
        other => other,
    }
    .to_owned()
}
fn event(event: Event, l: Locale) -> String {
    match event {
        Event::Timeout => l.t("Timeout", "Тайм-аут").into(),
        Event::Exit(code) => format!("{} {code}", l.t("Exit code", "Код выхода")),
    }
}
fn badge(result: Option<bool>, l: Locale, c: &Cx) -> Div {
    let (icon, label, color) = match result {
        Some(true) => (I::Check, l.t("Passed", "Пройден"), c.theme().success),
        Some(false) => (
            I::CircleAlert,
            l.t("Mismatch", "Расхождение"),
            c.theme().danger,
        ),
        None => (
            I::Info,
            l.t("Not checked", "Не проверен"),
            c.theme().muted_foreground,
        ),
    };
    h_flex()
        .gap_1()
        .text_color(color)
        .child(Icon::new(icon).small())
        .child(label)
}

type Field = (&'static str, &'static str, Option<String>, Option<String>);
fn fields(expected: &Expected, got: &Expected, l: Locale) -> [Field; 4] {
    let count = |v: Option<usize>| v.map(|n| n.to_string());
    let mut before = expected.severity.as_deref().map(|s| severity(s, l));
    let mut after = got.severity.as_deref().map(|s| severity(s, l));
    // A custom severity may be identical to the translated built-in label.
    if expected.severity != got.severity && before == after {
        before.clone_from(&expected.severity);
        after.clone_from(&got.severity);
    }
    [
        (
            "status",
            l.t("Status", "Статус"),
            Some(status(expected.status, l).into()),
            Some(status(got.status, l).into()),
        ),
        (
            "count",
            l.t("Findings", "Замечания"),
            count(expected.count),
            count(got.count),
        ),
        (
            "rule",
            l.t("Rule", "Правило"),
            expected.rule.clone(),
            got.rule.clone(),
        ),
        ("severity", l.t("Severity", "Уровень"), before, after),
    ]
}
fn differences(expected: &Expected, got: &Expected, raw: bool, l: Locale, c: &Cx) -> Div {
    let mut rows = v_flex().gap_1().text_sm();
    let pair = raw.then(|| (json!(expected), json!(got)));
    for (key, label, before, after) in fields(expected, got, l) {
        let Some(want) = before else { continue };
        if after.as_ref() == Some(&want) {
            continue;
        }
        if let Some((x, y)) = &pair {
            let row = |text: String, color: Hsla| {
                div()
                    .px_2()
                    .bg(color.opacity(0.10))
                    .text_color(color)
                    .child(text)
            };
            rows = rows
                .child(row(format!("−  {key:?}: {}", x[key]), c.theme().success))
                .child(row(format!("+  {key:?}: {}", y[key]), c.theme().danger));
        } else {
            rows = rows.child(
                h_flex()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .bg(c.theme().danger.opacity(0.1))
                    .child(div().text_color(c.theme().danger).child(label))
                    .child(hint(l.t("Expected", "Ожидалось"), c))
                    .child(div().min_w_0().truncate().child(want))
                    .child("→")
                    .child(hint(l.t("Actual", "Получено"), c))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(after.unwrap_or_else(|| "—".into())),
                    ),
            );
        }
    }
    rows
}
fn comparison(expected: &Expected, got: &Expected, l: Locale, c: &Cx) -> Div {
    let mut table = v_flex()
        .border_1()
        .border_color(c.theme().border)
        .rounded_lg()
        .overflow_hidden()
        .bg(c.theme().background);
    let line = |label: String, a: String, b: String| {
        h_flex()
            .px_2()
            .py_1()
            .gap_1()
            .child(div().w(px(86.)).truncate().child(label))
            .child(div().flex_1().min_w_0().child(a))
            .child(div().flex_1().min_w_0().child(b))
    };
    table = table.child(
        line(
            l.t("Field", "Поле").into(),
            l.t("Expected", "Ожидалось").into(),
            l.t("Actual", "Получено").into(),
        )
        .text_xs()
        .bg(c.theme().muted)
        .text_color(c.theme().muted_foreground),
    );
    for (_, name, before, after) in fields(expected, got, l) {
        if let Some(value) = before {
            let changed = after.as_ref() != Some(&value);
            table = table.child(
                line(name.into(), value, after.unwrap_or_else(|| "—".into()))
                    .border_t_1()
                    .border_color(c.theme().border)
                    .when(changed, |v| {
                        v.bg(c.theme().danger.opacity(0.1))
                            .text_color(c.theme().danger)
                    }),
            );
        }
    }
    table
}
fn offline(l: Locale, c: &Cx) -> Div {
    h_flex()
        .gap_1()
        .text_color(c.theme().muted_foreground)
        .text_xs()
        .child(Icon::new(I::Info).small())
        .child(l.t("No command runs", "Без запуска команды"))
}
fn menu(label: impl Into<SharedString>, id: &'static str) -> Button {
    Button::new(id)
        .small()
        .outline()
        .h_8()
        .icon(I::ChevronDown)
        .label(label)
}

impl Workspace {
    fn primary_test(&self, b: Button, c: &Cx) -> Button {
        let base = rgb(self.accents.get(c.theme().is_dark())).into();
        b.primary()
            .bg(base)
            .text_color(accent::ink(base))
            .disabled(self.desk.busy || self.desk.confirm.is_some())
    }
    fn tests_back(&self, editor: bool, c: &Cx) -> Button {
        let l = self.locale;
        act(
            "case-back",
            if editor {
                l.t("Tests", "Тесты")
            } else {
                l.t("Tool editor", "Конструктор")
            },
            c,
            |s, w, c| s.back_tests(w, c),
        )
        .ghost()
        .icon(I::ArrowLeft)
    }
    fn test_suite(&self, b: &Book, c: &Cx) -> Div {
        let l = self.locale;
        let mut header = line()
            .p_2()
            .bg(c.theme().sidebar)
            .child(self.tests_back(false, c))
            .child(
                Icon::new(I::ChevronRight)
                    .small()
                    .text_color(c.theme().muted_foreground),
            )
            .child(div().max_w_32().truncate().child(b.id.clone()))
            .child(div().flex_1())
            .child(
                act(
                    "case-new",
                    l.t("New test", "Новый тест"),
                    c,
                    |s, w, c| {
                        if let Some(b) = &s.desk.book {
                            let name =
                                format!("{} {}", s.locale.t("Test", "Тест"), b.tests.len() + 1);
                            s.edit_case(
                                None,
                                clean(name, b.tool.parser.format == "json"),
                                false,
                                w,
                                c,
                            );
                        }
                    },
                )
                .icon(I::Plus),
            );
        if !b.tests.is_empty() {
            header = header.child(
                self.primary_test(
                    act(
                        "case-run-all",
                        l.t("Check all", "Проверить все"),
                        c,
                        |s, w, c| s.run_cases(true, w, c),
                    )
                    .icon(I::Play),
                    c,
                ),
            );
        }
        let surface = v_flex()
            .border_1()
            .border_color(c.theme().border)
            .rounded_xl()
            .overflow_hidden()
            .child(header);
        if b.tests.is_empty() {
            let mut empty = stack()
                .p_5()
                .child(title(l.t("No saved tests", "Пока нет тестов")))
                .child(hint(
                    l.t(
                        "Save a sample and the result you expect from this parser.",
                        "Сохраните пример вывода и результат, который ожидаете от этого парсера.",
                    ),
                    c,
                ));
            if b.tool.parser.format == "json" {
                let add = act(
                    "case-examples",
                    l.t("Add 6 JSON examples", "Добавить 6 примеров JSON"),
                    c,
                    |s, w, c| s.replace_cases(examples(s.locale), 1, w, c),
                );
                empty = empty.child(line().child(add));
            }
            return surface.child(empty.child(offline(l, c)));
        }
        let mut list = v_flex();
        let mut passed = 0;
        for (i, test) in b.tests.iter().enumerate() {
            let active = i == b.selected;
            let result = b.results[i].as_ref().map(|got| test.expected.matches(got));
            passed += usize::from(result == Some(true));
            let (icon, color, tag) = match result {
                Some(true) => (I::Check, c.theme().success, l.t("Passed", "Пройден")),
                Some(false) => (
                    I::CircleAlert,
                    c.theme().danger,
                    l.t("Mismatch", "Расхождение"),
                ),
                None => (
                    I::Info,
                    c.theme().muted_foreground,
                    l.t("Not checked", "Не проверен"),
                ),
            };
            let description = format!("{} · {tag}", test.name);
            list = list.child(
                h_flex()
                    .h_11()
                    .border_t_1()
                    .border_color(c.theme().border)
                    .when(active, |v| v.bg(c.theme().primary.opacity(0.13)))
                    .child(
                        div()
                            .w(px(3.))
                            .h_full()
                            .when(active, |v| v.bg(c.theme().primary)),
                    )
                    .child(
                        Button::new(SharedString::from(format!("case-row-{i}")))
                            .small()
                            .ghost()
                            .h_full()
                            .flex_1()
                            .min_w_0()
                            .accessibility_label(description.clone())
                            .tooltip(description)
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_2()
                                    .child(Icon::new(icon).small().text_color(color))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .when(active, |v| v.text_color(c.theme().primary))
                                            .child(test.name.clone()),
                                    )
                                    .child(
                                        Icon::new(I::ChevronRight)
                                            .small()
                                            .text_color(c.theme().muted_foreground),
                                    ),
                            )
                            .disabled(self.desk.busy || self.desk.confirm.is_some())
                            .on_click(c.listener(move |s, _, _, c| {
                                if let Some(b) = &mut s.desk.book {
                                    b.selected = i;
                                }
                                c.notify()
                            })),
                    ),
            );
        }
        let tested = b.results.iter().flatten().count();
        let summary = if tested == b.tests.len() {
            format!(
                "{} {passed} {} {tested}",
                l.t("Passed", "Пройдено"),
                l.t("of", "из")
            )
        } else {
            format!(
                "{} {tested} / {}",
                l.t("Checked", "Проверено"),
                b.tests.len()
            )
        };
        surface
            .child(
                h_flex()
                    .items_start()
                    .border_t_1()
                    .border_color(c.theme().border)
                    .child(
                        div()
                            .w(px(215.))
                            .max_h(px(310.))
                            .child(list)
                            .overflow_y_scrollbar()
                            .id("case-rows"),
                    )
                    .child(self.inspect_test(b, c)),
            )
            .child(
                h_flex()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .border_t_1()
                    .border_color(c.theme().border)
                    .child(offline(l, c))
                    .child(div().flex_1())
                    .child(summary),
            )
    }
    fn inspect_test(&self, b: &Book, c: &Cx) -> Div {
        let l = self.locale;
        let i = b.selected;
        let t = &b.tests[i];
        let got = b.results[i].as_ref();
        let stream = if b.tool.stream == "stderr" {
            "stderr"
        } else {
            "stdout"
        };
        stack()
            .flex_1()
            .min_w_0()
            .min_h(px(264.))
            .p_3()
            .bg(c.theme().sidebar)
            .border_l_1()
            .border_color(c.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(t.name.clone()),
                    )
                    .child(badge(got.map(|a| t.expected.matches(a)), l, c)),
            )
            .child(
                hint(
                    format!(
                        "{stream}  ·  {}  ·  {}",
                        event(t.sample.event, l),
                        b.tool.parser.format
                    ),
                    c,
                )
                .text_xs(),
            )
            .child(if let Some(actual) = got {
                comparison(&t.expected, actual, l, c)
            } else {
                hint(
                    format!(
                        "{}  ·  {}",
                        l.t("Expected", "Ожидается"),
                        status(t.expected.status, l)
                    ),
                    c,
                )
            })
            .child(div().flex_1())
            .child(
                line()
                    .child(
                        act(
                            "case-edit",
                            l.t("Edit", "Изменить"),
                            c,
                            move |s, w, c| {
                                if let Some(b) = &s.desk.book {
                                    s.edit_case(Some(i), b.tests[i].clone(), false, w, c)
                                }
                            },
                        )
                        .ghost(),
                    )
                    .child(
                        act(
                            "case-delete",
                            l.t("Delete", "Удалить"),
                            c,
                            move |s, w, c| {
                                if let Some(b) = &s.desk.book {
                                    s.danger(
                                        format!(
                                            "{} «{}»?",
                                            s.locale.t("Delete test", "Удалить тест"),
                                            b.tests[i].name
                                        ),
                                        l.t("This removes the saved example and its expected findings.", "Burnish удалит сохранённый пример и ожидаемые замечания."),
                                        l.t("Delete test","Удалить тест"),w,c,
                                        move |s, w, c| {
                                            if let Some(b) = &s.desk.book {
                                                let mut next = b.tests.as_ref().clone();
                                                next.remove(i);
                                                s.replace_cases(next, i, w, c);
                                            }
                                        },
                                    )
                                }
                            },
                        )
                        .ghost()
                        .text_color(c.theme().danger),
                    )
                    .child(div().flex_1())
                    .child(
                        act(
                            "case-run",
                            l.t("Check", "Проверить"),
                            c,
                            |s, w, c| s.run_cases(false, w, c),
                        )
                        .icon(I::Play),
                    ),
            )
    }
    pub(crate) fn test_view(&self, b: &Book, c: &Cx) -> Div {
        if let Some(e) = &b.editor {
            self.test_form(b, e, c)
        } else {
            self.test_suite(b, c)
        }
    }
}

impl Workspace {
    fn switch_case(
        &self,
        labels: [(&'static str, &'static str); 2],
        second: bool,
        mode: bool,
        c: &Cx,
    ) -> Div {
        let base = rgb(self.accents.get(c.theme().is_dark())).into();
        h_flex()
            .gap_0p5()
            .p_0p5()
            .rounded_lg()
            .bg(c.theme().background)
            .children(labels.into_iter().enumerate().map(|(i, (id, label))| {
                let selected = (i == 1) == second;
                act(id, label, c, move |s, w, c| {
                    if mode {
                        if let Err(err) = s.toggle_json(i == 1, w, c) {
                            s.error = Some(format!("{err:#}"))
                        }
                    } else if let Some(e) = s.editor_mut() {
                        e.stderr = i == 1
                    }
                })
                .ghost()
                .px_2()
                .h_7()
                .selected(selected)
                .when(selected, |b| b.bg(base).text_color(accent::ink(base)))
            }))
    }
    fn expect_fields(&self, e: &Editor, c: &Cx) -> Div {
        let l = self.locale;
        let current = e.status;
        let statuses = STATUSES
            .map(|s| (s, status(s, l).into(), current == s))
            .to_vec();
        let mut fields = stack()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(hint(l.t("Status", "Статус"), c).flex_1())
                    .child(choice_menu(
                        menu(status(current, l), "case-status"),
                        statuses,
                        c,
                        |s, status, w, c| {
                            if let Some(e) = s.editor_mut()
                                && e.status != status
                            {
                                e.status = status;
                                e.changed();
                                let finding =
                                    matches!(status, StepStatus::Findings | StepStatus::Partial);
                                if !finding {
                                    e.severity = None;
                                }
                                s.put("case-count", if finding { "1" } else { "0" }, w, c);
                                if !finding {
                                    s.put("case-rule", "", w, c)
                                }
                            }
                        },
                    )),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(self.field("case-count", l.t("Finding count", "Замечаний"), c))
                    .when(
                        matches!(current, StepStatus::Findings | StepStatus::Partial),
                        |v| {
                            v.child(self.field("case-rule", l.t("First rule", "Первое правило"), c))
                        },
                    ),
            );
        if matches!(current, StepStatus::Findings | StepStatus::Partial) {
            let active = e.severity.as_deref().unwrap_or_default();
            let mut values = vec!["", "error", "warning", "info"];
            if !values.contains(&active) {
                values.push(active)
            }
            let items = values
                .into_iter()
                .map(|key| (key.to_owned(), severity(key, l), key == active))
                .collect();
            fields = fields.child(
                h_flex()
                    .gap_2()
                    .child(hint(l.t("First severity", "Уровень"), c).flex_1())
                    .child(choice_menu(
                        menu(severity(active, l), "case-severity").max_w(px(180.)),
                        items,
                        c,
                        |s, key, _, _| {
                            if let Some(e) = s.editor_mut() {
                                e.severity = (!key.is_empty()).then_some(key);
                                e.changed();
                            }
                        },
                    )),
            );
        }
        fields
    }
    fn test_form(&self, b: &Book, e: &Editor, c: &Cx) -> Div {
        let l = self.locale;
        let stream = if e.stderr { "stderr" } else { "stdout" };
        let mode = self.switch_case(
            [("case-form", l.t("Fields", "Поля")), ("case-raw", "JSON")],
            e.json,
            true,
            c,
        );
        let streams = self.switch_case(
            [("case-out", "stdout"), ("case-err", "stderr")],
            e.stderr,
            false,
            c,
        );
        let event_menu = choice_menu(
            menu(
                if e.timeout {
                    l.t("Timeout", "Тайм-аут")
                } else {
                    l.t("Exit", "Завершение")
                },
                "case-event",
            ),
            vec![
                (false, l.t("Exit", "Завершение").into(), !e.timeout),
                (true, l.t("Timeout", "Тайм-аут").into(), e.timeout),
            ],
            c,
            |s, timeout, _, c| {
                if let Some(e) = s.editor_mut() {
                    e.timeout = timeout;
                    e.changed();
                }
                c.notify()
            },
        );
        let header = h_flex()
            .p_3()
            .gap_3()
            .bg(c.theme().sidebar)
            .child(self.tests_back(true, c))
            .child(self.field("case-name", l.t("Test name", "Название теста"), c))
            .child(
                v_flex()
                    .gap_1()
                    .child(hint(l.t("Event", "Событие"), c))
                    .child(event_menu),
            )
            .when(!e.timeout, |v| {
                v.child(div().w(px(94.)).child(self.field(
                    "case-exit",
                    l.t("Exit code", "Код выхода"),
                    c,
                )))
            });
        let source = stack()
            .p_3()
            .gap_2()
            .flex_1()
            .child(
                h_flex()
                    .child(hint(l.t("Sample", "Пример"), c).flex_1())
                    .child(streams),
            )
            .child(self.field(
                if e.stderr {
                    "case-stderr"
                } else {
                    "case-stdout"
                },
                stream,
                c,
            ));
        let expected = stack()
            .p_3()
            .gap_2()
            .flex_1()
            .bg(c.theme().sidebar)
            .border_l_1()
            .border_color(c.theme().border)
            .child(
                h_flex()
                    .child(hint(l.t("Expected", "Ожидается"), c).flex_1())
                    .child(mode),
            )
            .child(if e.json {
                self.field(
                    "case-json",
                    l.t("Expected result", "Ожидаемый результат"),
                    c,
                )
            } else {
                self.expect_fields(e, c)
            });
        let footer = h_flex()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(c.theme().border)
            .child(offline(l, c))
            .child(div().flex_1())
            .child(
                act(
                    "case-try",
                    l.t("Check", "Проверить"),
                    c,
                    |s, w, c| s.test_shortcut(w, c),
                )
                .icon(I::Play),
            )
            .child(self.primary_test(
                act(
                    "case-save",
                    l.t("Save test", "Сохранить тест"),
                    c,
                    |s, w, c| {
                        if let Err(err) = s.check_draft(true, w, c) {
                            s.error = Some(format!("{err:#}"))
                        }
                    },
                ),
                c,
            ));
        v_flex()
            .rounded_xl()
            .overflow_hidden()
            .border_1()
            .border_color(c.theme().border)
            .child(header)
            .when(e.captured, |v| {
                v.child(
                    hint(
                        l.t(
                            "Review both streams and remove sensitive data before saving.",
                            "Проверьте оба потока и удалите личные данные перед сохранением.",
                        ),
                        c,
                    )
                    .px_3()
                    .py_1()
                    .text_color(c.theme().warning),
                )
            })
            .child(h_flex().items_start().child(source).child(expected))
            .when_some(e.checked.as_ref(), |v, (want, got)| {
                let matched = want.matches(got);
                v.child(
                    stack()
                        .px_3()
                        .py_1()
                        .gap_1()
                        .child(h_flex().gap_3().child(badge(Some(matched), l, c)).when(
                            !matched && e.json,
                            |v| {
                                v.child(
                                    hint(
                                        l.t("− expected    + actual", "− ожидалось    + получено"),
                                        c,
                                    )
                                    .text_xs(),
                                )
                            },
                        ))
                        .when(!matched, |v| v.child(differences(want, got, e.json, l, c))),
                )
            })
            .when(e.checked.is_none(), |v| {
                v.child(
                    hint(
                        format!("{} · {}", b.id, l.t("Not checked", "Не проверен")),
                        c,
                    )
                    .text_xs()
                    .px_3()
                    .py_1(),
                )
            })
            .child(footer)
    }
}

#[cfg(test)]
mod display_tests {
    use super::{Expected, Locale, StepStatus, fields};
    #[test]
    fn translated_severity_cannot_hide_a_case_mismatch() {
        let expected = Expected {
            status: StepStatus::Findings,
            count: None,
            rule: None,
            severity: Some("Warning".into()),
        };
        let got = Expected {
            severity: Some("warning".into()),
            ..expected.clone()
        };
        assert!(!expected.matches(&got));
        for l in Locale::OPTIONS {
            let (_, _, before, after) = fields(&expected, &got, l)[3].clone();
            assert_ne!(before, after);
        }
    }
}
