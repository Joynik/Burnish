use super::*;
fn duplicate(s: &Value, factory: &Value, name: &str) -> Value {
    let mut next = s.clone();
    let steps = rows(&factory["profiles"][name]);
    for i in 1.. {
        let suffix = format!("-copy{i}");
        let profile = format!("{name}{suffix}");
        if !s["profiles"][&profile].is_null()
            || steps
                .iter()
                .any(|k| !s["presets"][format!("{}{suffix}", string(k))].is_null())
        {
            continue;
        }
        let mut list = vec![];
        for step in steps {
            let key = string(step);
            let id = format!("{key}{suffix}");
            next["presets"][&id] = factory["presets"][&key].clone();
            list.push(id)
        }
        next["profiles"][profile] = json!(list);
        break;
    }
    next
}
impl Workspace {
    pub fn factory(&self, c: &Cx) -> Div {
        let l = self.locale;
        let mut body = stack().child(hint(
            l.t(
                "Copy a built-in profile and all its presets.",
                "Копия заводского профиля получит отдельные пресеты.",
            ),
            c,
        ));
        for name in keys(&self.desk.data["profiles"]) {
            body = body.child(
                card(c).child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .child(title(name.clone()).w_48().truncate())
                        .child(
                            hint(join(&self.desk.data["profiles"][&name]), c)
                                .flex_1()
                                .min_w_0(),
                        )
                        .child(act(
                            format!("copy-{name}"),
                            l.t("Duplicate", "Копировать"),
                            c,
                            move |s, w, c| {
                                s.save(duplicate(&s.desk.settings, &s.desk.data, &name), w, c)
                            },
                        )),
                ),
            )
        }
        body
    }
    pub fn edit_preset(&mut self, name: String, w: &mut Window, c: &mut Cx) {
        let preset = self
            .desk
            .drafts
            .get(&name)
            .cloned()
            .unwrap_or_else(|| self.desk.settings["presets"][&name].clone());
        self.desk.preset = name;
        self.desk.draft = preset.clone();
        for k in ["rules", "ignore"] {
            self.put(k, join(&preset[k]), w, c)
        }
        self.put("timeout", display(&preset["timeout"]), w, c);
        self.put("directory", string(&preset["directory"]), w, c);
        self.put("suffix", "", w, c);
        self.desk.data = Value::Null;
    }
    pub fn keep_draft(&mut self, c: &App) {
        let draft = self.form_values(c);
        self.desk
            .drafts
            .insert(self.desk.preset.clone(), draft.clone());
        self.desk.draft = draft;
    }
    fn form_values(&self, c: &App) -> Value {
        let mut v = self.desk.draft.clone();
        for k in ["rules", "ignore"] {
            v[k] = json!(csv(&self.read(k, c)))
        }
        v["timeout"] = json!(self.read("timeout", c));
        v["directory"] = json!(self.read("directory", c));
        v
    }
    pub fn candidate(&self, c: &App) -> Result<Value> {
        let mut v = self.form_values(c);
        let n = string(&v["timeout"]).trim().parse::<u64>()?;
        ensure!(n > 0, "timeout > 0");
        v["timeout"] = json!(n);
        let dir = string(&v["directory"]);
        v["directory"] = if dir.is_empty() {
            json!(".")
        } else {
            json!(dir)
        };
        Ok(v)
    }
    fn stage(&mut self, mode: &str, w: &mut Window, c: &mut Cx) {
        let mut draft = match self.candidate(c) {
            Ok(v) => v,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        let name = self.desk.preset.clone();
        let mut next = self.desk.settings.clone();
        match mode {
            "impact" | "compare" => {
                let project = self.desk.target.clone().or_else(|| self.project.clone());
                let data = json!({"project":project,"candidate":draft,"execute":mode=="compare","name":name});
                self.call("preview_preset", data, w, c, move |s, v, _, _| {
                    s.desk.data = json!({"result":v,"draft":draft,"project":project})
                })
            }
            "copy" | "inherit" => {
                let suffix = self.read("suffix", c);
                let id = format!("{}-{suffix}", name.split('-').next().unwrap_or_default());
                if suffix.is_empty()
                    || !suffix
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                    || !next["presets"][&id].is_null()
                {
                    self.error = Some(
                        self.locale
                            .t(
                                "Use a unique suffix (A-Z, 0-9, _)",
                                "Укажите уникальное имя (A-Z, 0-9, _)",
                            )
                            .into(),
                    );
                    return;
                }
                if mode == "inherit" {
                    draft["parent"] = json!(name);
                    draft["rules"] = json!([]);
                    draft["ignore"] = json!([])
                } else {
                    let parent = &next["presets"][string(&draft["parent"])];
                    for k in ["rules", "ignore"] {
                        draft[k] = json!([rows(&parent[k]), rows(&draft[k])].concat())
                    }
                    draft["parent"] = json!("")
                }
                next["presets"][&id] = draft;
                self.call("save", next, w, c, move |s, v, w, c| {
                    s.desk.settings = v;
                    s.edit_preset(id, w, c)
                })
            }
            _ => {
                next["presets"][&name] = draft;
                self.ask(
                    format!(
                        "{}  {name}?",
                        self.locale
                            .t("Apply to all profiles using", "Изменить во всех профилях")
                    ),
                    move |s, w, c| {
                        s.call("save", next, w, c, move |s, v, w, c| {
                            s.desk.settings = v;
                            s.desk.drafts.remove(&name);
                            s.edit_preset(name, w, c);
                            s.desk.notice = s.locale.t("Saved", "Сохранено").into()
                        })
                    },
                )
            }
        }
    }
    pub fn presets(&self, c: &Cx) -> Div {
        let l = self.locale;
        let name = &self.desk.preset;
        let p = &self.desk.draft;
        let target = self.desk.target.as_ref().or(self.project.as_ref());
        let tool = self.catalog_tool();
        let base = rgb(self.accents.get(c.theme().is_dark())).into();
        let switch = |k: &'static str, label: &'static str| {
            gpui_kit::component::switch::Switch::new(SharedString::from(format!("preset-{k}")))
                .small()
                .label(label)
                .checked(p[k] == true)
                .disabled(
                    self.desk.busy
                        || self.desk.confirm.is_some()
                        || (k == "project_mode" && name.starts_with("bun")),
                )
                .on_change(c.listener(move |s, v: &bool, _, c| {
                    s.desk.draft[k] = json!(*v);
                    c.notify()
                }))
        };
        let header = line()
            .child(
                div()
                    .text_base()
                    .child(crate::report_bar::tool_name(&tool).to_owned()),
            )
            .child(select(
                "preset",
                name.clone(),
                keys(&self.desk.settings["presets"]),
                c,
                |s, name, w, c| {
                    s.keep_draft(c);
                    s.edit_preset(name, w, c)
                },
            ))
            .child(
                hint(
                    if p["parent"] == "" {
                        l.t("Global", "Глобальный").to_owned()
                    } else {
                        format!("{} · {}", l.t("Parent", "Основа"), string(&p["parent"]))
                    },
                    c,
                )
                .text_xs()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(c.theme().sidebar),
            )
            .child(div().flex_1())
            .child(
                act(
                    "discard",
                    l.t("Discard", "Сбросить"),
                    c,
                    |s, w, c| {
                        s.desk.drafts.remove(&s.desk.preset);
                        s.edit_preset(s.desk.preset.clone(), w, c)
                    },
                )
                .ghost(),
            )
            .child(
                act("apply", l.t("Apply", "Применить"), c, |s, w, c| {
                    s.stage("save", w, c)
                })
                .icon(gpui_kit::component::IconName::Check)
                .primary()
                .bg(base)
                .text_color(accent::ink(base)),
            );
        let group = |title: &'static str, control| {
            v_flex()
                .rounded_lg()
                .overflow_hidden()
                .border_1()
                .border_color(c.theme().border)
                .child(
                    h_flex()
                        .px_3()
                        .py_2()
                        .bg(c.theme().sidebar)
                        .child(div().text_base().child(title))
                        .child(div().flex_1())
                        .child(control),
                )
        };
        let rules = group(
            l.t("Rules", "Правила"),
            switch("project_mode", l.t("Project config", "Настройки проекта")),
        )
        .child(
            h_flex()
                .items_end()
                .gap_3()
                .p_3()
                .child(self.field("rules", l.t("Include", "Включить"), c))
                .child(self.field("ignore", l.t("Ignore", "Исключить"), c))
                .child(
                    nav(
                        "catalog",
                        l.t("Rule catalog", "Каталог правил"),
                        Page::Catalog,
                        c,
                    )
                    .disabled(!matches!(tool.as_str(), "ruff" | "ty" | "clippy")),
                ),
        )
        .when(matches!(tool.as_str(), "ruff" | "bunlint"), |rules| {
            rules.child(line().px_3().pb_3().child(if tool == "ruff" {
                switch("preview", l.t("Preview rules", "Экспериментальные правила"))
            } else {
                switch("errors_only", l.t("Errors only", "Только ошибки"))
            }))
        });
        let run = group(
            l.t("Execution", "Запуск"),
            switch("disabled", l.t("Disable step", "Отключить шаг")),
        )
        .child(
            h_flex()
                .p_3()
                .gap_3()
                .child(self.field("directory", l.t("Working directory", "Рабочая папка"), c))
                .child(h_flex().w_32().child(self.field(
                    "timeout",
                    l.t("Timeout · s", "Тайм-аут · с"),
                    c,
                ))),
        )
        .child(
            line()
                .px_3()
                .pb_3()
                .child(switch(
                    "stop_on_error",
                    l.t("Stop on error", "Стоп при сбое"),
                ))
                .child(div().flex_1())
                .child(switch(
                    "stop_on_findings",
                    l.t("Stop on findings", "Стоп при замечаниях"),
                )),
        );
        stack()
            .child(header)
            .child(rules)
            .child(run)
            .child(
                card(c)
                    .p_3()
                    .child(
                        line()
                            .child(hint(l.t("Draft", "Черновик"), c))
                            .child(choice_menu(
                                Button::new("preset-project")
                                    .small()
                                    .h_8()
                                    .outline()
                                    .label(
                                        target
                                            .and_then(|p| p.file_name())
                                            .map(|n| n.to_string_lossy().into_owned())
                                            .unwrap_or_else(|| l.t("Project", "Проект").into()),
                                    )
                                    .tooltip(
                                        target.map(|p| p.display().to_string()).unwrap_or_else(
                                            || l.t("Select project", "Выберите проект").into(),
                                        ),
                                    )
                                    .icon(gpui_kit::component::IconName::ChevronDown),
                                keys(&self.desk.settings["projects"])
                                    .into_iter()
                                    .map(|path| {
                                        let checked = target
                                            .is_some_and(|p| p == std::path::Path::new(&path));
                                        (path.clone(), path, checked)
                                    })
                                    .collect(),
                                c,
                                |s, v, _, _| {
                                    s.desk.target = Some(v.into());
                                    s.desk.data = Value::Null
                                },
                            ))
                            .child(div().flex_1())
                            .child(act(
                                "impact",
                                l.t("Impact", "Влияние"),
                                c,
                                |s, w, c| s.stage("impact", w, c),
                            ))
                            .child(
                                act(
                                    "compare",
                                    l.t("Test draft", "Проверить черновик"),
                                    c,
                                    |s, w, c| s.stage("compare", w, c),
                                )
                                .disabled(target.is_none()),
                            ),
                    )
                    .when_some(target, |card, path| {
                        card.child(hint(path.display().to_string(), c).text_xs())
                    })
                    .when(
                        !self.desk.data.is_null()
                            && self.candidate(c).ok().as_ref() == Some(&self.desk.data["draft"]),
                        |v| v.child(impact(l, &self.desk.data["result"], c)),
                    ),
            )
            .child(
                field_row()
                    .child(self.field("suffix", l.t("New suffix", "Новое имя"), c))
                    .child(act(
                        "duplicate",
                        l.t("Duplicate", "Копировать"),
                        c,
                        |s, w, c| s.stage("copy", w, c),
                    ))
                    .child(
                        act(
                            "inherit",
                            l.t("Inherit", "Наследовать"),
                            c,
                            |s, w, c| s.stage("inherit", w, c),
                        )
                        .disabled(p["parent"] != ""),
                    ),
            )
    }
}
#[cfg(test)]
mod tests {
    use serde_json::json;
    #[test]
    fn factory_copy_does_not_override_a_preset() {
        let old = json!({"profiles":{},"presets":{"ruff-light-copy1":{"rules":["X"]}}});
        let factory = json!(burnish::settings::Settings::default());
        let new = super::duplicate(&old, &factory, "python-light");
        assert_eq!(new["profiles"]["python-light-copy2"][0], "ruff-light-copy2");
        assert_eq!(
            old["presets"]["ruff-light-copy1"],
            new["presets"]["ruff-light-copy1"]
        )
    }

