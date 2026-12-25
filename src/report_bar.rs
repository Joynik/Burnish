use super::*;
use gpui_kit::component::{Icon, IconName as I, input::Input};

pub(super) fn tool_name(tool: &str) -> &str {
    match tool {
        "ruff" => "Ruff",
        "clippy" => "Clippy",
        _ => tool,
    }
}

impl Workspace {
    fn summary(&self, c: &Cx) -> Div {
        let l = self.locale;
        let d = self.table.read(c).delegate();
        let m = &self.desk.meta;
        let total = d.mode_total;
        let count = if d.count() == total {
            total.to_string()
        } else {
            format!("{} / {}", d.count(), total)
        };
        let mut bar = line().gap_2().child(
            h_flex()
                .gap_2()
                .pr_2()
                .child(div().text_base().child(l.t("Findings", "Замечания")))
                .child(div().text_base().child(count)),
        );
        for (index, (key, icon, color)) in [
            ("error", I::CircleAlert, c.theme().danger),
            ("warning", I::TriangleAlert, c.theme().warning),
            ("info", I::Info, c.theme().info),
        ]
        .into_iter()
        .enumerate()
        {
            let n = d.counts[index];
            if n == 0 && d.severity != key {
                continue;
            }
            let selected = d.severity == key;
            bar = bar.child(
                act(
                    format!("severity-{key}"),
                    format!("{}  {n}", l.severity(key)),
                    c,
                    move |s, _, c| s.filter(|d| d.severity = if selected { "" } else { key }, c),
                )
                .ghost()
                .px_2()
                .icon(Icon::new(icon).small().text_color(color))
                .selected(selected)
                .when(selected, |b| {
                    b.bg(c.theme().accent).text_color(c.theme().primary)
                })
                .tooltip(if selected {
                    l.t("Clear severity filter", "Сбросить фильтр важности")
                } else {
                    l.t("Filter by severity", "Фильтр по важности")
                }),
            )
        }
        let gate = &m["quality"]["code"];
        let time = m["timings"]["total_ms"]
            .as_u64()
            .map_or_else(|| "—".into(), |n| format!("{n} {}", l.t("ms", "мс")));
        bar.child(div().flex_1())
            .when(!gate.is_null(), |bar| {
                bar.child(
                    nav(
                        "quality",
                        if gate == 0 {
                            l.t("Passed", "Пройдено")
                        } else {
                            l.t("Failed", "Сбой")
                        },
                        Page::Timing,
                        c,
                    )
                    .ghost()
                    .px_2()
                    .text_color(if gate == 0 {
                        c.theme().success
                    } else {
                        c.theme().danger
                    })
                    .tooltip(l.label(&string(&m["quality"]["reason"]))),
                )
            })
            .child(
                nav("timings", time, Page::Timing, c)
                    .ghost()
                    .px_2()
                    .text_color(c.theme().muted_foreground)
                    .tooltip(l.t("Timings and baseline", "Время и база сравнения")),
            )
            .child(
                act(
                    "agent",
                    l.t("For agent", "Для агента"),
                    c,
                    |s, w, c| s.output("agent", 0, w, c),
                )
                .icon(I::Bot),
            )
            .child(choice_menu(
                Button::new("report")
                    .small()
                    .outline()
                    .h_8()
                    .px_3()
                    .label(l.t("Report", "Отчёт"))
                    .icon(I::ChevronDown),
                vec![
                    (
                        "original",
                        l.t("Raw output", "Исходный вывод").into(),
                        false,
                    ),
                    ("json", "JSON".into(), false),
                ],
                c,
                |s, key, w, c| s.output(key, 0, w, c),
            ))
    }

    fn tool_tabs(&self, c: &Cx) -> AnyElement {
        let l = self.locale;
        let d = self.table.read(c).delegate();
        let steps = d
            .run
            .as_ref()
            .map(|r| r.steps.as_slice())
            .unwrap_or_default();
        let total = d.mode_total;
        let mut items = vec![(
            None,
            format!("{}  {total}", l.t("All", "Все")),
            d.tool.is_none(),
        )];
        for step in steps {
            let name = tool_name(&step.tool);
            let text = if !d.mode.is_empty() {
                name.to_owned()
            } else if step.status.complete() {
                format!("{name}  {}", step.count)
            } else {
                format!("{name} · {}", l.status(step.status))
            };
            items.push((
                Some(step.tool.clone()),
                text,
                d.tool.as_ref() == Some(&step.tool),
            ));
        }
        if items.len() > 4 || items.iter().map(|x| x.1.chars().count()).sum::<usize>() > 29 {
            let label = d
                .tool
                .as_deref()
                .map(tool_name)
                .unwrap_or(l.t("All tools", "Все инструменты"));
            return choice_menu(
                Button::new("tools-filter")
                    .small()
                    .outline()
                    .h_8()
                    .icon(I::ChevronDown)
                    .label(label.chars().take(19).collect::<String>())
                    .tooltip(label.to_owned()),
                items,
                c,
                |s, key, _, c| s.filter(|d| d.tool = key, c),
            );
        }
        h_flex()
            .gap_1()
            .children(items.into_iter().map(|(key, label, on)| {
                let id = format!("tool-{}", key.as_deref().unwrap_or("*"));
                let button = act(id, label, c, move |s, _, c| {
                    s.filter(|d| d.tool = key.clone(), c)
                })
                .ghost()
                .px_2()
                .selected(on)
                .when(!on, |b| b.text_color(c.theme().muted_foreground));
                div()
                    .pb_1()
                    .border_b_2()
                    .border_color(if on {
                        c.theme().primary
                    } else {
                        c.theme().transparent
                    })
                    .child(button)
            }))
            .into_any_element()
    }

