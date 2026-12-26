use super::*;
use gpui_kit::component::IconName as I;

impl Workspace {
    fn tool_form(&self, invalid: bool, c: &Cx) -> Div {
        let l = self.locale;
        let d = &self.desk.data;
        let mut settings = stack().flex_1().gap_2().child(
            h_flex()
                .gap_2()
                .child(self.field("tool-name", "ID", c))
                .child(self.field("command", l.t("Executable", "Программа"), c)),
        );
        settings = settings.child(
            h_flex()
                .child(hint(l.t("Arguments", "Аргументы"), c))
                .child(div().flex_1())
                .child(
                    act(
                        "append",
                        l.t("Add argument", "Добавить аргумент"),
                        c,
                        |s, w, c| {
                            let mut args = s.args(c);
                            args.push(String::new());
                            s.set_args(&args, w, c);
                        },
                    )
                    .icon(I::Plus)
                    .ghost()
                    .disabled(invalid),
                ),
        );
        for i in 0..self.desk.data["count"].as_u64().unwrap_or_default() as usize {
            settings = settings.child(
                h_flex()
                    .gap_1()
                    .child(hint((i + 1).to_string(), c).text_xs().w_4())
                    .child(
                        div().flex_1().min_w_0().child(
                            gpui_kit::component::input::Input::new(
                                &self.desk.inputs[&format!("arg-{i}")],
                            )
                            .aria_label(format!("{} · {}", l.t("Argument", "Аргумент"), i + 1))
                            .disabled(invalid || self.desk.busy || self.desk.confirm.is_some()),
                        ),
                    )
                    .child(
                        named(
                            act(format!("move-arg-{i}"), "↑", c, move |s, w, c| {
                                let mut a = s.args(c);
                                a.swap(i, i - 1);
                                s.set_args(&a, w, c)
                            }),
                            format!(
                                "{} · {}",
                                l.t("Move argument up", "Переместить аргумент вверх"),
                                i + 1
                            ),
                        )
                        .disabled(invalid || i == 0),
                    )
                    .child(
                        named(
                            act(format!("del-arg-{i}"), "×", c, move |s, w, c| {
                                let mut a = s.args(c);
                                a.remove(i);
                                s.set_args(&a, w, c)
                            }),
                            format!("{} · {}", l.t("Remove argument", "Удалить аргумент"), i + 1),
                        )
                        .disabled(invalid),
                    ),
            )
        }
        let mut bar = line();
        for (key, label, items) in [
            (
                "language",
                if d["editing"]
                    .as_str()
                    .is_some_and(|id| !id.is_empty() && id == self.read("tool-name", c))
                {
                    l.t("Copy language", "Язык копии")
                } else {
                    l.t("Language", "Язык")
                },
                LANGUAGES.as_slice(),
            ),
            (
                "scope",
                l.t("Scope", "Область"),
                &["native", "filter", "project"][..],
            ),
            (
                "format",
                l.t("Output format", "Формат вывода"),
                FORMATS.as_slice(),
            ),
        ] {
            let display = |v: &str| match v {
                "native" => l.t("Files", "Файлы").into(),
                "filter" => l.t("Filter", "Фильтр").into(),
                "project" => l.t("Project", "Проект").into(),
                "python" => "Python".into(),
                "rust" => "Rust".into(),
                "shell" => "Shell".into(),
                "javascript" => "JavaScript".into(),
                "markdown" => "Markdown".into(),
                "text" => l.t("Text", "Текст").into(),
                "regex" => l.t("Regex", "Регулярное выражение").into(),
                _ => v.to_uppercase(),
            };
            let choices = items
                .iter()
                .map(|&k| (k, display(k), d[key] == k))
                .collect();
            let menu = choice_menu(
                Button::new(key)
                    .outline()
                    .small()
                    .h_8()
                    .disabled(invalid)
                    .label(display(&string(&d[key])))
                    .icon(I::ChevronDown),
                choices,
                c,
                move |s, v, w, c| {
                    s.desk.data[key] = v.into();
                    s.sync_tool_json(w, c)
                },
            );
            bar = bar.child(v_flex().gap_1().child(hint(label, c)).child(menu));
        }
        let description = self.profile_description(c);
        settings
            .child(bar)
            .child(
                line().child(selected_action(
                    act(
                        "trusted",
                        l.t("Trust command", "Доверять команде"),
                        c,
                        |s, _, _| s.desk.data["trusted"] = json!(s.desk.data["trusted"] != true),
                    )
                    .disabled(invalid),
                    d["trusted"] == true,
                    c,
                )),
            )
            .when(!description.is_empty(), |v| {
                v.child(hint(description, c).text_xs())
            })
    }
    pub(super) fn profile_description(&self, c: &App) -> String {
        let l = self.locale;
        let d = &self.desk.data;
        let id = self.read("tool-name", c);
        if !id.is_empty() && d["editing"] == id {
            self.tool_profiles(&id).join("  ·  ")
        } else if d["trusted"] == true {
            format!(
                "{} {}-standard",
                l.t("Add to profile", "Добавить в профиль"),
                string(&d["language"])
            )
        } else {
            l.t(
                "Save without adding to a profile",
                "Сохранить без добавления в профиль",
            )
            .into()
        }
    }
    fn json_panel(&self, invalid: bool, c: &Cx) -> Div {
        let l = self.locale;
        let d = &self.desk.data;
        stack()
            .w(relative(0.44))
            .gap_2()
            .pl_4()
            .border_l_1()
            .border_color(c.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .child(code("JSON", c))
                    .child(div().flex_1())
                    .child(
                        act(
                            "import-json",
                            l.t("Format", "Форматировать"),
                            c,
                            Self::format_tool_json,
                        )
                        .ghost()
                        .disabled(invalid),
                    )
                    .child(named(
                        act("export", "", c, |s, _, c| {
                            if let Ok(def) = s.definition(c) {
                                c.write_to_clipboard(ClipboardItem::new_string(format!("{def:#}")));
                                s.desk.notice = s
                                    .locale
                                    .t("Definition copied", "Описание скопировано")
                                    .into();
                            }
                        })
                        .ghost()
                        .icon(I::Copy)
                        .disabled(invalid),
                        l.t("Copy tool definition", "Копировать описание инструмента"),
                    )),
            )
            .child(
                div()
                    .font_family(c.theme().mono_font_family.clone())
                    .text_xs()
                    .child(
                        gpui_kit::component::input::Textarea::new(&self.desk.areas["advanced"])
                            .aria_label("JSON")
                            .disabled(self.desk.busy || self.desk.confirm.is_some()),
                    ),
            )
            .child(if invalid {
                div()
                    .text_xs()
                    .text_color(c.theme().danger)
                    .child(string(&d["json_error"]))
            } else {
                hint(l.t("Synced with form", "Синхронизировано с формой"), c).text_xs()
            })
    }
    pub fn tool_editor(&self, c: &Cx) -> Div {
        let l = self.locale;
        let d = &self.desk.data;
        if let Some(book) = &self.desk.book {
            return self.test_view(book, c);
        }
        let mut body = stack().child(
            line()
                .child(select(
                    "templates",
                    l.t("Template", "Шаблон"),
                    keys(&templates()),
                    c,
                    |s, name, w, c| {
                        let id = if name.starts_with("bun") {
                            format!("{name}_custom")
                        } else {
                            name.clone()
                        };
                        s.desk.data["language"] = templates()[&name][0].clone();
                        s.load_tool(&id, template(&name), false, w, c)
                    },
                ))
                .child(select(
                    "saved-tools",
                    l.t("Edit tool", "Изменить инструмент"),
                    keys(&self.desk.settings["tools"]),
                    c,
                    |s, name, w, c| {
                        s.load_tool(&name, s.desk.settings["tools"][&name].clone(), true, w, c)
                    },
                ))
                .child(act("new-tool", l.t("New", "Новый"), c, |s, w, c| {
                    s.init_tool(w, c)
                }))
                .child(act(
                    "packages",
                    l.t("Signed packages", "Подписанные пакеты"),
                    c,
                    |s, _, _| s.desk.data["package"] = true.into(),
                )),
        );
        if d["package"] == true {
            return body.child(self.package_panel(false, c));
        }
        let invalid = d["json_error"].is_string();
        let op = |k: &'static str, label: &'static str| {
            act(k, label, c, move |s, w, c| {
                if let Err(e) = s.tool_op(k, w, c) {
                    s.error = Some(e.to_string())
                }
            })
        };
        let hidden = self.desk.json_hidden;
        let header = h_flex()
            .gap_2()
            .child(
                act(
                    "toggle-json",
                    if hidden {
                        l.t("Show JSON", "Показать JSON")
                    } else {
                        l.t("Hide JSON", "Свернуть JSON")
                    },
                    c,
                    |s, _, _| {
                        s.desk.json_hidden = !s.desk.json_hidden;
                    },
                )
                .icon(if hidden {
                    I::ChevronRight
                } else {
                    I::ChevronDown
                })
                .ghost(),
            )
            .when(invalid, |r| {
                r.child(
                    div()
                        .text_color(c.theme().danger)
                        .child(l.t("Invalid JSON", "Ошибка JSON")),
                )
            })
            .child(div().flex_1())
            .when(
                d["output"]["event"].is_object() || d["output"]["event"] == "timeout",
                |v| {
                    v.child(
                        act(
                            "test-from-result",
                            l.t("Create test from result", "Создать тест из результата"),
                            c,
                            |s, w, c| {
                                if let Err(e) = s.open_tests(true, w, c) {
                                    s.error = Some(format!("{e:#}"))
                                }
                            },
                        )
                        .icon(I::Plus),
                    )
                },
            )
            .child(
                act("tool-tests", l.t("Tests", "Тесты"), c, |s, w, c| {
                    if let Err(e) = s.open_tests(false, w, c) {
                        s.error = Some(format!("{e:#}"))
                    }
                })
                .disabled(invalid)
                .icon(I::Check),
            )
            .child(
                op("save-tool", l.t("Save", "Сохранить"))
                    .disabled(invalid)
                    .primary(),
            );
        let panes = h_flex()
            .items_start()
            .gap_4()
            .border_t_1()
            .pt_3()
            .border_color(c.theme().border)
            .child(self.tool_form(invalid, c))
            .when(!hidden, |r| r.child(self.json_panel(invalid, c)));
        body = body.child(card(c).child(header).child(panes)).child(
            field_row()
                .child(select(
                    "project-test",
                    d["project"]
                        .as_str()
                        .unwrap_or(l.t("Project", "Проект"))
                        .to_owned(),
                    keys(&self.desk.settings["projects"]),
                    c,
                    |s, v, _, _| {
                        s.desk.data["output"] = Value::Null;
                        s.desk.data["project"] = v.into()
                    },
                ))
                .child(self.field("test-target", l.t("Target", "Цель"), c))
                .child(op("preview", l.t("Test command", "Пробный запуск")).disabled(invalid)),
        );
        if !d["output"].is_null() {
            body = body.child(card(c).child(code(format!("{:#}", d["output"]), c)))
        }
        body.child(
            field_row()
                .child(self.field("sample", l.t("Parser sample", "Пример вывода"), c))
                .child(op("parse", l.t("Test parser", "Проверить разбор")).disabled(invalid)),
        )
    }
}
