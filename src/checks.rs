use super::*;
use gpui_kit::component::{IconName as I, switch::Switch};
impl Workspace {
    pub fn init_options(&mut self, w: &mut Window, c: &mut Cx) {
        self.desk.paths.clear();
        self.desk.options = json!({"scope":"all","gate":"off","lang":[],"profile":""});
        for (k, v) in [
            ("target", ""),
            ("revision", "HEAD"),
            ("errors", "0"),
            ("warnings", "0"),
            ("required", ""),
        ] {
            self.put(k, v, w, c)
        }
    }
    pub(super) fn add_paths(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        for path in paths {
            let relative = self
                .project
                .as_ref()
                .and_then(|root| path.strip_prefix(root).ok());
            let target = match relative {
                Some(p) if p.as_os_str().is_empty() => PathBuf::from("."),
                Some(p) => p.to_owned(),
                None => path,
            };
            if !self.desk.paths.contains(&target) {
                self.desk.paths.push(target);
            }
        }
    }
    fn commit_paths(&mut self, w: &mut Window, c: &mut Cx) {
        self.add_paths(csv(&self.read("target", c)).into_iter().map(PathBuf::from));
        self.put("target", "", w, c)
    }
    pub(super) fn git_scope(&self) -> bool {
        matches!(
            self.desk.options["scope"].as_str(),
            Some("changed" | "since" | "staged")
        )
    }
    pub(super) fn needs_path(&self, c: &App) -> bool {
        self.desk.options["scope"] == "files"
            && self.desk.paths.is_empty()
            && csv(&self.read("target", c)).is_empty()
    }
    fn paths_view(&self, c: &Cx) -> Div {
        let l = self.locale;
        let mut list = line();
        for (i, path) in self.desk.paths.iter().enumerate() {
            let label = path.display().to_string();
            list = list.child(
                h_flex()
                    .gap_1()
                    .px_2()
                    .rounded_md()
                    .bg(c.theme().background)
                    .child(div().max_w_64().truncate().child(label.clone()))
                    .child(named(
                        act(format!("remove-target-{i}"), "×", c, move |s, _, _| {
                            s.desk.paths.remove(i);
                        })
                        .ghost(),
                        format!("{} {label}", l.t("Remove", "Убрать")),
                    )),
            );
        }
        list = list.child(
            act(
                "pick-target",
                l.t("Add paths…", "Добавить пути…"),
                c,
                |s, w, c| s.browse(Some("targets"), w, c),
            )
            .icon(I::FolderOpen),
        );
        stack()
            .child(list)
            .child(
                field_row()
                    .child(self.field(
                        "target",
                        l.t("Paths separated by commas", "Пути через запятую"),
                        c,
                    ))
                    .child(
                        act(
                            "add-target",
                            l.t("Add", "Добавить"),
                            c,
                            |s, w, c| s.commit_paths(w, c),
                        )
                        .disabled(csv(&self.read("target", c)).is_empty()),
                    ),
            )
            .when(self.needs_path(c), |v| {
                v.child(hint(
                    l.t(
                        "Add a file or folder to start.",
                        "Добавьте файл или папку для запуска.",
                    ),
                    c,
                ))
            })
    }
    pub fn request(&self, c: &App) -> Result<Value> {
        let o = &self.desk.options;
        let scope = string(&o["scope"]);
        let git = self.git_scope();
        let mut paths = Vec::new();
        if !git {
            if scope == "files" {
                paths.clone_from(&self.desk.paths);
            }
            // Include uncommitted manual input when running directly from the field.
            for path in csv(&self.read("target", c)).into_iter().map(PathBuf::from) {
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
            ensure!(
                scope != "files" || !paths.is_empty(),
                "{}",
                self.locale.t(
                    "Add a file or folder to start.",
                    "Добавьте файл или папку для запуска."
                )
            );
        }
        let gate = o["gate"] != "off";
        let profile = string(&o["profile"]);
        let lang = rows(&o["lang"])
            .iter()
            .map(string)
            .collect::<Vec<_>>()
            .join(",");
        let policy = if gate {
            json!({
                "gate": o["gate"],
                "max_new_errors": self.read("errors", c).trim().parse::<usize>()?,
                "max_new_warnings": self.read("warnings", c).trim().parse::<usize>()?,
                "require_tool": csv(&self.read("required", c)),
                "deny_excluded": o["deny"] == true
            })
        } else {
            json!({})
        };
        Ok(json!({
            "project": self.path(),
            "level": self.level,
            "path": paths,
            "lang": (profile.is_empty() && !lang.is_empty()).then_some(lang),
            "profile": (!profile.is_empty()).then_some(profile),
            "incremental": o["incremental"] == true,
            "no_doctor": o["skip"] == true,
            "policy": policy,
            "git": {
                "changed": scope == "changed",
                "staged": scope == "staged",
                "since": (scope == "since").then(||self.read("revision",c).trim().to_owned()),
                "lines": git && o["lines"] == true,
                "review": git && (gate || o["review"] == true)
            }
        }))
    }
    pub fn scope_summary(&self, c: &App) -> String {
        let o = &self.desk.options;
        let l = self.locale;
        let scope = match o["scope"].as_str() {
            Some("changed") => l.t("Git changes", "Изменения Git"),
            Some("staged") => l.t("Git index", "Индекс Git"),
            Some("since") => l.t("Since commit", "От коммита"),
            Some("files") if self.needs_path(c) => l.t("No paths selected", "Пути не выбраны"),
            Some("files") => l.t("Selected files", "Выбранные файлы"),
            _ => "",
        };
        let profile = if o["profile"] == "" {
            join(&o["lang"])
        } else {
            string(&o["profile"])
        };
        let gate = if o["gate"] == "off" {
            String::new()
        } else {
            format!(
                "{} · {}",
                l.t("Gate", "Порог"),
                l.level(&string(&o["gate"]))
            )
        };
        [scope.to_owned(), profile, gate]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("    /    ")
    }
    pub(super) fn preview(&mut self, op: &'static str, w: &mut Window, c: &mut Cx) {
        match self.request(c) {
            Ok(req) => self.call(op, req, w, c, move |s, v, w, c| {
                s.go(Page::Plan, w, c);
                s.desk.data = json!({"op":op,"value":v})
            }),
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    pub fn preview_buttons(&self, c: &Cx) -> Div {
        line()
            .child(
                act(
                    "explain",
                    self.locale.t("View plan", "План проверки"),
                    c,
                    |s, w, c| s.preview("explain", w, c),
                )
                .disabled(self.needs_path(c)),
            )
            .child(
                act("doctor", "Doctor", c, |s, w, c| {
                    s.preview("plan_doctor", w, c)
                })
                .disabled(self.needs_path(c)),
            )
    }
    fn scope_switch(&self, k: &'static str, label: &'static str, c: &Cx) -> Switch {
        let o = &self.desk.options;
        let forced = k == "review" && o["gate"] != "off";
        Switch::new(k)
            .small()
            .label(label)
            .checked(forced || ((o[k] == true) ^ (k == "skip")))
            .disabled(forced || self.desk.busy || self.pending || self.desk.confirm.is_some())
            .on_change(c.listener(move |s, state: &bool, _, c| {
                s.desk.options[k] = json!(*state ^ (k == "skip"));
                c.notify();
            }))
    }

    fn profile_row(&self, c: &Cx) -> Div {
        let l = self.locale;
        let o = &self.desk.options;
        let p = &self.desk.settings["projects"][self.path()];
        let mut profiles = keys(&self.desk.settings["profiles"]);
        profiles.extend(keys(&p["profiles"]));
        profiles.sort();
        profiles.dedup();
        profiles.insert(0, String::new());
        let auto = l.t("Automatic", "Авто");
        let current = string(&o["profile"]);
        let profile_label = if current.is_empty() {
            auto.to_owned()
        } else {
            current.clone()
        };
        let trigger = |id: &'static str, label: String| {
            let short = if label.chars().count() > 22 {
                format!("{}…", label.chars().take(21).collect::<String>())
            } else {
                label.clone()
            };
            Button::new(id)
                .outline()
                .small()
                .min_w(rems(10.))
                .h_8()
                .px_3()
                .icon(I::ChevronDown)
                .label(short)
                .tooltip(label)
        };
        let profile = choice_menu(
            trigger("scope-profile", profile_label),
            profiles
                .into_iter()
                .map(|name| {
                    let text = if name.is_empty() {
                        auto.to_owned()
                    } else {
                        name.clone()
                    };
                    let checked = name == current;
                    (name, text, checked)
                })
                .collect(),
            c,
            |s, name, _, _| s.desk.options["profile"] = name.into(),
        );
        let mut row = line()
            .gap_3()
            .child(div().w_24().child(l.t("Profile", "Профиль")))
            .child(profile);
        if current.is_empty() {
            let mut languages = rows(&p["languages"]).iter().map(string).collect::<Vec<_>>();
            languages.extend(["python", "rust", "javascript", "typescript"].map(String::from));
            languages.sort();
            languages.dedup();
            let all = l.t("All languages", "Все языки");
            let selected = rows(&o["lang"]);
            let label = if selected.is_empty() {
                all.to_owned()
            } else {
                join(&o["lang"])
            };
            let mut choices = vec![(String::new(), all.to_owned(), selected.is_empty())];
            choices.extend(languages.into_iter().map(|name| {
                let checked = selected.iter().any(|item| item == &name);
                (name.clone(), name, checked)
            }));
            row = row
                .child(div().pl_3().child(l.t("Languages", "Языки")))
                .child(choice_menu(
                    trigger("scope-languages", label),
                    choices,
                    c,
                    |s, name, _, _| {
                        if let Some(a) = s.desk.options["lang"].as_array_mut() {
                            if name.is_empty() {
                                a.clear()
                            } else if a.iter().any(|v| v == &name) {
                                a.retain(|v| v != &name)
                            } else {
                                a.push(name.into())
                            }
                        }
                    },
                ))
        }
        let expanded = o["advanced"] == true;
        row.child(div().flex_1()).child(
            act("scope-more", l.t("More", "Ещё"), c, move |s, _, _| {
                s.desk.options["advanced"] = json!(!expanded)
            })
            .icon(if expanded {
                I::ChevronUp
            } else {
                I::ChevronDown
            })
            .selected(expanded),
        )
    }

    pub fn scope(&self, c: &Cx) -> Div {
        let l = self.locale;
        let o = &self.desk.options;
        let base = rgb(self.accents.get(c.theme().is_dark())).into();
        let toggle = |key, label| self.scope_switch(key, label, c);
        let divider = || div().h(px(1.)).bg(c.theme().border);
        let git = self.git_scope();
        let modes = h_flex()
            .gap_0p5()
            .p_1()
            .rounded_lg()
            .bg(c.theme().background)
            .children(
                [
                    ("all", l.t("Entire project", "Весь проект")),
                    ("files", l.t("Files and folders", "Файлы и папки")),
                    ("changed", l.t("Git changes", "Изменения Git")),
                    ("staged", l.t("Staged", "Индекс")),
                    ("since", l.t("Since commit", "От коммита")),
                ]
                .map(|(key, label)| {
                    let on = o["scope"] == key;
                    act(key, label, c, move |s, w, c| {
                        if s.desk.options["scope"] == "files" {
                            s.commit_paths(w, c);
                        }
                        s.desk.options["scope"] = key.into()
                    })
                    .ghost()
                    .selected(on)
                    .rounded_md()
                    .when(on, |b| b.bg(base).text_color(accent::ink(base)))
                }),
            );
        let mut source = card(c)
            .child(line().gap_3().child(modes).when(git, |row| {
                row.child(div().flex_1()).child(
                    act(
                        "git-files",
                        l.t("Preview files", "Список файлов"),
                        c,
                        |s, w, c| s.preview("git_files", w, c),
                    )
                    .icon(I::Menu),
                )
            }))
            .child(divider())
            .child(self.profile_row(c));
        if o["scope"] == "files" {
            source = source.child(divider()).child(self.paths_view(c))
        } else if git {
            if o["scope"] == "since" {
                source = source.child(self.field("revision", l.t("Revision", "Ревизия"), c))
            }
            source = source.child(divider()).child(
                line()
                    .gap_6()
                    .child(toggle(
                        "lines",
                        l.t("Changed lines only", "Только изменённые строки"),
                    ))
                    .child(toggle(
                        "review",
                        l.t("Compare with base", "Сравнить с базой"),
                    ))
                    .when(o["gate"] != "off", |row| {
                        row.child(hint(
                            l.t(
                                "Required by the quality gate",
                                "Требуется для критериев качества",
                            ),
                            c,
                        ))
                    }),
            )
        }
        if o["advanced"] == true {
            source = source.child(divider()).child(
                line()
                    .gap_6()
                    .child(toggle(
                        "skip",
                        l.t("Run Doctor first", "Doctor перед проверкой"),
                    ))
                    .child(toggle(
                        "incremental",
                        l.t("Incremental check", "Инкрементальная проверка"),
                    )),
            )
        }
        let mut policy = card(c).child(
            line()
                .child(title(l.t("Quality gate", "Критерии качества")))
                .children(
                    [
                        ("off", l.t("Off", "Выкл.")),
                        ("standard", l.level("standard")),
                        ("strict", l.level("strict")),
                    ]
                    .map(|(k, label)| {
                        act(format!("gate-{k}"), label, c, move |s, w, c| {
                            s.desk.options["gate"] = k.into();
                            s.put("errors", "0", w, c);
                            s.put("warnings", if k == "standard" { "5" } else { "0" }, w, c)
                        })
                        .selected(o["gate"] == k)
                        .when(o["gate"] == k, |b| {
                            b.bg(c.theme().accent)
                                .border_color(c.theme().primary)
                                .text_color(c.theme().primary)
                        })
                    }),
                ),
        );
        if o["gate"] != "off" {
            policy = policy
                .child(hint(
                    if !git {
                        l.t(
                            "Requires a comparable saved check.",
                            "Нужна совместимая сохранённая проверка.",
                        )
                    } else {
                        l.t(
                            "Compares with the base commit using isolated settings.",
                            "Сравнение с базовым коммитом требует изолированных настроек.",
                        )
                    },
                    c,
                ))
                .child(
                    line()
                        .child(self.field("errors", l.t("New errors", "Новые ошибки"), c))
                        .child(self.field(
                            "warnings",
                            l.t("New warnings", "Новые предупреждения"),
                            c,
                        ))
                        .child(self.field(
                            "required",
                            l.t("Required tools", "Обязательные инструменты"),
                            c,
                        ))
                        .child(toggle(
                            "deny",
                            l.t("Deny exclusions", "Запретить исключения"),
                        )),
                )
        }
        stack()
            .child(source)
            .child(policy)
            .child(self.preview_buttons(c))
    }
    pub fn plan(&self, c: &Cx) -> Div {
        let l = self.locale;
        let data = &self.desk.data["value"];
        let top = line().child(nav(
            "edit-scope",
            l.t("Edit scope", "Область проверки"),
            Page::Scope,
            c,
        ));
        if self.desk.data["op"] == "git_files" {
            return stack()
                .child(top.child(self.preview_buttons(c)))
                .child(title(format!("Git · {}", rows(data).len())))
                .child(code(
                    rows(data).iter().map(string).collect::<Vec<_>>().join("\n"),
                    c,
                ));
        }
        let checked = self.desk.data["op"] == "plan_doctor";
        let ready = rows(data)
            .iter()
            .filter(|row| row["probe_error"].is_null())
            .count();
        let count = rows(data).len();
        let mut body = stack().child(
            top.child(hint(format!("{} · {count}", l.t("Steps", "Шаги")), c))
                .child(div().flex_1())
                .when(checked, |v| {
                    v.child(
                        div()
                            .text_color(if ready == count {
                                c.theme().success
                            } else {
                                c.theme().warning
                            })
                            .child(format!(
                                "{} · {ready} / {count}",
                                l.t("Available", "Доступно")
                            )),
                    )
                })
                .child(
                    act(
                        "doctor",
                        if checked {
                            l.t("Refresh Doctor", "Обновить Doctor")
                        } else {
                            l.t("Run Doctor", "Запустить Doctor")
                        },
                        c,
                        |s, w, c| s.preview("plan_doctor", w, c),
                    )
                    .disabled(self.desk.busy),
                ),
        );
        let mut list = v_flex().rounded_xl().bg(c.theme().sidebar);
        for (i, row) in rows(data).iter().enumerate() {
            let expanded = self.desk.data["expanded"] == i;
            let (label, color) = match row["probe"].as_str() {
                Some("missing") => (l.t("Not found", "Не найден"), c.theme().warning),
                Some("failed") => (l.t("Failed", "Ошибка"), c.theme().danger),
                Some("ready") => (l.t("Ready", "Готов"), c.theme().success),
                Some("validated") => (l.t("Validated", "Настройки верны"), c.theme().foreground),
                _ => (
                    l.t("Not checked", "Не проверено"),
                    c.theme().muted_foreground,
                ),
            };
            let missing = row["probe"] == "missing";
            let tool =
                crate::report_bar::tool_name(row["tool"].as_str().unwrap_or_default()).to_owned();
            let summary = h_flex()
                .gap_3()
                .px_4()
                .py_3()
                .child(hint((i + 1).to_string(), c).w_5())
                .child(div().w_32().min_w_0().truncate().child(tool))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(string(&row["preset"])))
                        .child(hint(string(&row["profile"]), c).truncate()),
                )
                .child(
                    v_flex()
                        .w_40()
                        .child(div().text_color(color).child(label))
                        .when(!string(&row["version"]).is_empty(), |v| {
                            v.child(hint(string(&row["version"]), c).truncate())
                        }),
                )
                .child(
                    act(
                        format!("details-{i}"),
                        if expanded {
                            l.t("Hide", "Скрыть")
                        } else {
                            l.t("Details", "Подробнее")
                        },
                        c,
                        move |s, _, _| {
                            s.desk.data["expanded"] = if expanded { Value::Null } else { json!(i) }
                        },
                    )
                    .ghost()
                    .w_32()
                    .icon(if expanded {
                        I::ChevronUp
                    } else {
                        I::ChevronDown
                    }),
                );
            let mut item = v_flex()
                .when(i > 0, |v| v.border_t_1().border_color(c.theme().border))
                .child(summary);
            if let Some(error) = row["probe_error"].as_str() {
                item = item.child(
                    line()
                        .px_4()
                        .pb_3()
                        .child(
                            hint(
                                if missing {
                                    string(&row["executable"])
                                } else {
                                    error.to_owned()
                                },
                                c,
                            )
                            .min_w_0()
                            .flex_1(),
                        )
                        .when(missing, |v| {
                            v.child(act(
                                format!("locate-step-{i}"),
                                l.t("Set path…", "Указать путь…"),
                                c,
                                |s, w, c| {
                                    let path = s.path();
                                    if s.desk.settings["projects"][&path].is_object() {
                                        s.visit(Page::Project, path, w, c)
                                    } else {
                                        s.go(Page::Locations, w, c)
                                    }
                                },
                            ))
                        }),
                );
            }
            if expanded {
                item = item.child(self.plan_detail(i, row, c));
            }
            list = list.child(item);
        }
        body = body.child(list);
        body
    }
    fn plan_detail(&self, i: usize, row: &Value, c: &Cx) -> Div {
        let l = self.locale;
        let mut step = stack()
            .px_4()
            .pb_4()
            .child(code(string(&row["executable"]), c))
            .child(hint(
                format!(
                    "{}  ·  {}",
                    l.label(&string(&row["source"])),
                    string(&row["directory"])
                ),
                c,
            ));
        for (j, p) in rows(&row["candidates"])
            .iter()
            .enumerate()
            .filter(|(_, p)| **p != row["executable"])
        {
            let tool = string(&row["tool"]);
            let path = string(p);
            step = step.child(line().child(code(path.clone(), c)).child(act(
                format!("trust-{i}-{j}"),
                l.t("Use for project", "Для проекта"),
                c,
                move |s, _, _| {
                    let mut next = s.desk.settings.clone();
                    next["projects"][s.path()]["paths"][&tool] = json!(path);
                    s.ask(
                        format!(
                            "{}  {}",
                            l.t("Trust executable?", "Доверять программе?"),
                            path
                        ),
                        move |s, w, c| {
                            s.go(Page::Scope, w, c);
                            s.save(next, w, c)
                        },
                    )
                },
            )))
        }
        for note in rows(&row["notes"]) {
            step = step.child(l.warning(&string(note)))
        }
        step = step
            .child(facts(
                l,
                row,
                &[
                    ("runner", "Runner", "Запуск"),
                    ("launcher", "Launcher", "Программа запуска"),
                    ("catalog", "Catalog", "Каталог"),
                    ("profile_source", "Profile source", "Источник профиля"),
                    (
                        "definition_source",
                        "Definition source",
                        "Источник настроек",
                    ),
                ],
                c,
            ))
            .child(facts(
                l,
                &row["coverage"],
                &[
                    ("requested", "Requested selectors", "Запрошено селекторов"),
                    (
                        "catalog_matches",
                        "Catalog matches",
                        "Совпадения в каталоге",
                    ),
                    (
                        "verified_active",
                        "Verified active",
                        "Подтверждено активных",
                    ),
                    ("missing", "Missing", "Не найдены"),
                    (
                        "preview_required",
                        "Preview required",
                        "Нужен режим preview",
                    ),
                ],
                c,
            ));

        let raw = self.desk.data["raw"] == i;
        step.child(line().child(act(
            format!("raw-{i}"),
            if raw {
                l.t("Hide JSON", "Скрыть JSON")
            } else {
                l.t("Show full plan", "Показать все параметры")
            },
            c,
            move |s, _, _| s.desk.data["raw"] = if raw { Value::Null } else { json!(i) },
        )))
        .when(raw, |v| v.child(code(format!("{row:#}"), c)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Page, Workspace};
    use gpui_kit::{AppContext, TestAppContext, WindowOptions, test::TestWindowExt};

    #[gpui_kit::test]
    async fn explicit_files_never_fall_back_to_the_entire_project(cx: &mut TestAppContext) {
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
                s.go(Page::Scope, w, c);
                s.desk.options["scope"] = "files".into();
                assert!(s.request(c).is_err());
                s.put("target", "a.rs, b.rs", w, c);
            });
            w.render_frame(c);
            w.click("add-target", c);
            w.click("remove-target-0", c);
            assert_eq!(
                workspace.read(c).request(c).unwrap()["path"],
                serde_json::json!(["b.rs"])
            );
            w.click("all", c);
            assert_eq!(
                workspace.read(c).request(c).unwrap()["path"],
                serde_json::json!([])
            );
            w.click("files", c);
            w.click("remove-target-0", c);
            assert!(workspace.read(c).request(c).is_err());
        })
        .unwrap();
    }
    #[gpui_kit::test]
    async fn scope_switches_keep_their_values_and_respect_git_scope(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (window, workspace) = cx
            .update(|c| {
                gpui_kit::open_window(WindowOptions::default(), c, |w, c| {
                    c.new(|c| Workspace::new(None, w, c))
                })
            })
            .await
            .unwrap();
        cx.update_window(window, |_, w, c| {
            workspace.update(c, |s, c| {
                s.desk.settings = serde_json::json!(burnish::settings::Settings::default());
                s.go(Page::Scope, w, c)
            });
            w.render_frame(c);
            w.click("changed", c);
            w.click("lines", c);
            w.click("scope-more", c);
            w.click("skip", c);
            w.click("incremental", c);
            w.click("scope-more", c);
            w.click("gate-standard", c);
            let r = workspace.read(c).request(c).unwrap();
            assert_eq!(r["git"]["lines"], true);
            assert_eq!(r["git"]["review"], true);
            assert_eq!(r["incremental"], true);
            assert_eq!(r["no_doctor"], true);
            w.click("gate-off", c);
            assert_eq!(
                workspace.read(c).request(c).unwrap()["git"]["review"],
                false
            );
            w.click("all", c);
            assert_eq!(workspace.read(c).request(c).unwrap()["git"]["lines"], false);
        })
        .unwrap()
    }
}