    pub fn review_bar(&self, c: &Cx) -> Div {
        let l = self.locale;
        let d = self.table.read(c).delegate();
        let modes = review::review_modes(l, &self.desk.meta, d.mode)
            .map(|(k, name)| (k, name.to_owned(), d.mode == k))
            .collect::<Vec<_>>();
        let label = modes
            .iter()
            .find(|item| item.2)
            .map(|item| item.1.clone())
            .unwrap_or_default();
        let mode = choice_menu(
            Button::new("changes")
                .small()
                .h_8()
                .px_3()
                .outline()
                .icon(I::ChevronDown)
                .label(label),
            modes,
            c,
            |s, key, _, c| s.filter(|d| d.mode = key, c),
        );
        let mut options = vec![(
            None,
            l.t("Manage exclusions", "Управление исключениями").into(),
            false,
        )];
        if self.desk.grid {
            options.extend([
                (
                    Some(0),
                    l.t("Severity column", "Столбец «Важность»").into(),
                    d.extra[0],
                ),
                (
                    Some(1),
                    l.t("Status column", "Столбец «Статус»").into(),
                    d.extra[1],
                ),
            ]);
        }
        let more = l.t("More options", "Другие действия");
        let menu = choice_menu(
            Button::new("report-options")
                .small()
                .h_8()
                .w_8()
                .ghost()
                .icon(I::Ellipsis)
                .accessibility_label(more)
                .tooltip(more),
            options,
            c,
            |s, key, w, c| match key {
                Some(i) => {
                    s.filter(|d| d.toggle_extra(i), c);
                    s.table.update(c, |t, c| t.refresh(c))
                }
                None => s.go(Page::Exclusions, w, c),
            },
        );
        let switch = |id: &'static str, icon: I, name: &'static str, grid: bool| {
            let on = grid == self.desk.grid;
            Button::new(id)
                .small()
                .ghost()
                .icon(icon)
                .tooltip(name)
                .accessibility_label(name)
                .w_8()
                .h_7()
                .selected(on)
                .when(on, |b| b.bg(c.theme().accent).text_color(c.theme().primary))
                .on_click(c.listener(move |s, _, w, c| {
                    s.desk.grid = grid;
                    if let Some(row) = s.table.read(c).selected_row() {
                        if grid {
                            s.table.update(c, |table, c| table.scroll_to_row(row, c));
                        } else {
                            s.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
                        }
                    }
                    s.focus_results(&FocusResults, w, c);
                    c.notify()
                }))
        };
        let layout = if self.desk.inline {
            l.t("Inspector on the right", "Инспектор справа")
        } else {
            l.t("Inspector below", "Инспектор снизу")
        };
        let filters = h_flex()
            .gap_2()
            .child(self.tool_tabs(c))
            .child(
                div().min_w_0().flex_1().child(
                    Input::new(&self.input)
                        .cleanable(true)
                        .aria_label(l.t("Search results", "Поиск по результатам"))
                        .prefix(Icon::new(I::Search).small()),
                ),
            )
            .child(mode)
            .child(
                h_flex()
                    .p_0p5()
                    .rounded_lg()
                    .bg(c.theme().sidebar)
                    .child(switch("list", I::Menu, l.t("List", "Список"), false))
                    .child(switch(
                        "grid",
                        I::LayoutDashboard,
                        l.t("Table", "Таблица"),
                        true,
                    )),
            )
            .child(
                Button::new("layout")
                    .small()
                    .ghost()
                    .h_8()
                    .w_8()
                    .icon(if self.desk.inline {
                        I::PanelBottom
                    } else {
                        I::PanelRight
                    })
                    .accessibility_label(layout)
                    .tooltip(layout)
                    .on_click(c.listener(|s, _, _, c| {
                        s.desk.inline = !s.desk.inline;
                        c.notify()
                    })),
            )
            .child(menu);
        v_flex()
            .flex_shrink_0()
            .px_4()
            .py_2()
            .gap_1()
            .border_b_1()
            .border_color(c.theme().border)
            .child(self.summary(c))
            .child(filters)
    }
}
