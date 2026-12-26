use super::*;
use crate::preferences::local_time;
use gpui_kit::component::{Icon, IconName as I};

pub(super) fn saved_level(row: &Value) -> Option<&'static str> {
    ["light", "standard", "strict"]
        .into_iter()
        .find(|level| row["level"] == *level)
}
fn run_mode(row: &Value, l: Locale) -> String {
    if let Some(name) = row["tool"].as_str().or_else(|| row["profile"].as_str()) {
        return name.to_owned();
    }
    match saved_level(row) {
        Some(key) => l.level(key).into(),
        _ => "—".into(),
    }
}

impl Workspace {
    fn clear_project_history(&mut self, path: String, w: &mut Window, c: &mut Cx) {
        self.danger(
            self.locale
                .t("Delete project history?", "Удалить историю проекта?"),
            format!(
                "{}  {path}?",
                self.locale.t(
                    "Delete all runs and pins for",
                    "Удалить все проверки и закрепления для"
                )
            ),
            self.locale.t("Delete history", "Удалить историю"),
            w,
            c,
            move |s, w, c| {
                s.call("clear_history", json!(path), w, c, move |s, _, w, c| {
                    if s.path() == path {
                        s.reset(w, c)
                    }
                    s.desk.folded_projects.remove(&path);
                    s.go(Page::History, w, c)
                })
            },
        )
    }