    #[gpui_kit::test]
    async fn invalid_timeout_does_not_discard_other_unsaved_fields(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::{Page, Workspace};
        use gpui_kit::{AppContext, WindowOptions};
        cx.update(gpui_kit::init);
        let (win, workspace) = cx
            .update(|c| {
                gpui_kit::open_window(WindowOptions::default(), c, |w, c| {
                    c.new(|c| Workspace::new(None, w, c))
                })
            })
            .await
            .unwrap();
        cx.update_window(win, |_, w, c| {
            workspace.update(c, |s, c| {
                s.desk.settings = json!(burnish::settings::Settings::default());
                s.go(Page::Presets, w, c)
            });
            workspace.update(c, |s, c| {
                s.put("timeout", "", w, c);
                s.put("directory", "nested", w, c);
                s.go(Page::Profiles, w, c);
                s.go(Page::Presets, w, c);
                assert_eq!(s.read("directory", c), "nested");
                assert_eq!(s.read("timeout", c), "");
                assert!(s.candidate(c).is_err());
            })
        })
        .unwrap()
    }
    #[gpui_kit::test]
    async fn preset_switches_edit_only_the_draft_until_applied(cx: &mut gpui_kit::TestAppContext) {
        use super::{Page, Workspace};
        use gpui_kit::{AppContext, WindowOptions, test::TestWindowExt};
        cx.update(gpui_kit::init);
        let (win, workspace) = cx
            .update(|c| {
                gpui_kit::open_window(WindowOptions::default(), c, |w, c| {
                    c.new(|c| Workspace::new(None, w, c))
                })
            })
            .await
            .unwrap();
        cx.update_window(win, |_, w, c| {
            workspace.update(c, |s, c| {
                s.desk.settings = json!(burnish::settings::Settings::default());
                s.go(Page::Presets, w, c)
            });
            w.render_frame(c);
            let before = workspace.read(c).candidate(c).unwrap();
            for key in ["preview", "stop_on_findings"] {
                w.click(gpui_kit::SharedString::from(format!("preset-{key}")), c);
                let s = workspace.read(c);
                assert_eq!(s.candidate(c).unwrap()[key], before[key] != true);
                assert_eq!(
                    s.desk.settings["presets"]["ruff-standard"][key],
                    before[key]
                );
            }
            w.click("discard", c);
            assert_eq!(workspace.read(c).candidate(c).unwrap(), before);
        })
        .unwrap()
    }
}
