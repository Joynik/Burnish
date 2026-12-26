use super::*;
const FORMATS: [&str; 5] = ["text", "json", "jsonl", "regex", "sarif"];
fn base() -> Value {
    json!({"executable":"","args":["{target}"],"scope":"native","parser":{"format":"json","fields":{},"records":"","pattern":""},"trusted":false,"config":"","extension":"toml","stream":"stdout","findings":[1],"variables":{}})
}
fn templates() -> Value {
    serde_json::from_str(include_str!("templates.json")).expect("bundled templates")
}
fn template(name: &str) -> Value {
    let t = &templates()[name];
    let mut d = base();
    d["executable"] = t[1].clone();
    d["args"] = t[2].clone();
    d["scope"] = if rows(&d["args"]).contains(&json!("{target}")) {
        "native"
    } else {
        "project"
    }
    .into();
    d["parser"] = if name == "shellcheck" {
        json!({"format":"json","fields":{"severity":"level","rule":"code"}})
    } else {
        json!({"format":"text"})
    };
    d["findings"] = match name {
        "pylint" => json!((1..=15).map(|i| 2 * i).collect::<Vec<_>>()),
        "tsc" => json!([1, 2]),
        _ => json!([1]),
    };
    d
}
fn register(mut next: Value, editing: &str, id: &str, lang: &str, d: Value) -> Result<Value> {
    ensure!(
        burnish::cases::valid_id(id) && !string(&d["executable"]).is_empty(),
        "Invalid ID or executable"
    );
    ensure!(
        editing == id || next["tools"][id].is_null(),
        "ID already exists"
    );
    ensure!(
        d["scope"] != "native" || rows(&d["args"]).contains(&json!("{target}")),
        "Missing {{target}}"
    );
    ensure!(
        d["scope"] != "filter" || d["parser"]["format"] != "text",
        "Filtering requires structured output"
    );
    next["tools"][id] = d;
    if editing != id {
        let key = format!("{id}-standard");
        let profile = format!("{lang}-standard");
        if next["presets"][&key].is_null() {
            next["presets"][&key] = json!({"directory":".","timeout":120})
        }
        if next["tools"][id]["trusted"] != true {
            return Ok(next);
        }
        let mut steps = rows(&next["profiles"][&profile]).to_vec();
        if !steps.contains(&json!(key)) {
            steps.push(json!(key))
        }
        next["profiles"][&profile] = json!(steps);
        if next["levels"][&profile].is_null() {
            next["levels"][&profile] = json!(profile)
        }
    }
    Ok(next)
}
impl Workspace {
    pub fn init_tool(&mut self, w: &mut Window, c: &mut Cx) {
        self.desk.data = json!({"language":"python","project":self.project,"kind":"tool"});
        self.area("sample", r#"[{"message":"Example"}]"#, w, c);
        self.area("signed", "", w, c);
        self.put("package-id", "", w, c);
        self.put("test-target", "", w, c);
        self.load_tool("", base(), false, w, c)
    }
    fn args(&self, c: &App) -> Vec<String> {
        (0..self.desk.data["count"].as_u64().unwrap_or_default())
            .map(|i| self.read(&format!("arg-{i}"), c))
            .collect()
    }
    fn set_args(&mut self, args: &[String], w: &mut Window, c: &mut Cx) {
        self.desk.data["trusted"] = false.into();
        self.desk.data["output"] = Value::Null;
        self.desk.data["count"] = json!(args.len());
        for (i, arg) in args.iter().enumerate() {
            self.put(&format!("arg-{i}"), arg.clone(), w, c)
        }
    }
    pub(super) fn load_tool(
        &mut self,
        name: &str,
        mut d: Value,
        editing: bool,
        w: &mut Window,
        c: &mut Cx,
    ) {
        if !d["executable"].is_string()
            || !d["args"]
                .as_array()
                .is_some_and(|a| a.iter().all(Value::is_string))
            || !FORMATS.contains(&string(&d["parser"]["format"]).as_str())
        {
            self.error = Some(
                self.locale
                    .t("Invalid definition", "Некорректное описание")
                    .into(),
            );
            return;
        }
        self.desk.data["editing"] = json!(if editing { name } else { "" });
        self.put("tool-name", name.to_owned(), w, c);
        self.put("command", string(&d["executable"]), w, c);
        let args = rows(&d["args"]).iter().map(string).collect::<Vec<_>>();
        self.set_args(&args, w, c);
        self.desk.data["scope"] = d["scope"]
            .as_str()
            .unwrap_or(if args.iter().any(|v| v == "{target}") {
                "native"
            } else {
                "project"
            })
            .into();
        self.desk.data["format"] = d["parser"]["format"].clone();
        self.desk.data["output"] = Value::Null;
        self.desk.data["trusted"] = if editing {
            d["trusted"].clone()
        } else {
            false.into()
        };
        d["trusted"] = false.into();
        self.area("advanced", format!("{d:#}"), w, c)
    }
    pub(super) fn definition(&self, c: &App) -> Result<Value> {
        let mut d: Value = serde_json::from_str(&self.read("advanced", c))?;
        ensure!(d.is_object() && d["parser"].is_object(), "Invalid parser");
        d["executable"] = json!(self.read("command", c));
        d["args"] = json!(self.args(c));
        d["scope"] = self.desk.data["scope"].clone();
        d["parser"]["format"] = self.desk.data["format"].clone();
        d["trusted"] = false.into();
        Ok(d)
    }
    fn tool_op(&mut self, op: &str, w: &mut Window, c: &mut Cx) -> Result<()> {
        let mut d = self.definition(c)?;
        let data = &self.desk.data;
        let id = self.read("tool-name", c);
        match op {
            "parse" => self.call(
                "parse",
                json!({"parser":d["parser"],"sample":self.read("sample",c)}),
                w,
                c,
                |s, v, _, _| s.desk.data["output"] = v,
            ),
            "export" => self.area("advanced", format!("{d:#}"), w, c),
            "preview" => {
                d["trusted"] = true.into();
                let payload = json!({"project":data["project"],"target":self.read("test-target",c),"definition":d});
                self.ask(
                    format!(
                        "{}  {}  {} · {}",
                        self.locale.t("Run once?", "Запустить один раз?"),
                        string(&d["executable"]),
                        d["args"],
                        string(&data["project"])
                    ),
                    move |s, w, c| {
                        s.desk.data["output"] = Value::Null;
                        s.call("preview_tool", payload, w, c, |s, v, _, _| {
                            s.desk.data["output"] = v
                        })
                    },
                )
            }
            _ => {
                d["trusted"] = data["trusted"].clone();
                let next = register(
                    self.desk.settings.clone(),
                    &string(&data["editing"]),
                    &id,
                    &string(&data["language"]),
                    d.clone(),
                )?;
                let attach = data["editing"] != id && data["trusted"] == true;
                let save = move |s: &mut Self, w: &mut Window, c: &mut Cx| {
                    s.call("save", next, w, c, move |s, v, w, c| {
                        s.desk.settings = v;
                        s.load_tool(&id, d, true, w, c);
                        s.desk.notice = s.locale.t("Saved", "Сохранено").into()
                    })
                };
                if data["trusted"] == true {
                    self.ask(
                        format!(
                            "{}  {}  {}{}",
                            self.locale.t("Trust and save?", "Доверять и сохранить?"),
                            self.read("command", c),
                            json!(self.args(c)),
                            if attach {
                                format!(
                                    "\n{} {}-standard",
                                    self.locale.t("Add to profile", "Добавить в профиль"),
                                    string(&data["language"])
                                )
                            } else {
                                String::new()
                            }
                        ),
                        save,
                    )
                } else {
                    save(self, w, c)
                }
            }
        }
        Ok(())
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
                .child(
                    act("tool-tests", l.t("Tests", "Тесты"), c, |s, w, c| {
                        if let Err(e) = s.open_tests(false, w, c) {
                            s.error = Some(format!("{e:#}"))
                        }
                    })
                    .icon(gpui_kit::component::IconName::Check),
                )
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
        let mut settings = card(c).child(
            line()
                .child(self.field("tool-name", "ID", c))
                .child(self.field("command", l.t("Executable", "Программа"), c)),
        );
        for i in 0..self.desk.data["count"].as_u64().unwrap_or_default() as usize {
            settings = settings.child(
                field_row()
                    .child(self.field(&format!("arg-{i}"), format!("argv · {}", i + 1), c))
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
                        .disabled(i == 0),
                    )
                    .child(named(
                        act(format!("del-arg-{i}"), "×", c, move |s, w, c| {
                            let mut a = s.args(c);
                            a.remove(i);
                            s.set_args(&a, w, c)
                        }),
                        format!("{} · {}", l.t("Remove argument", "Удалить аргумент"), i + 1),
                    )),
            )
        }
        let mut bar = line().child(act(
            "append",
            l.t("Add argument", "Добавить аргумент"),
            c,
            |s, w, c| {
                let mut a = s.args(c);
                a.push(String::new());
                s.set_args(&a, w, c)
            },
        ));
        for (k, items) in [
            (
                "language",
                vec!["python", "rust", "javascript", "shell", "markdown", "toml"],
            ),
            ("scope", vec!["native", "filter", "project"]),
            ("format", FORMATS.to_vec()),
        ] {
            bar = bar.child(select(
                k,
                string(&d[k]),
                items.into_iter().map(String::from).collect(),
                c,
                move |s, v, _, _| {
                    s.desk.data["output"] = Value::Null;
                    s.desk.data[k] = v.into();
                    s.desk.data["trusted"] = false.into()
                },
            ))
        }
        let members = keys(&self.desk.settings["profiles"])
            .into_iter()
            .filter(|p| {
                rows(&self.desk.settings["profiles"][p])
                    .iter()
                    .any(|step| string(step).starts_with(&format!("{}-", string(&d["editing"]))))
            })
            .collect::<Vec<_>>();
        let op = |k: &'static str, label: &'static str| {
            act(k, label, c, move |s, w, c| {
                if let Err(e) = s.tool_op(k, w, c) {
                    s.error = Some(e.to_string())
                }
            })
        };
        body = body
            .child(
                settings
                    .child(bar)
                    .child(hint(
                        if string(&d["editing"]).is_empty() {
                            if d["trusted"] == true {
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
                        } else {
                            members.join("  ·  ")
                        },
                        c,
                    ))
                    .child(
                        line()
                            .child(
                                act(
                                    "trusted",
                                    l.t("Trust command", "Доверять команде"),
                                    c,
                                    |s, _, _| {
                                        s.desk.data["trusted"] =
                                            json!(s.desk.data["trusted"] != true)
                                    },
                                )
                                .selected(d["trusted"] == true),
                            )
                            .child(op("save-tool", l.t("Save", "Сохранить")).primary()),
                    ),
            )
            .child(
                line()
                    .child(self.field("sample", l.t("Parser sample", "Пример вывода"), c))
                    .child(self.field(
                        "advanced",
                        l.t("Advanced definition · JSON", "Расширенное описание · JSON"),
                        c,
                    )),
            )
            .child(
                line()
                    .child(op("parse", l.t("Test parser", "Проверить разбор")))
                    .child(op("export", l.t("Export JSON", "Экспорт JSON")))
                    .child(act(
                        "import-json",
                        l.t("Import JSON", "Импорт JSON"),
                        c,
                        |s, w, c| match serde_json::from_str::<Value>(&s.read("advanced", c)) {
                            Ok(mut v) => {
                                if v.is_object() {
                                    v["trusted"] = false.into()
                                }
                                s.load_tool(
                                    &s.read("tool-name", c),
                                    v,
                                    s.desk.data["editing"] == s.read("tool-name", c),
                                    w,
                                    c,
                                )
                            }
                            Err(e) => s.error = Some(e.to_string()),
                        },
                    )),
            )
            .child(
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
                    .child(op("preview", l.t("Test command", "Пробный запуск"))),
            );
        if !d["output"].is_null() {
            body = body.child(
                card(c)
                    .when(
                        d["output"]["event"].is_object() || d["output"]["event"] == "timeout",
                        |v| {
                            v.child(
                                line().child(
                                    act(
                                        "test-from-result",
                                        l.t(
                                            "Create test from result",
                                            "Создать тест из результата",
                                        ),
                                        c,
                                        |s, w, c| {
                                            if let Err(e) = s.open_tests(true, w, c) {
                                                s.error = Some(format!("{e:#}"))
                                            }
                                        },
                                    )
                                    .icon(gpui_kit::component::IconName::Plus),
                                ),
                            )
                        },
                    )
                    .child(code(format!("{:#}", d["output"]), c)),
            )
        }
        body
    }
    pub(super) fn clear_verification(&mut self) {
        self.desk.data["diff"] = Value::Null;
        self.desk.data["verified"] = Value::Null;
    }

    fn package_action(&mut self, catalog: bool, action: &'static str, w: &mut Window, c: &mut Cx) {
        let kind = string(&self.desk.data["kind"]);
        let id = self.read("package-id", c);
        let text = self.read("signed", c);
        let key = json!([id, kind, text]);
        if action == "install" && self.desk.data["verified"] != key {
            self.error = Some(
                self.locale
                    .t("Verify this version first", "Проверьте эту версию")
                    .into(),
            );
            return;
        }
        let (op, payload) = if catalog {
            (
                if action == "preview" {
                    "preview_catalog"
                } else {
                    "update_catalog"
                },
                json!({"tool":self.catalog_tool(),"text":(action!="rollback").then_some(&text)}),
            )
        } else {
            (
                "editor_package",
                json!({"kind":kind,"id":id,"text":text,"action":action}),
            )
        };
        let invoke = move |s: &mut Self, w: &mut Window, c: &mut Cx| {
            s.call(op, payload, w, c, move |s, v, w, c| {
                if v.is_null() {
                    s.error = Some(
                        s.locale
                            .t("No active package", "Нет активного пакета")
                            .into(),
                    );
                    return;
                }
                if action == "preview" {
                    if s.read("package-id", c) != id
                        || string(&s.desk.data["kind"]) != kind
                        || s.read("signed", c) != text
                    {
                        s.clear_verification();
                        return;
                    }
                    s.desk.data["verified"] = key;
                    s.desk.data["diff"] = v;
                    return;
                }
                if catalog {
                    s.load_catalog(w, c);
                    return;
                }
                let mut draft = v["data"].clone();
                let mut name = id;
                let mut editing = false;
                if kind == "parser" {
                    let Ok(mut def) = s.definition(c) else {
                        s.error = Some(s.locale.t("Invalid draft", "Проверьте черновик").into());
                        return;
                    };
                    def["parser"] = draft;
                    draft = def;
                    name = s.read("tool-name", c);
                    editing = s.desk.data["editing"] == name;
                }
                s.load_tool(&name, draft, editing, w, c);
                s.desk.data["trusted"] = false.into();
                s.desk.data["package"] = false.into();
                s.clear_verification();
                s.area("signed", "", w, c);
            })
        };
        match action {
            "install" => self.ask(
                self.locale.t(
                    "Install the verified package?",
                    "Установить проверенный пакет?",
                ),
                invoke,
            ),
            "rollback" => self.ask(
                self.locale
                    .t("Restore previous package?", "Вернуть предыдущий пакет?"),
                invoke,
            ),
            _ => invoke(self, w, c),
        }
    }
    pub fn package_panel(&self, catalog: bool, c: &Cx) -> Div {
        let l = self.locale;
        let d = &self.desk.data;
        let action = |op: &'static str, label: &'static str| {
            act(format!("pack-{op}"), label, c, move |s, w, c| {
                s.package_action(catalog, op, w, c)
            })
        };
        let mut pane = card(c).child(line().child(act(
            "close-pack",
            l.t("Back", "Назад"),
            c,
            |s, _, _| {
                s.desk.data["package"] = false.into();
                s.desk.data["update"] = false.into()
            },
        )));
        if !catalog {
            pane = pane.child(
                field_row()
                    .child(select(
                        "kind",
                        string(&d["kind"]),
                        vec!["tool".into(), "parser".into()],
                        c,
                        |s, v, _, _| {
                            if s.desk.data["kind"] != v {
                                s.clear_verification();
                                s.desk.data["kind"] = v.into();
                            }
                        },
                    ))
                    .child(self.field("package-id", "ID", c))
                    .child(action("load", l.t("Load active", "Загрузить текущий"))),
            )
        }
        pane = pane
            .child(self.field("signed", l.t("Signed JSON", "Подписанный JSON"), c))
            .child(
                line()
                    .child(action(
                        "preview",
                        l.t("Verify and review", "Проверить подпись и содержимое"),
                    ))
                    .child(action("rollback", l.t("Roll back", "Откатить"))),
            );
        if !d["diff"].is_null() {
            pane = pane
                .child(code(format!("{:#}", d["diff"]), c))
                .child(line().child(action("install", l.t("Install", "Установить"))))
        }
        pane
    }
}
#[cfg(test)]
mod tests {
    use super::{json, keys, register, template, templates};
    #[test]
    fn bundled_templates_only_request_diagnostics() {
        let data = templates();
        assert_eq!(keys(&data).len(), 13);
        for name in keys(&data) {
            let tool = template(&name);
            assert!(!tool["executable"].as_str().unwrap().is_empty());
            let args = tool["args"].as_array().unwrap();
            assert!(
                args.iter()
                    .all(|a| !matches!(a.as_str(), Some("--fix" | "--write" | "--apply")))
            );
            if name == "bunfmt" {
                assert!(args.contains(&json!("--check")));
            }
            if name == "bunlint" {
                assert!(args.contains(&json!("--no-script")));
            }
        }
    }

