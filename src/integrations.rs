use super::*;
impl Workspace {
    pub fn check_repo(&mut self, w: &mut Window, c: &mut Cx) {
        if !string(&self.desk.settings["repository"]).is_empty() {
            self.call(
                "local_changes",
                self.desk.settings.clone(),
                w,
                c,
                |s, v, _, _| s.desk.data["changed"] = v,
            )
        }
    }
    fn git(&mut self, action: &'static str, w: &mut Window, c: &mut Cx) {
        let expected = string(&self.desk.data["review"]);
        if matches!(action, "push" | "import")
            && (self.desk.data["next"] != action || expected.is_empty())
        {
            return;
        }
        self.call(
            "git",
            json!({"action":action,"expected":expected}),
            w,
            c,
            move |s, v, w, c| match action {
                "import" | "push" => {
                    if action == "import" {
                        s.desk.settings = v;
                        s.desk.drafts.clear();
                        s.init_options(w, c);
                        s.reset(w, c)
                    }
                    s.go(Page::Repository, w, c);
                    s.desk.notice = if action == "push" {
                        s.locale
                            .t("Profiles pushed to origin", "Профили отправлены в origin")
                    } else {
                        s.locale.t("Profiles imported", "Профили импортированы")
                    }
                    .into()
                }
                _ => {
                    s.desk.data["next"] = json!(if action == "preview" {
                        "push"
                    } else {
                        "import"
                    });
                    s.desk.data["review"] = v;
                    s.check_repo(w, c)
                }
            },
        )
    }
    pub fn repository(&self, c: &Cx) -> Div {
        let l = self.locale;
        let path = string(&self.desk.settings["repository"]);
        let d = &self.desk.data;
        let mut body=stack().child(card(c).child(title(l.t("Dedicated Git repository","Отдельный репозиторий Git")))
        .child(hint(l.t("Use a trusted repository containing only burnish.toml. Review before pushing to origin.","Выберите доверенный репозиторий только с burnish.toml. Проверьте файл перед отправкой в origin."),c))
        .child(line().child(code(path.clone(),c)).child(act("choose-repo",l.t("Choose…","Выбрать…"),c,|s,w,c|s.browse(Some("repository"),w,c)))));
        if path.is_empty() {
            return body;
        }
        if let Some(changed) = d["changed"].as_bool() {
            body = body.child(hint(
                if changed {
                    l.t("Local changes", "Есть локальные изменения")
                } else {
                    l.t("Matches burnish.toml", "Совпадает с burnish.toml")
                },
                c,
            ))
        }
        body = body.child(
            line()
                .child(act(
                    "export-preview",
                    l.t("Review export", "Проверить экспорт"),
                    c,
                    |s, w, c| s.git("preview", w, c),
                ))
                .child(act(
                    "pull",
                    l.t("Pull and review", "Получить и проверить"),
                    c,
                    |s, w, c| s.git("pull", w, c),
                )),
        );
        if let Some(text) = d["review"].as_str() {
            let (action, label) = if d["next"] == "push" {
                (
                    "push",
                    l.t(
                        "Commit and push to origin",
                        "Создать коммит и отправить в origin",
                    ),
                )
            } else {
                (
                    "import",
                    l.t(
                        "Import without replacing local profiles",
                        "Импортировать без замены локальных профилей",
                    ),
                )
            };
            body = body
                .child(card(c).child(code(text.to_owned(), c)))
                .child(line().child(act("apply-git", label, c, move |s, _, _| {
                    s.ask(format!("{label}?"), move |s, w, c| s.git(action, w, c))
                })))
        }
        body
    }
    pub fn watch_jobs(&mut self, c: &mut Cx) {
        self.desk.watch = Some(c.spawn(async move |this, c| {
            loop {
                let jobs = c.background_spawn(async { jobs::list() }).await;
                if !this
                    .update(c, |s, c| {
                        if s.desk.page != Page::Agents {
                            return false;
                        }
                        match jobs {
                            Ok(v) => {
                                if s.desk.data["jobs"] != v {
                                    s.desk.data["jobs"] = v;
                                    c.notify()
                                }
                            }
                            Err(e) => {
                                s.error = Some(e.to_string());
                                c.notify();
                                return false;
                            }
                        }
                        true
                    })
                    .unwrap_or(false)
                {
                    break;
                }
                c.background_executor()
                    .timer(std::time::Duration::from_millis(1300))
                    .await;
            }
        }))
    }
    pub fn agents(&self, c: &Cx) -> Div {
        let l = self.locale;
        let all = l.t("All projects", "Все проекты");
        let mut scopes = vec![all.into()];
        scopes.extend(keys(&self.desk.settings["projects"]));
        let project = &self.desk.data["project"];
        let packaged = env::current_exe().ok().is_some_and(|p| {
            p.parent()
                .is_some_and(|dir| dir.ends_with("Contents/MacOS") && dir.join("burnish").is_file())
        });
        let mut body = stack().child(
            line()
                .child(title(l.t("Skill scope", "Область навыка")))
                .child(select(
                    "link-scope",
                    project.as_str().unwrap_or(all).to_owned(),
                    scopes,
                    c,
                    move |s, v, _, _| s.desk.data["project"] = json!((v != all).then_some(v)),
                )),
        );
        if !packaged {
            body = body.child(hint(
                l.t(
                    "Use the bundled app to manage links.",
                    "Для ссылок запустите собранное приложение.",
                ),
                c,
            ))
        }
        for (kind, name) in [
            ("cli", "CLI"),
            ("agents", "Codex · Pi · OpenCode"),
            ("claude", "Claude Code"),
        ] {
            let path = if kind == "cli" {
                "~/.local/bin/burnish".into()
            } else {
                format!("{}/.{kind}/skills/burnish", project.as_str().unwrap_or("~"))
            };
            body=body.child(card(c).child(line().child(title(name)).child(div().flex_1()).children([true,false].map(|install|{
                let label=if install{l.t("Link","Создать ссылку")}else{l.t("Unlink","Убрать ссылку")};
                let payload=json!({"kind":kind,"project":if kind=="cli"{Value::Null}else{project.clone()},"install":install});let path=path.clone();
                act(format!("{kind}-{install}"),label,c,move|s,_,_|{
                    let payload=payload.clone();s.ask(format!("{label} {path}?"),move|s,w,c|s.call("link",payload,w,c,|s,v,_,_|s.desk.notice=string(&v)))
                }).disabled(!packaged)
            }))).child(code(path,c)))
        }
        body = body.child(title(l.t("Running checks", "Активные проверки")));
        let jobs = rows(&self.desk.data["jobs"]);
        if jobs.is_empty() {
            body = body.child(hint(l.t("No active jobs", "Нет активных задач"), c))
        }
        for job in jobs {
            let id = job[0].as_i64().unwrap_or_default();
            body = body.child(
                line()
                    .child(format!("#{id} · {} · {}", string(&job[2]), string(&job[3])))
                    .child(code(string(&job[1]), c))
                    .child(act(
                        format!("cancel-{id}"),
                        l.t("Cancel", "Отменить"),
                        c,
                        move |s, w, c| s.call("cancel", json!(id), w, c, |_, _, _, _| {}),
                    )),
            )
        }
        body
    }
}
