use super::*;
use gpui_kit::component::{IconName as I, switch::Switch};
impl Workspace {
    pub fn init_options(&mut self, w: &mut Window, c: &mut Cx) {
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
    pub fn request(&self, c: &App) -> Result<Value> {
        let o = &self.desk.options;
        let scope = string(&o["scope"]);
        let git = scope != "all";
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
            "path": if git { vec![] } else { csv(&self.read("target",c)) },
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
            _ if !self.read("target", c).trim().is_empty() => {
                l.t("Selected files", "Выбранные файлы")
            }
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
            .child(act(
                "explain",
                self.locale.t("View plan", "План проверки"),
                c,
                |s, w, c| s.preview("explain", w, c),
            ))
            .child(act("doctor", "Doctor", c, |s, w, c| {
                s.preview("doctor", w, c)
            }))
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
        let git = o["scope"] != "all";
        let modes = h_flex()
            .gap_0p5()
            .p_1()
            .rounded_lg()
            .bg(c.theme().background)
            .children(
                [
                    ("all", l.t("Entire project", "Весь проект")),
                    ("changed", l.t("Git changes", "Изменения Git")),
                    ("staged", l.t("Staged", "Индекс")),
                    ("since", l.t("Since commit", "От коммита")),
                ]
                .map(|(key, label)| {
                    let on = o["scope"] == key;
                    act(key, label, c, move |s, _, _| {
                        s.desk.options["scope"] = key.into()
                    })
                    .ghost()
                    .selected(on)
                    .rounded_md()
                    .when(on, |b| b.bg(base).text_color(accent::ink(base)))
                }),
            );
        let mut source = card(c)
            .child(
                line()
                    .gap_3()
                    .child(div().w_24().child(l.t("Check", "Проверять")))
                    .child(modes)
                    .when(git, |row| {
                        row.child(div().flex_1()).child(
                            act(
                                "git-files",
                                l.t("Preview files", "Список файлов"),
                                c,
                                |s, w, c| s.preview("git_files", w, c),
                            )
                            .icon(I::Menu),
                        )
                    }),
            )
            .child(divider())
            .child(self.profile_row(c));
        if !git {
            source = source.child(divider()).child(self.field(
                "target",
                l.t(
                    "Files or directories, separated by commas",
                    "Файлы или папки через запятую",
                ),
                c,
            ))
        } else {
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
                    if o["scope"] == "all" {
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
        let mut body = stack().child(
            line()
                .child(nav(
                    "edit-scope",
                    l.t("Edit scope", "Область проверки"),
                    Page::Scope,
                    c,
                ))
                .child(self.preview_buttons(c)),
        );
        let data = &self.desk.data["value"];
        if self.desk.data["op"] == "git_files" {
            return body
                .child(title(format!("Git · {}", rows(data).len())))
                .child(code(
                    rows(data).iter().map(string).collect::<Vec<_>>().join("\n"),
                    c,
                ));
        }
        for (i, row) in rows(data).iter().enumerate() {
            let mut step = card(c)
                .child(title(format!(
                    "{}    /    {} → {}",
                    string(&row["tool"]),
                    string(&row["profile"]),
                    string(&row["preset"])
                )))
                .child(code(string(&row["executable"]), c))
                .child(hint(
                    format!(
                        "{}   {}  ·  {}",
                        string(&row["version"]),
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
            let detail = self.desk.data["expanded"] == i;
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
            step = step.child(line().child(act(
                format!("details-{i}"),
                if detail {
                    l.t("Hide details", "Скрыть детали")
                } else {
                    l.t("Show full plan", "Показать все параметры")
                },
                c,
                move |s, _, _| {
                    s.desk.data["expanded"] = if detail { Value::Null } else { json!(i) }
                },
            )));
            body = body.child(step.when(detail, |v| v.child(code(format!("{row:#}"), c))));
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::{Page, Workspace};
    use gpui_kit::{AppContext, TestAppContext, WindowOptions, test::TestWindowExt};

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