    #[test]
    fn templates_start_untrusted() {
        for k in keys(&templates()) {
            let d = template(&k);
            assert_eq!(d["trusted"], false);
            serde_json::from_value::<burnish::custom::Tool>(d).unwrap();
        }
    }
    #[test]
    fn editing_a_tool_preserves_its_actual_profile_memberships() {
        let settings = json!({
            "profiles":{"python-standard":["ruff-standard"], "shell-standard":["shellcheck-standard"], "custom":["shellcheck-alt"]},
            "tools":{"shellcheck":template("shellcheck")}
        });
        let next = register(
            settings.clone(),
            "shellcheck",
            "shellcheck",
            "python",
            template("shellcheck"),
        )
        .unwrap();
        assert_eq!(next["profiles"], settings["profiles"]);
    }

    #[test]
    fn untrusted_tools_stay_out_of_active_profiles() {
        let settings = json!(burnish::settings::Settings::default());
        let mut d = template("mypy");
        let next = register(settings.clone(), "", "mypy", "python", d.clone()).unwrap();
        assert!(next["presets"]["mypy-standard"].is_object());
        assert_eq!(next["profiles"], settings["profiles"]);
        assert_eq!(next["levels"], settings["levels"]);
        d["trusted"] = json!(true);
        let trusted = register(settings, "", "mypy", "python", d).unwrap();
        assert!(
            trusted["profiles"]["python-standard"]
                .as_array()
                .unwrap()
                .contains(&json!("mypy-standard"))
        );
    }
    #[test]
    fn custom_names_do_not_replace_builtin_or_existing_tools() {
        let s = json!(burnish::settings::Settings::default());
        let d = template("mypy");
        assert!(register(s.clone(), "", "ruff", "python", d.clone()).is_err());
        let next = register(s, "", "mypy", "python", d.clone()).unwrap();
        assert!(register(next, "", "mypy", "python", d).is_err());
    }
}

#[cfg(test)]
mod trust_tests {
    use super::{Workspace, base, json};
    use gpui_kit::{AppContext, TestAppContext, WindowOptions, test::TestWindowExt};

