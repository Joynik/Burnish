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
    pub fn tool_tabs(&self, c: &Cx) -> Div {
        let l = self.locale;
        line().children(
            [
                ("paths", Page::Locations, l.t("Executables", "Программы")),
                ("presets", Page::Presets, l.t("Presets", "Пресеты")),
                ("profiles", Page::Profiles, l.t("Profiles", "Профили")),
                ("levels", Page::Levels, l.t("Levels", "Уровни")),
                ("factory", Page::Factory, l.t("Factory", "Заводские")),
                (
                    "tools-editor",
                    Page::Tools,
                    l.t("Tool editor", "Конструктор"),
                ),
                ("vars", Page::Variables, l.t("Variables", "Переменные")),
            ]
            .map(|(id, page, label)| {
                act(id, label, c, move |s, w, c| {
                    s.desk.local.clear();
                    s.go(page, w, c)
                })
                .ghost()
                .selected(self.desk.page == page)
            }),
        )
    }
    pub fn factory(&self, c: &Cx) -> Div {
        let l = self.locale;
        let mut body = stack().child(self.tool_tabs(c)).child(hint(
            l.t(
                "Copy a built-in profile and all its presets.",
                "Копия заводского профиля получит отдельные пресеты.",
            ),
            c,
        ));
        for name in keys(&self.desk.data["profiles"]) {
            body = body.child(
                card(c).child(
                    line()
                        .child(title(name.clone()))
                        .child(hint(join(&self.desk.data["profiles"][&name]), c))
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
        self.put("timeout", preset["timeout"].to_string(), w, c);
        self.put("directory", string(&preset["directory"]), w, c);
        self.put("suffix", "", w, c);
        self.desk.data = Value::Null;
    }
    pub fn candidate(&self, c: &App) -> Result<Value> {
        let mut v = self.desk.draft.clone();
        for k in ["rules", "ignore"] {
            v[k] = json!(csv(&self.read(k, c)))
        }
        let n = self.read("timeout", c).trim().parse::<u64>()?;
        ensure!(n > 0, "timeout > 0");
        v["timeout"] = json!(n);
        let dir = self.read("directory", c);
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
        let mut body = stack().child(self.tool_tabs(c)).child(
            line()
                .child(select(
                    "preset",
                    name.clone(),
                    keys(&self.desk.settings["presets"]),
                    c,
                    |s, name, w, c| {
                        if let Ok(v) = s.candidate(c) {
                            s.desk.drafts.insert(s.desk.preset.clone(), v);
                        }
                        s.edit_preset(name, w, c)
                    },
                ))
                .child(hint(string(&p["parent"]), c))
                .child(
                    nav(
                        "catalog",
                        l.t("Rule catalog", "Каталог правил"),
                        Page::Catalog,
                        c,
                    )
                    .disabled(!matches!(
                        self.catalog_tool().as_str(),
                        "ruff" | "ty" | "clippy"
                    )),
                )
                .child(div().flex_1())
                .child(act(
                    "discard",
                    l.t("Discard", "Сбросить"),
                    c,
                    |s, w, c| {
                        s.desk.drafts.remove(&s.desk.preset);
                        s.edit_preset(s.desk.preset.clone(), w, c)
                    },
                ))
                .child(
                    act("apply", l.t("Apply", "Применить"), c, |s, w, c| {
                        s.stage("save", w, c)
                    })
                    .primary(),
                ),
        );
        let mut toggles = line();
        for (k, label) in [
            ("disabled", l.t("Disable step", "Отключить шаг")),
            ("stop_on_error", l.t("Stop on error", "Стоп при сбое")),
            (
                "stop_on_findings",
                l.t("Stop on findings", "Стоп при замечаниях"),
            ),
            ("preview", l.t("Preview rules", "Экспериментальные правила")),
            ("project_mode", l.t("Project config", "Настройки проекта")),
            ("errors_only", l.t("Errors only", "Только ошибки")),
        ] {
            if k == "preview" && !name.starts_with("ruff-") {
                continue;
            }
            toggles = toggles.child(
                act(format!("preset-{k}"), label, c, move |s, _, _| {
                    s.desk.draft[k] = json!(s.desk.draft[k] != true)
                })
                .selected(p[k] == true)
                .disabled(k == "project_mode" && name.starts_with("bun")),
            )
        }
        body = body
            .child(
                card(c)
                    .child(
                        line()
                            .child(self.field(
                                "directory",
                                l.t("Working directory", "Рабочая папка"),
                                c,
                            ))
                            .child(self.field("timeout", l.t("Timeout · s", "Тайм-аут · с"), c)),
                    )
                    .child(toggles)
                    .child(
                        line()
                            .child(self.field("rules", l.t("Rules", "Правила"), c))
                            .child(self.field("ignore", l.t("Ignore", "Исключить"), c)),
                    ),
            )
            .child(
                card(c)
                    .child(
                        line()
                            .child(select(
                                "preset-project",
                                target
                                    .and_then(|p| p.file_name())
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| l.t("Project", "Проект").into()),
                                keys(&self.desk.settings["projects"]),
                                c,
                                |s, v, _, _| {
                                    s.desk.target = Some(v.into());
                                    s.desk.data = Value::Null
                                },
                            ))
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
                    .when(
                        !self.desk.data.is_null()
                            && self.candidate(c).ok().as_ref() == Some(&self.desk.data["draft"]),
                        |v| v.child(code(format!("{:#}", self.desk.data["result"]), c)),
                    ),
            )
            .child(
                line()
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
            );
        body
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
}
