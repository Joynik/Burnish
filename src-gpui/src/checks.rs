use super::*;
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
            json!({"gate":o["gate"],"max_new_errors":self.read("errors",c).trim().parse::<usize>()?,
            "max_new_warnings":self.read("warnings",c).trim().parse::<usize>()?,"require_tool":csv(&self.read("required",c)),"deny_excluded":o["deny"]==true})
        } else {
            json!({})
        };
        Ok(
            json!({"project":self.path(),"level":self.level,"path":if git{vec![]}else{csv(&self.read("target",c))},
            "lang":(profile.is_empty()&&!lang.is_empty()).then_some(lang),"profile":(!profile.is_empty()).then_some(profile),
            "incremental":o["incremental"]==true,"no_doctor":o["skip"]==true,"policy":policy,
            "git":{"changed":scope=="changed","staged":scope=="staged","since":(scope=="since").then(||self.read("revision",c).trim().to_owned()),"lines":git&&o["lines"]==true,"review":git&&(gate||o["review"]==true)}}),
        )
    }
    fn preview(&mut self, op: &'static str, w: &mut Window, c: &mut Cx) {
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
    pub fn scope(&self, c: &Cx) -> Div {
        let l = self.locale;
        let o = &self.desk.options;
        let p = &self.desk.settings["projects"][self.path()];
        let toggle = |k: &'static str, label: &'static str| {
            act(k, label, c, move |s, _, _| {
                s.desk.options[k] = json!(s.desk.options[k] != true)
            })
            .selected((o[k] == true) ^ (k == "skip"))
        };
        let mut languages = rows(&p["languages"]).iter().map(string).collect::<Vec<_>>();
        languages.extend(["python", "rust", "javascript", "typescript"].map(String::from));
        languages.sort();
        languages.dedup();
        let mut profiles = keys(&self.desk.settings["profiles"]);
        profiles.extend(keys(&p["profiles"]));
        profiles.sort();
        profiles.dedup();
        profiles.insert(0, String::new());
        let mut source = card(c)
            .child(
                line()
                    .child(title(l.t("Scope", "Область")))
                    .child(div().flex_1())
                    .child(toggle(
                        "skip",
                        l.t("Doctor before checks", "Doctor перед проверкой"),
                    ))
                    .child(toggle("incremental", l.t("Incremental", "Инкрементально"))),
            )
            .child(
                line().children(
                    [
                        ("all", l.t("Project", "Проект")),
                        ("changed", l.t("Changed", "Изменения")),
                        ("staged", l.t("Staged", "Индекс")),
                        ("since", l.t("Since commit", "От коммита")),
                    ]
                    .map(|(key, name)| {
                        act(key, name, c, move |s, _, _| {
                            s.desk.options["scope"] = key.into()
                        })
                        .selected(o["scope"] == key)
                    }),
                ),
            );
        if o["scope"] == "all" {
            source = source.child(self.field(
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
            source = source.child(
                line()
                    .child(toggle("lines", l.t("Changed lines", "Изменённые строки")))
                    .child(toggle("review", l.t("Review", "Сравнение")))
                    .child(act(
                        "git-files",
                        l.t("Preview files", "Список файлов"),
                        c,
                        |s, w, c| s.preview("git_files", w, c),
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
                    }),
                ),
        );
        if o["gate"] != "off" {
            policy = policy.child(
                line()
                    .child(self.field("errors", l.t("New errors", "Новые ошибки"), c))
                    .child(self.field("warnings", l.t("New warnings", "Новые предупреждения"), c))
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
            .child(
                card(c)
                    .child(hint(l.t("Profile", "Профиль"), c))
                    .child(line().children(profiles.into_iter().map(|name| {
                        let label = if name.is_empty() {
                            l.t("Automatic", "Авто").into()
                        } else {
                            name.clone()
                        };
                        let selected = o["profile"] == name;
                        act(format!("profile-{name}"), label, c, move |s, _, _| {
                            s.desk.options["profile"] = json!(name)
                        })
                        .selected(selected)
                    })))
                    .when(o["profile"] == "", |v| {
                        v.child(
                            line()
                                .child(
                                    act(
                                        "all-languages",
                                        l.t("All languages", "Все языки"),
                                        c,
                                        |s, _, _| s.desk.options["lang"] = json!([]),
                                    )
                                    .selected(rows(&o["lang"]).is_empty()),
                                )
                                .children(languages.into_iter().map(|name| {
                                    let on = rows(&o["lang"]).contains(&json!(name));
                                    act(format!("lang-{name}"), name.clone(), c, move |s, _, _| {
                                        if let Some(a) = s.desk.options["lang"].as_array_mut() {
                                            if on {
                                                a.retain(|v| v != &name)
                                            } else {
                                                a.push(json!(name))
                                            }
                                        }
                                    })
                                    .selected(on)
                                })),
                        )
                    }),
            )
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
                        string(&row["source"]),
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
                step = step.child(string(note))
            }
            body = body.child(step.child(code(format!("{row:#}"), c)))
        }
        body
    }
}
