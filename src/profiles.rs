use super::*;
use gpui_kit::component::{Icon, IconName as I};
use projects::{remove, scope};

const GROUPS: [(&str, &str, &str); 6] = [
    ("python", "Python", "Py"),
    ("rust", "Rust", "Rs"),
    ("javascript", "JavaScript", "JS"),
    ("shell", "Shell", "Sh"),
    ("markdown", "Markdown", "Md"),
    ("toml", "TOML", "To"),
];
const LEVELS: [&str; 3] = ["light", "standard", "strict"];

fn group(name: &str) -> (&'static str, Option<usize>) {
    if let Some((lang, suffix)) = name.split_once('-')
        && let Some(&(key, _, _)) = GROUPS.iter().find(|g| g.0 == lang)
    {
        return (key, LEVELS.iter().position(|level| *level == suffix));
    }
    ("other", None)
}

impl Workspace {
    fn profile_editor(&self, c: &Cx) -> Div {
        let l = self.locale;
        let data = &self.desk.data;

        let choices = keys(&self.desk.settings["presets"])
            .into_iter()
            .filter(|k| {
                !rows(data)
                    .iter()
                    .any(|v| string(v).split('-').next() == k.split('-').next())
            })
            .collect();
        let mut edit = card(c).child(
            field_row()
                .child(self.field("profile-name", l.t("Profile name", "Название профиля"), c))
                .child(select(
                    "add-step",
                    l.t("Add step", "Добавить шаг"),
                    choices,
                    c,
                    |s, v, _, _| s.desk.data.as_array_mut().unwrap().push(v.into()),
                ))
                .child(
                    act(
                        "save-profile",
                        l.t("Save", "Сохранить"),
                        c,
                        move |s, w, c| {
                            let key = s.read("profile-name", c).trim().to_owned();
                            if key.is_empty() || rows(&s.desk.data).is_empty() {
                                s.error = Some(
                                    l.t(
                                        "Enter a name and add steps",
                                        "Укажите имя и добавьте шаги",
                                    )
                                    .into(),
                                );
                                return;
                            }
                            let mut next = s.desk.settings.clone();
                            scope(&mut next, &s.desk.local)["profiles"][key] = s.desk.data.clone();
                            s.call("save", next, w, c, |s, v, _, _| {
                                s.desk.settings = v;
                                s.desk.editing_profile = None;
                                s.desk.notice = s.locale.t("Saved", "Сохранено").into();
                            })
                        },
                    )
                    .primary(),
                )
                .child(named(
                    command("close-profile", c, |s, _, _| s.desk.editing_profile = None)
                        .ghost()
                        .w_8()
                        .px_1()
                        .icon(gpui_kit::assets::IconName::X),
                    l.t("Close editor", "Закрыть редактор"),
                )),
        );
        for (i, step) in rows(data).iter().enumerate() {
            edit = edit.child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(code(string(step), c).min_w_0().flex_1())
                    .child(
                        named(
                            act(format!("up-{i}"), "↑", c, move |s, _, _| {
                                s.desk.data.as_array_mut().unwrap().swap(i, i - 1)
                            }),
                            format!(
                                "{} · {}",
                                l.t("Move step up", "Переместить шаг вверх"),
                                i + 1
                            ),
                        )
                        .disabled(i == 0),
                    )
                    .child(named(
                        act(format!("remove-{i}"), "×", c, move |s, _, _| {
                            s.desk.data.as_array_mut().unwrap().remove(i);
                        }),
                        format!("{} · {}", l.t("Remove step", "Удалить шаг"), i + 1),
                    )),
            )
        }
        edit
    }
    pub fn profiles(&self, c: &Cx) -> Div {
        let l = self.locale;
        let editing = self.desk.editing_profile.as_deref();
        let mut body = stack().child(
            line()
                .child(
                    hint(
                        l.t(
                            "Steps run from left to right.",
                            "Шаги выполняются слева направо.",
                        ),
                        c,
                    )
                    .text_xs()
                    .flex_1(),
                )
                .child(
                    act(
                        "new-profile",
                        l.t("Profile", "Профиль"),
                        c,
                        |s, w, c| {
                            s.desk.data = json!([]);
                            s.put("profile-name", "", w, c);
                            s.desk.editing_profile = Some(String::new());
                        },
                    )
                    .icon(I::Plus)
                    .disabled(editing.is_some()),
                ),
        );
        if editing == Some("") {
            body = body.child(self.profile_editor(c))
        }
        body.child(self.grouped(&self.scoped()["profiles"], c))
    }
    pub fn levels(&self, c: &Cx) -> Div {
        stack()
            .child(
                hint(
                    self.locale.t(
                        "Choose a profile for each mode. Changes save immediately.",
                        "Выберите профиль для каждого режима. Изменения сохраняются сразу.",
                    ),
                    c,
                )
                .text_xs(),
            )
            .child(self.grouped(&self.desk.settings["levels"], c))
    }
    pub fn factory(&self, c: &Cx) -> Div {
        stack()
            .child(
                hint(
                    self.locale.t(
                        "Copy a built-in profile and all its presets.",
                        "Копия заводского профиля получит отдельные пресеты.",
                    ),
                    c,
                )
                .text_xs(),
            )
            .child(self.grouped(&self.desk.data["profiles"], c))
    }
    fn grouped(&self, values: &Value, c: &Cx) -> Div {
        let mut groups = std::collections::HashMap::new();
        for name in keys(values) {
            let (key, rank) = group(&name);
            groups
                .entry(key)
                .or_insert_with(Vec::new)
                .push((rank.unwrap_or(3), name));
        }
        let l = self.locale;
        let mut body = stack();
        if groups.is_empty() && !self.desk.busy {
            return body.child(hint(
                l.t("No profiles in this scope", "В этой области нет профилей"),
                c,
            ));
        }
        for (key, label, short) in
            GROUPS
                .into_iter()
                .chain([("other", l.t("Other", "Другие"), "…")])
        {
            let Some(mut items) = groups.remove(key) else {
                continue;
            };
            items.sort();
            let closed = self.desk.folded_languages.contains(key);
            let head = command(format!("fold-{key}"), c, move |s, _, _| {
                if !s.desk.folded_languages.remove(key) {
                    s.desk.folded_languages.insert(key.into());
                }
            })
            .ghost()
            .w_full()
            .h_10()
            .accessibility_label(format!(
                "{} {label}",
                if closed {
                    l.t("Expand", "Развернуть")
                } else {
                    l.t("Collapse", "Свернуть")
                }
            ))
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        Icon::new(if closed {
                            I::ChevronRight
                        } else {
                            I::ChevronDown
                        })
                        .small(),
                    )
                    .child(stamp(short, c))
                    .child(div().flex_1().child(label))
                    .child(hint(items.len().to_string(), c).text_xs()),
            );
            let mut panel =
                list_panel(c).child(div().bg(c.theme().sidebar).rounded_md().child(head));
            if !closed {
                for (rank, name) in items {
                    let row = list_row(c).child(self.profile_name(&name, rank, c));
                    let row = if self.desk.page == Page::Levels {
                        self.assignment(row, name.clone(), c)
                    } else {
                        self.steps(row, &name, &values[&name], c)
                    };
                    panel = panel.child(row);
                    if self.desk.page == Page::Profiles
                        && self.desk.editing_profile.as_deref() == Some(&name)
                    {
                        panel = panel.child(self.profile_editor(c));
                    }
                }
            }
            body = body.child(panel);
        }
        body
    }
    fn profile_name(&self, name: &str, rank: usize, c: &Cx) -> Div {
        let l = self.locale;
        let col = h_flex().gap_2().w_40().flex_none();
        if rank >= 3 {
            return col.child(div().min_w_0().child(name.to_owned()));
        }
        let bars = h_flex().items_end().gap_0p5().children((0..3).map(|n| {
            div()
                .w(rems(0.1875))
                .h(rems((n + 1) as f32 * 0.25))
                .bg(if n <= rank {
                    c.theme().primary
                } else {
                    c.theme().border
                })
        }));
        col.child(bars).child(
            [
                l.t("Light", "Лёгкий"),
                l.t("Standard", "Обычный"),
                l.t("Strict", "Строгий"),
            ][rank],
        )
    }
    fn steps(&self, row: Div, name: &str, steps: &Value, c: &Cx) -> Div {
        let l = self.locale;
        let mut flow = line().min_w_0().flex_1();
        for (i, step) in rows(steps).iter().enumerate() {
            if i > 0 {
                flow = flow.child(
                    Icon::new(I::ArrowRight)
                        .xsmall()
                        .text_color(c.theme().muted_foreground),
                )
            }
            flow = flow.child(
                code(string(step), c)
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .bg(c.theme().sidebar),
            );
        }
        let key = name.to_owned();
        let action = if self.desk.page == Page::Factory {
            named(
                command(format!("copy-{name}"), c, move |s, w, c| {
                    s.save(
                        presets::duplicate(&s.desk.settings, &s.desk.data, &key),
                        w,
                        c,
                    );
                })
                .icon(I::Copy),
                format!("{} {name}", l.t("Duplicate", "Копировать")),
            )
        } else {
            named(
                command(format!("load-{name}"), c, move |s, w, c| {
                    s.desk.data = s.scoped()["profiles"][&key].clone();
                    s.put("profile-name", key.clone(), w, c);
                    s.desk.editing_profile = Some(key.clone());
                })
                .icon(gpui_kit::assets::IconName::Pencil)
                .disabled(self.desk.editing_profile.is_some()),
                format!("{} {name}", l.t("Edit", "Изменить")),
            )
        };
        row.child(flow).child(action.ghost().w_8().px_1())
    }
    fn assignment(&self, row: Div, k: String, c: &Cx) -> Div {
        let mut profiles = keys(&self.desk.settings["profiles"]);
        if !self.desk.local.is_empty() {
            profiles.extend(keys(&self.scoped()["profiles"]));
            profiles.sort();
            profiles.dedup();
            profiles.insert(0, "—".into());
        }
        let inherited = string(&self.desk.settings["levels"][&k]);
        let current = self.scoped()["levels"][&k].as_str().unwrap_or("—");
        row.child(
            Icon::new(I::ArrowRight)
                .small()
                .text_color(c.theme().muted_foreground),
        )
        .child(
            line()
                .min_w_0()
                .flex_1()
                .justify_end()
                .when(current == "—", |v| v.child(hint(inherited, c).text_xs()))
                .child(select(
                    format!("level-{k}"),
                    current.to_owned(),
                    profiles,
                    c,
                    move |s, v, w, c| {
                        let mut next = s.desk.settings.clone();
                        let levels = &mut scope(&mut next, &s.desk.local)["levels"];
                        if v == "—" {
                            remove(levels, &k)
                        } else {
                            levels[&k] = v.into()
                        }
                        s.save(next, w, c)
                    },
                )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Page, Workspace, group, json};
    use gpui_kit::{AppContext, TestAppContext, WindowOptions, test::TestWindowExt};

    #[gpui_kit::test]
    async fn folding_a_language_preserves_the_profile_and_its_draft(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (handle, workspace) = cx
            .update(|c| {
                gpui_kit::open_window(WindowOptions::default(), c, |w, c| {
                    c.new(|c| Workspace::new(None, w, c))
                })
            })
            .await
            .unwrap();
        cx.update_window(handle, |_, w, c| {
            workspace.update(c, |s, c| {
                s.desk.settings = json!(burnish::settings::Settings::default());
                s.enter(Page::Profiles, String::new(), w, c);
            });
            for id in [
                "load-python-standard",
                "remove-1",
                "fold-python",
                "fold-python",
            ] {
                w.render_frame(c);
                w.click(id, c);
            }
            let s = workspace.read(c);
            assert_eq!(s.read("profile-name", c), "python-standard");
            assert_eq!(s.desk.data, json!(["ruff-standard"]));
            assert_eq!(
                s.desk.settings["profiles"]["python-standard"],
                json!(["ruff-standard", "ty-standard"])
            );
            w.render_frame(c);
            w.click("close-profile", c);
            w.render_frame(c);
            w.click("load-python-standard", c);
            assert_eq!(
                workspace.read(c).desk.data,
                json!(["ruff-standard", "ty-standard"])
            );
        })
        .unwrap();
    }

    #[test]
    fn only_exact_level_names_are_abbreviated() {
        assert_eq!(group("python-standard"), ("python", Some(1)));
        assert_eq!(group("rust-strict-copy1"), ("rust", None));
        assert_eq!(group("local-strict"), ("other", None));
        assert_eq!(group("markdown-review"), ("markdown", None));
    }
}
