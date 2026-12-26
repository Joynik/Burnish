use burnish::links::{self, LinkState};
use gpui_kit::{assets::IconName as A, component::Icon};

const LINKS: [(&str, &str); 3] = [
    ("cli", "CLI"),
    ("agents", "Codex · Pi · OpenCode"),
    ("claude", "Claude Code"),
];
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
        let project = self.desk.data["project"].as_str().map(PathBuf::from);
        self.desk.links = None;
        self.desk.watch = Some(c.spawn(async move |this, c| {
            loop {
                let scope = project.clone();
                let (jobs, states) = c
                    .background_spawn(async move {
                        let states = LINKS.map(|(kind, _)| links::status(scope.as_deref(), kind));
                        (jobs::list(), states)
                    })
                    .await;
                if !this
                    .update(c, |s, c| {
                        if s.desk.page != Page::Agents
                            || s.desk.data["project"].as_str().map(std::path::Path::new)
                                != project.as_deref()
                        {
                            return false;
                        }
                        if s.desk.links != Some(states) {
                            s.desk.links = Some(states);
                            c.notify();
                        }
                        match jobs {
                            Ok(v) if s.desk.data["jobs"] != v => {
                                s.desk.data["jobs"] = v;
                                c.notify()
                            }
                            Err(e) => {
                                s.error = Some(e.to_string());
                                c.notify();
                                return false;
                            }
                            _ => {}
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
        let project = self.desk.data["project"].as_str();
        let mut body = stack().child(
            line()
                .justify_end()
                .child(hint(l.t("Skill scope", "Область навыка"), c).text_xs())
                .child(select(
                    "link-scope",
                    project.unwrap_or(all).to_owned(),
                    scopes,
                    c,
                    move |s, v, _, c| {
                        s.desk.data["project"] = json!((v != all).then_some(v));
                        s.watch_jobs(c)
                    },
                )),
        );
        let mut panel = list_panel(c);
        for (i, (kind, name)) in LINKS.into_iter().enumerate() {
            let state = self.desk.links.map(|states| states[i]);
            let path = if kind == "cli" {
                "~/.local/bin/burnish".into()
            } else {
                format!("{}/.{kind}/skills/burnish", project.unwrap_or("~"))
            };
            let (status, color, install) = match state {
                Some(LinkState::Linked) => {
                    (l.t("Linked", "Подключено"), c.theme().success, Some(false))
                }
                Some(LinkState::Available) => (
                    l.t("Not linked", "Нет ссылки"),
                    c.theme().muted_foreground,
                    Some(true),
                ),
                Some(LinkState::Broken) => (
                    l.t("Broken link", "Ссылка повреждена"),
                    c.theme().warning,
                    Some(false),
                ),
                Some(LinkState::Occupied) => {
                    (l.t("Path occupied", "Путь занят"), c.theme().warning, None)
                }
                Some(LinkState::MissingResource) => (
                    l.t("Resource missing", "Нет ресурса"),
                    c.theme().warning,
                    None,
                ),
                Some(LinkState::Unavailable) => (
                    l.t("Unavailable", "Недоступно"),
                    c.theme().muted_foreground,
                    None,
                ),
                None => (
                    l.t("Checking…", "Проверка…"),
                    c.theme().muted_foreground,
                    None,
                ),
            };
            let mut row = list_row(c)
                .when(i == 0, |r| r.border_t_0())
                .py_3()
                .child(
                    h_flex()
                        .size_8()
                        .justify_center()
                        .rounded_md()
                        .bg(c.theme().sidebar)
                        .child(
                            Icon::new(match kind {
                                "cli" => A::Terminal,
                                "claude" => A::Sparkles,
                                _ => A::Bot,
                            })
                            .small(),
                        ),
                )
                .child(
                    v_flex()
                        .gap_1()
                        .min_w_0()
                        .flex_1()
                        .child(name)
                        .child(code(path.clone(), c).text_color(c.theme().muted_foreground)),
                )
                .child(
                    h_flex()
                        .w(rems(9.))
                        .gap_1()
                        .text_xs()
                        .text_color(color)
                        .child(
                            Icon::new(match state {
                                Some(LinkState::Linked) => A::CircleCheck,
                                Some(
                                    LinkState::Occupied
                                    | LinkState::Broken
                                    | LinkState::MissingResource,
                                ) => A::TriangleAlert,
                                _ => A::CircleMinus,
                            })
                            .small(),
                        )
                        .child(status),
                );
            if let Some(install) = install {
                let label = if install {
                    l.t("Link", "Создать ссылку")
                } else {
                    l.t("Unlink", "Убрать ссылку")
                };
                let payload =
                    json!({"kind":kind,"project":project.filter(|_|kind!="cli"),"install":install});
                row = row.child(named(
                    command(format!("{kind}-{install}"), c, move |s, _, _| {
                        let payload = payload.clone();
                        s.ask(format!("{label} {path}?"), move |s, w, c| {
                            s.call("link", payload, w, c, |s, _, _, c| s.watch_jobs(c))
                        })
                    })
                    .ghost()
                    .w_8()
                    .px_1()
                    .icon(if install { A::Link } else { A::Unlink }),
                    format!("{label} · {name}"),
                ));
            } else {
                row = row.child(div().w_8())
            }
            panel = panel.child(row);
        }
        body = body.child(panel).child(
            hint(
                l.t(
                    "Skill scope does not affect the CLI.",
                    "Область навыка не влияет на CLI.",
                ),
                c,
            )
            .text_xs(),
        );
        if self
            .desk
            .links
            .is_some_and(|states| states.contains(&LinkState::Unavailable))
        {
            body = body.child(
                hint(
                    l.t(
                        "Use the bundled app and check access to the selected folder.",
                        "Запустите собранное приложение и проверьте доступ к выбранной папке.",
                    ),
                    c,
                )
                .text_xs(),
            )
        }
        let jobs = rows(&self.desk.data["jobs"]);
        body = body.child(
            line()
                .text_sm()
                .child(l.t("Running checks", "Активные проверки"))
                .child(hint(jobs.len().to_string(), c)),
        );
        if jobs.is_empty() {
            return body.child(
                hint(
                    if self.desk.data["jobs"].is_array() {
                        l.t("No active jobs", "Нет активных задач")
                    } else {
                        l.t("Loading…", "Загрузка…")
                    },
                    c,
                )
                .text_xs(),
            );
        }
        let mut active = list_panel(c);
        for (i, job) in jobs.iter().enumerate() {
            let id = job[0].as_i64().unwrap_or_default();
            active = active.child(
                list_row(c)
                    .when(i == 0, |r| r.border_t_0())
                    .child(code(format!("#{id}"), c))
                    .child(code(string(&job[1]), c).min_w_0().flex_1())
                    .child(hint(string(&job[2]), c).text_xs())
                    .child(l.label(&string(&job[3])))
                    .child(named(
                        command(format!("cancel-{id}"), c, move |s, w, c| {
                            s.call("cancel", json!(id), w, c, |_, _, _, _| {})
                        })
                        .ghost()
                        .icon(A::Square)
                        .w_8()
                        .px_1(),
                        format!("{} #{id}", l.t("Cancel check", "Отменить проверку")),
                    )),
            );
        }
        body.child(active)
    }
}