    #[gpui_kit::test]
    async fn imported_definition_cannot_grant_itself_trust(cx: &mut TestAppContext) {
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
                s.go(crate::Page::Tools, w, c);
                let mut original = base();
                original["executable"] = json!("/bin/echo");
                s.load_tool("fixture", original.clone(), true, w, c);
                original["trusted"] = true.into();
                original["executable"] = json!("/usr/bin/true");
                s.area("advanced", original.to_string(), w, c);
            });
            w.render_frame(c);
            w.click("import-json", c);
            let s = workspace.read(c);
            assert_eq!(s.read("command", c), "/usr/bin/true");
            assert_eq!(s.desk.data["trusted"], false);
            w.click("trusted", c);
            assert_eq!(workspace.read(c).desk.data["trusted"], true);
            w.click("append", c);
            assert_eq!(workspace.read(c).desk.data["trusted"], false);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn changing_package_id_hides_the_previous_install_action(cx: &mut TestAppContext) {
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
                s.go(crate::Page::Tools, w, c);
                s.desk.data["package"] = true.into();
                s.desk.data["verified"] = json!(["old", "tool", "signed"]);
                s.desk.data["diff"] = json!({"id":"old"});
                s.desk.inputs["package-id"].update(c, |input, c| input.set_value("next", w, c));
            });
        })
        .unwrap();
        cx.update(|c| {
            let d = &workspace.read(c).desk.data;
            assert!(d["diff"].is_null());
            assert!(d["verified"].is_null());
        });
    }
    #[gpui_kit::test]
    async fn selecting_the_current_editor_preserves_the_draft(cx: &mut TestAppContext) {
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
                s.go(crate::Page::Tools, w, c);
                s.put("tool-name", "draft", w, c);
            });
            w.render_frame(c);
            w.click("tools-editor", c);
            assert_eq!(workspace.read(c).read("tool-name", c), "draft");
        })
        .unwrap();
    }
}
