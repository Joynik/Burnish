use super::*;
fn bytes(n: u64) -> String {
    format!("{:.2} MB", n as f64 / 1048576.)
}
pub(super) fn local_time(v: &Value) -> String {
    v.as_i64()
        .and_then(|n| jiff::Timestamp::from_second(n).ok())
        .map(|t| {
            t.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d  %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "—".into())
}
fn limit(s: &str) -> Result<u32> {
    let n = s.trim().parse::<u32>()?;
    ensure!((1..=1_000_000).contains(&n), "1 … 1 000 000");
    Ok(n)
}
impl Workspace {
    pub fn preferences(&self, c: &Cx) -> Div {
        let l = self.locale;
        let s = &self.desk.settings;
        let mut body = stack().child(
            card(c)
                .child(
                    line()
                        .child(title(l.t("Appearance", "Внешний вид")))
                        .child(div().flex_1())
                        .child(act(
                            "pref-language",
                            l.t("Русский", "English"),
                            c,
                            |s, w, c| s.language(&ToggleLocale, w, c),
                        ))
                        .child(act(
                            "pref-theme",
                            if c.theme().is_dark() {
                                l.t("Light", "Светлая")
                            } else {
                                l.t("Dark", "Тёмная")
                            },
                            c,
                            |s, w, c| s.theme(&ToggleTheme, w, c),
                        )),
                )
                .child(
                    line().child(hint(l.t("Accent", "Акцент"), c)).children(
                        [
                            l.t("Blue", "Синий"),
                            l.t("Red", "Красный"),
                            l.t("Green", "Зелёный"),
                            l.t("Amber", "Оранжевый"),
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(i, label)| {
                            act(format!("accent-{i}"), label, c, move |s, w, c| {
                                s.desk.settings["color"] = json!(i);
                                s.apply_theme(w, c);
                                s.save(s.desk.settings.clone(), w, c)
                            })
                            .selected(s["color"] == i)
                        }),
                    ),
                ),
        );
        for (page, id, label, desc) in [
            (
                Page::History,
                "history-settings",
                l.t("History", "История"),
                l.t(
                    "Saved runs and pinned baselines",
                    "Проверки и закреплённые результаты",
                ),
            ),
            (
                Page::Storage,
                "storage",
                l.t("Storage", "Хранилище"),
                l.t(
                    "Folders, retention, database and cache",
                    "Папки, сроки хранения, база данных и кеш",
                ),
            ),
            (
                Page::Locations,
                "locations",
                l.t("Executables", "Программы"),
                l.t("Global paths and detection", "Общие пути и автопоиск"),
            ),
            (
                Page::Agents,
                "agents",
                l.t("Agents", "Агенты"),
                l.t(
                    "CLI, Skills and running checks",
                    "CLI, навыки и активные проверки",
                ),
            ),
            (
                Page::Repository,
                "repository",
                "Git",
                l.t(
                    "Sync profiles with a dedicated repository",
                    "Синхронизация профилей с отдельным репозиторием",
                ),
            ),
        ] {
            body = body
                .child(card(c).child(line().child(nav(id, label, page, c)).child(hint(desc, c))))
        }
        body
    }
    pub fn settings_back(&self, c: &Cx) -> Div {
        line().child(nav(
            "settings-back",
            self.locale.t("Settings", "Настройки"),
            Page::Settings,
            c,
        ))
    }
    pub fn history_view(&self, c: &Cx) -> Div {
        let l = self.locale;
        let mut body = stack().child(self.settings_back(c));
        if rows(&self.desk.data).is_empty() {
            return body.child(hint(l.t("No saved runs", "Пока нет проверок"), c));
        }
        for r in rows(&self.desk.data) {
            let id = r[0].as_i64().unwrap_or_default();
            let path = string(&r[1]);
            body = body.child(
                line()
                    .child(
                        div()
                            .w_24()
                            .text_color(c.theme().primary)
                            .child(format!("{} #{id}", if r[3] == true { "★" } else { "" })),
                    )
                    .child(act(
                        format!("run-{id}"),
                        local_time(&r[2]),
                        c,
                        move |s, w, c| s.load_run(id, json!({}), w, c),
                    ))
                    .child(div().flex_1().child(code(path.clone(), c)))
                    .child(
                        act(
                            format!("clear-{id}"),
                            l.t("Clear project history", "Очистить историю проекта"),
                            c,
                            move |s, _, _| {
                                let path = path.clone();
                                s.ask(
                                    format!(
                                        "{}  {path}?",
                                        l.t(
                                            "Delete all runs and pins for",
                                            "Удалить все проверки и закрепления для"
                                        )
                                    ),
                                    move |s, w, c| {
                                        s.call(
                                            "clear_history",
                                            json!(path),
                                            w,
                                            c,
                                            move |s, _, w, c| {
                                                if s.path() == path {
                                                    s.reset(w, c)
                                                }
                                                s.go(Page::History, w, c)
                                            },
                                        )
                                    },
                                )
                            },
                        )
                        .ghost(),
                    ),
            )
        }
        body
    }
    pub fn init_storage(&mut self, w: &mut Window, c: &mut Cx) {
        for k in ["cache_mb", "history_mb", "history_days"] {
            self.put(k, self.desk.settings[k].to_string(), w, c)
        }
        self.call("storage", Value::Null, w, c, |s, v, _, _| s.desk.data = v)
    }
    pub fn folder(&mut self, k: &'static str, path: String, w: &mut Window, c: &mut Cx) {
        if k == "database" {
            self.ask(
                format!(
                    "{}  {path}?",
                    self.locale.t(
                        "Copy and verify history in",
                        "Скопировать и проверить историю в"
                    )
                ),
                move |s, w, c| {
                    s.call("relocate", json!(path), w, c, |s, v, w, c| {
                        s.desk.settings = v;
                        s.init_storage(w, c)
                    })
                },
            );
            return;
        }
        let mut next = self.desk.settings.clone();
        next[k] = json!(path);
        self.call("save", next, w, c, move |s, v, w, c| {
            s.desk.settings = v;
            s.go(
                if k == "repository" {
                    Page::Repository
                } else {
                    Page::Storage
                },
                w,
                c,
            )
        })
    }
    pub fn storage(&self, c: &Cx) -> Div {
        let l = self.locale;
        let records = rows(&self.desk.data);
        let total = records.iter().filter_map(|r| r[2].as_u64()).sum::<u64>();
        let mut body = stack()
            .child(
                self.settings_back(c)
                    .child(title(bytes(total)))
                    .child(div().flex_1())
                    .child(act(
                        "clear-cache",
                        l.t("Clear cache", "Очистить кеш"),
                        c,
                        move |s, _, _| {
                            s.ask(
                                l.t("Remove cached tool data?", "Удалить кеш инструментов?"),
                                |s, w, c| {
                                    s.call("clear_cache", Value::Null, w, c, |s, v, w, c| {
                                        s.desk.notice = format!(
                                            "{}  {}",
                                            s.locale.t("Removed", "Удалено"),
                                            bytes(v.as_u64().unwrap_or_default())
                                        );
                                        s.init_storage(w, c)
                                    })
                                },
                            )
                        },
                    )),
            )
            .child(
                card(c).child(
                    line()
                        .child(self.field(
                            "history_days",
                            l.t("History · days", "История · дни"),
                            c,
                        ))
                        .child(self.field("history_mb", l.t("History · MB", "История · МБ"), c))
                        .child(self.field("cache_mb", l.t("Cache · MB", "Кеш · МБ"), c))
                        .child(act(
                            "save-limits",
                            l.t("Save limits", "Сохранить лимиты"),
                            c,
                            |s, w, c| {
                                let mut next = s.desk.settings.clone();
                                for k in ["cache_mb", "history_mb", "history_days"] {
                                    match limit(&s.read(k, c)) {
                                        Ok(v) => next[k] = json!(v),
                                        Err(e) => {
                                            s.error = Some(format!("{k} · {e}"));
                                            return;
                                        }
                                    }
                                }
                                s.save(next, w, c)
                            },
                        )),
                ),
            );
        for r in records {
            let n = r[2].as_u64().unwrap_or_default();
            let (k, label) = match r[0].as_str() {
                Some("cache") => ("cache", l.t("Cache", "Кеш")),
                Some("database") => ("database", l.t("Database", "База данных")),
                Some("temporary") => ("temporary", l.t("Temporary", "Временные файлы")),
                Some("logs") => ("logs", l.t("Logs", "Журналы")),
                _ => ("backups", l.t("Backups", "Копии")),
            };
            let mut row = line()
                .child(title(label))
                .child(hint(bytes(n), c))
                .child(div().flex_1());
            if !matches!(k, "logs" | "backups") {
                row = row.child(act(
                    format!("choose-{k}"),
                    l.t("Choose folder…", "Выбрать папку…"),
                    c,
                    move |s, w, c| s.browse(Some(k), w, c),
                ));
                if self.desk.settings[k] != "" {
                    row = row.child(act(
                        format!("reset-{k}"),
                        l.t("Reset", "Сбросить"),
                        c,
                        move |s, w, c| s.folder(k, String::new(), w, c),
                    ))
                }
            }
            body = body.child(
                card(c).child(row).child(code(string(&r[1]), c)).child(
                    div()
                        .w_full()
                        .h_1()
                        .rounded_full()
                        .bg(c.theme().border)
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(c.theme().primary)
                                .w(relative(n as f32 / total.max(1) as f32)),
                        ),
                ),
            )
        }
        body
    }
    pub fn locate(&mut self, w: &mut Window, c: &mut Cx) {
        self.call("locations", Value::Null, w, c, |s, v, w, c| {
            for name in burnish::adapters::names().chain(["uv", "mise"]) {
                let mut path = string(&s.desk.settings["paths"][name]);
                if path.is_empty() {
                    path = string(&v["tools"][name])
                }
                s.put(&format!("global-{name}"), path, w, c)
            }
            s.desk.data = v
        })
    }
    pub fn locations(&self, c: &Cx) -> Div {
        let l = self.locale;
        let mut body = stack()
            .child(self.tool_tabs(c))
            .child(self.settings_back(c).child(hint(
                l.t(
                    "Project paths take priority.",
                    "Пути проекта имеют приоритет.",
                ),
                c,
            )));
        for name in burnish::adapters::names().chain(["uv", "mise"]) {
            let key = format!("global-{name}");
            let status = if !self.desk.data["tools"][name].is_string() {
                l.t("Not found", "Не найдено")
            } else if string(&self.desk.settings["paths"][name]).is_empty() {
                l.t("Automatic", "Автопоиск")
            } else {
                l.t("Manual", "Вручную")
            };
            body = body.child(
                line()
                    .child(div().w_24().child(title(name)).child(hint(status, c)))
                    .child(self.field(&key, name, c))
                    .children([true, false].map(|manual| {
                        act(
                            format!("path-{manual}-{name}"),
                            if manual {
                                l.t("Save", "Сохранить")
                            } else {
                                l.t("Detect", "Автопоиск")
                            },
                            c,
                            move |s, w, c| {
                                let path = if manual {
                                    s.read(&format!("global-{name}"), c).trim().to_string()
                                } else {
                                    String::new()
                                };
                                if manual && !path.starts_with('/') {
                                    s.error = Some(
                                        l.t("Use an absolute path", "Укажите абсолютный путь")
                                            .into(),
                                    );
                                    return;
                                }
                                let mut next = s.desk.settings.clone();
                                next["paths"][name] = json!(path);
                                let apply = move |s: &mut Self, w: &mut Window, c: &mut Cx| {
                                    s.call("save", next, w, c, |s, v, w, c| {
                                        s.desk.settings = v;
                                        s.locate(w, c)
                                    })
                                };
                                if manual {
                                    s.ask(
                                        format!(
                                            "{} {path}?",
                                            l.t("Trust executable", "Доверять программе")
                                        ),
                                        apply,
                                    )
                                } else {
                                    apply(s, w, c)
                                }
                            },
                        )
                    })),
            )
        }
        body
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn storage_limits() {
        for (s, ok) in [
            ("0", false),
            ("1", true),
            ("1000000", true),
            ("1000001", false),
            ("-1", false),
        ] {
            assert_eq!(super::limit(s).is_ok(), ok)
        }
    }
}