    pub(super) fn history_row(&self, row: &Value, c: &Cx) -> Button {
        let l = self.locale;
        let id = row["id"].as_i64().unwrap_or_default();
        let level = saved_level(row);
        let timestamp = local_time(&row["created"]);
        let mode = run_mode(row, l);
        let elapsed = row["ms"]
            .as_u64()
            .map_or_else(|| "—".into(), |ms| format!("{ms} {}", l.t("ms", "мс")));
        let pinned = row["pinned"] == true;
        let compact = self.desk.replay.is_some();
        let mut counts = h_flex().gap(if compact { px(6.) } else { px(12.) });
        let mut description = format!("№{id} · {timestamp} · {mode} · {elapsed}");
        if pinned {
            description.push_str(l.t(" · Pinned", " · Закреплено"));
        }
        if row["counts"].is_null() {
            counts = counts.child(hint("—", c))
        } else {
            for (i, icon, color, name) in [
                (0, I::CircleAlert, c.theme().danger, l.severity("error")),
                (
                    1,
                    I::TriangleAlert,
                    c.theme().warning,
                    l.severity("warning"),
                ),
                (2, I::Info, c.theme().info, l.severity("info")),
            ] {
                let n = row["counts"][i].as_u64().unwrap_or_default();
                if i == 2 && n == 0 {
                    continue;
                }
                description.push_str(&format!(" · {name} {n}"));
                counts = counts.child(
                    h_flex()
                        .when(!compact, |v| v.min_w_12())
                        .gap_1()
                        .child(Icon::new(icon).small().text_color(if n == 0 {
                            c.theme().muted_foreground
                        } else {
                            color
                        }))
                        .child(n.to_string()),
                )
            }
            if row["counts"][3].as_u64().unwrap_or_default() > 0 {
                counts = counts.child(hint(format!("+{}", row["counts"][3]), c))
            }
        }
        if row["incomplete"] == true {
            let label = l.t("Incomplete", "Неполная");
            description.push_str(&format!(" · {label}"));
            counts = counts.child(hint(if compact { "…" } else { label }, c))
        }
        Button::new(SharedString::from(format!("run-{id}")))
            .ghost()
            .small()
            .w_full()
            .h_10()
            .px_4()
            .when(compact, |b| b.px_1())
            .accessibility_label(description.clone())
            .tooltip(description)
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
                    .when(compact, |v| v.gap_2())
                    .child(
                        h_flex()
                            .w_24()
                            .when(compact, |v| v.w_16())
                            .gap_2()
                            .child(hint(format!("№{id}"), c))
                            .when(pinned, |v| {
                                v.child(div().text_color(c.theme().primary).child("★"))
                            }),
                    )
                    .child(
                        div()
                            .w_48()
                            .when(compact, |v| v.w_24())
                            .truncate()
                            .child(if compact {
                                timestamp.get(5..17).unwrap_or(&timestamp).to_owned()
                            } else {
                                timestamp
                            }),
                    )
                    .child(
                        div()
                            .w_32()
                            .when(compact, |v| v.flex_1().min_w_0())
                            .truncate()
                            .text_color(c.theme().muted_foreground)
                            .child(mode),
                    )
                    .child(counts)
                    .when(!compact, |v| v.child(div().flex_1()))
                    .child(hint(elapsed, c))
                    .when(!compact, |v| {
                        v.child(
                            Icon::new(I::ChevronRight)
                                .small()
                                .text_color(c.theme().muted_foreground),
                        )
                    }),
            )
            .disabled(self.desk.busy || self.desk.confirm.is_some())
            .on_click(c.listener(move |s, _, w, c| s.load_run(id, level, w, c)))
    }

    pub fn history_view(&self, c: &Cx) -> Div {
        let l = self.locale;
        let mut body = stack();
        if self.desk.busy && self.desk.data.is_null() {
            return body;
        }
        if rows(&self.desk.data).is_empty() {
            return body.child(hint(l.t("No saved runs", "Пока нет проверок"), c));
        }
        for group in rows(&self.desk.data) {
            let path = string(&group["project"]);
            let name = std::path::Path::new(&path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&path)
                .to_owned();
            let runs = rows(&group["runs"]);
            let id = runs[0]["id"].as_i64().unwrap_or_default();
            let folded = self.desk.folded_projects.contains(&path);
            let key = path.clone();
            let menu = l.t("Project history actions", "Действия с историей проекта");
            let header = h_flex()
                .px_2()
                .py_1()
                .gap_2()
                .bg(c.theme().sidebar)
                .child(
                    Button::new(SharedString::from(format!("group-{id}")))
                        .small()
                        .ghost()
                        .flex_1()
                        .min_w_0()
                        .h_9()
                        .accessibility_label(format!(
                            "{} · {path}",
                            if folded {
                                l.t("Expand", "Развернуть")
                            } else {
                                l.t("Collapse", "Свернуть")
                            }
                        ))
                        .tooltip(path.clone())
                        .child(
                            h_flex()
                                .gap_2()
                                .w_full()
                                .min_w_0()
                                .child(
                                    Icon::new(if folded {
                                        I::ChevronRight
                                    } else {
                                        I::ChevronDown
                                    })
                                    .small(),
                                )
                                .child(Icon::new(I::Folder).small())
                                .child(div().max_w_48().truncate().child(name))
                                .child(hint(path.clone(), c).truncate().flex_1().min_w_0())
                                .child(hint(
                                    format!("{}  {}", l.t("Shown", "Показано"), runs.len()),
                                    c,
                                )),
                        )
                        .on_click(c.listener(move |s, _, _, c| {
                            if !s.desk.folded_projects.remove(&key) {
                                s.desk.folded_projects.insert(key.clone());
                            }
                            c.notify()
                        })),
                )
                .child(choice_menu(
                    Button::new(SharedString::from(format!("history-options-{id}")))
                        .small()
                        .ghost()
                        .icon(I::Ellipsis)
                        .accessibility_label(menu)
                        .tooltip(menu),
                    vec![(
                        path,
                        l.t("Clear project history…", "Очистить историю проекта…")
                            .into(),
                        false,
                    )],
                    c,
                    |s, path, w, c| s.clear_project_history(path, w, c),
                ));
            let mut group = v_flex()
                .border_1()
                .border_color(c.theme().border)
                .rounded_lg()
                .overflow_hidden()
                .child(header);
            if !folded {
                for row in runs {
                    let run_id = row["id"].as_i64().unwrap_or_default();
                    let selected = self.desk.replay.as_ref().is_some_and(|p| p.id == run_id);
                    let label = format!("{} №{run_id}", l.t("Replay", "Повторить"));
                    let button = Button::new(SharedString::from(format!("replay-{run_id}")))
                        .ghost()
                        .small()
                        .icon(gpui_kit::assets::IconName::RotateCcw)
                        .accessibility_label(label.clone())
                        .tooltip(label)
                        .when(self.desk.replay.is_none(), |b| {
                            b.label(l.t("Replay…", "Повторить…"))
                        })
                        .when(selected, |b| b.text_color(c.theme().primary))
                        .disabled(self.pending || self.desk.busy || self.desk.confirm.is_some())
                        .on_click(c.listener(move |s, _, w, c| {
                            if selected {
                                s.desk.replay = None;
                                c.notify()
                            } else {
                                s.open_replay(run_id, false, false, w, c)
                            }
                        }));
                    group = group.child(
                        h_flex()
                            .pr_1()
                            .border_t_1()
                            .border_color(c.theme().border)
                            .when(selected, |v| v.bg(c.theme().primary.opacity(0.13)))
                            .child(
                                div()
                                    .w(px(3.))
                                    .h_10()
                                    .when(selected, |v| v.bg(c.theme().primary)),
                            )
                            .child(div().flex_1().min_w_0().child(self.history_row(row, c)))
                            .child(button),
                    )
                }
            }
            body = body.child(group)
        }
        body
    }
}
