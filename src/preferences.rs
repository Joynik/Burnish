use super::*;
pub(super) fn bytes(n: u64) -> String {
    format!("{:.2} MB", n as f64 / 1048576.)
}
pub(super) fn local_time(v: &Value) -> String {
    v.as_i64()
        .and_then(|n| jiff::Timestamp::from_second(n).ok())
        .map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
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
        use gpui_kit::component::{Icon, IconName as I};
        let l = self.locale;
        let dark = c.theme().is_dark();
        let language = select(
            "pref-language",
            l.name(),
            Locale::OPTIONS.map(|item| item.name().to_string()).to_vec(),
            c,
            |s, name, w, c| {
                if let Some(language) = Locale::OPTIONS.into_iter().find(|l| l.name() == name) {
                    s.set_language(language, w, c);
                }
            },
        );
        let choice = |button: Button, active: bool| {
            selected_action(
                button
                    .h(px(40.))
                    .px_3()
                    .rounded_lg()
                    .bg(c.theme().background)
                    .border_1()
                    .border_color(c.theme().border),
                active,
                c,
            )
        };
        let themes = line().children(
            [
                ("pref-light", false, I::Sun, l.t("Light", "Светлая")),
                ("pref-dark", true, I::Moon, l.t("Dark", "Тёмная")),
            ]
            .map(|(id, value, icon, label)| {
                choice(
                    act(id, label, c, move |s, w, c| {
                        if c.theme().is_dark() != value {
                            s.theme(&ToggleTheme, w, c)
                        }
                    })
                    .icon(icon),
                    value == dark,
                )
                .child(Icon::new(I::Check).small().opacity(if value == dark {
                    1.
                } else {
                    0.
                }))
            }),
        );
        let accents = line().gap_3().children(
            [
                ("accent-light", false, I::Sun, l.t("Light", "Светлая")),
                ("accent-dark", true, I::Moon, l.t("Dark", "Тёмная")),
            ]
            .map(|(id, target, icon, label)| {
                let value = self.accents.get(target);
                let text = accent::hex(value);
                let accessible = format!("{} · {label} · {text}", l.t("Accent", "Акцент"));
                act(id, label, c, move |s, w, c| s.open_picker(target, w, c))
                    .icon(icon)
                    .h(px(42.))
                    .rounded_lg()
                    .accessibility_label(accessible)
                    .child(
                        h_flex()
                            .gap_2()
                            .pl_2()
                            .child(
                                div()
                                    .size_5()
                                    .rounded_full()
                                    .bg(rgb(value))
                                    .border_1()
                                    .border_color(c.theme().foreground.opacity(0.22)),
                            )
                            .child(
                                div()
                                    .font_family(c.theme().mono_font_family.clone())
                                    .child(text),
                            )
                            .child(
                                Icon::new(I::ChevronDown)
                                    .small()
                                    .text_color(c.theme().muted_foreground),
                            ),
                    )
            }),
        );
        let row = |label: &'static str, content: AnyElement| {
            h_flex()
                .gap_3()
                .py_2()
                .child(
                    div()
                        .w(px(110.))
                        .flex_shrink_0()
                        .font_weight(FontWeight::MEDIUM)
                        .child(label),
                )
                .child(div().flex_1().min_w_0().child(content))
        };
        let rule = || div().h(px(1.)).w_full().bg(c.theme().border);
        card(c)
            .p_5()
            .child(row(
                l.t("Language", "Язык"),
                div().w(px(176.)).child(language).into_any_element(),
            ))
            .child(rule())
            .child(row(l.t("Theme", "Тема"), themes.into_any_element()))
            .child(rule())
            .child(row(l.t("Accent", "Акцент"), accents.into_any_element()))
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
                line()
                    .child(title(bytes(total)))
                    .child(div().flex_1())
                    .child(act(
                        "clear-cache",
                        l.t("Clear cache", "Очистить кеш"),
                        c,
                        move |s, w, c| {
                            s.danger(
                                l.t("Clear the tool cache?", "Очистить кеш инструментов?"),
                                l.t("This clears cached data for all projects. Future checks may take longer.", "Burnish удалит кеши всех проектов. Следующие проверки могут занять больше времени."),
                                l.t("Clear cache","Очистить кеш"), w,c,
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
                    field_row()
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
    pub fn locate(&mut self, only: Option<&'static str>, w: &mut Window, c: &mut Cx) {
        self.call("locations", Value::Null, w, c, move |s, v, w, c| {
            for name in burnish::adapters::names().chain(["uv", "mise"]) {
                if only.is_some_and(|key| key != name) {
                    continue;
                }
                let mut path = string(&s.desk.settings["paths"][name]);
                if path.is_empty() {
                    path = string(&v["tools"][name])
                }
                s.put(&format!("global-{name}"), path, w, c)
            }
            s.desk.data = v
        })
    }
    fn change_location(&mut self, name: &'static str, manual: bool, w: &mut Window, c: &mut Cx) {
        let l = self.locale;
        let input = self.read(&format!("global-{name}"), c);
        if !manual && string(&self.desk.settings["paths"][name]).is_empty() {
            let refresh =
                move |s: &mut Self, w: &mut Window, c: &mut Cx| s.locate(Some(name), w, c);
            if input != string(&self.desk.data["tools"][name]) {
                let message = l.t(
                    "Discard the edited path and detect",
                    "Отменить правки пути и найти",
                );
                self.ask(format!("{message} {name}?"), refresh);
            } else {
                refresh(self, w, c);
            }
            return;
        }
        let path = if manual { input.trim() } else { "" };
        if manual && !path.starts_with('/') {
            self.error = Some(
                l.t("Use an absolute path", "Укажите абсолютный путь")
                    .into(),
            );
            return;
        }
        let prompt = if manual {
            format!("{} {path}?", l.t("Trust executable", "Доверять программе"))
        } else {
            let message = l.t(
                "Remove the manual path and use automatic detection for",
                "Сбросить ручной путь и включить автопоиск для",
            );
            format!("{message} {name}?")
        };
        let path = path.to_owned();
        self.ask(prompt, move |s, w, c| {
            let mut next = s.desk.settings.clone();
            next["paths"][name] = json!(path);
            s.call("save", next, w, c, move |s, v, w, c| {
                s.desk.settings = v;
                s.locate(Some(name), w, c)
            })
        });
    }
    pub fn locations(&self, c: &Cx) -> Div {
        let l = self.locale;
        let mut panel = list_panel(c);
        let open = self.desk.open_program.or_else(|| {
            burnish::adapters::names()
                .chain(["uv", "mise"])
                .find(|name| {
                    self.desk.settings["paths"][*name]
                        .as_str()
                        .is_some_and(|p| !p.is_empty())
                })
        });
        for (heading, names) in [
            (
                l.t("Checkers", "Проверки"),
                burnish::adapters::names().collect::<Vec<_>>(),
            ),
            (l.t("Launchers", "Запуск команд"), vec!["uv", "mise"]),
        ] {
            panel = panel.child(
                hint(heading, c)
                    .text_xs()
                    .bg(c.theme().sidebar)
                    .px_3()
                    .py_2()
                    .rounded_md(),
            );
            for name in names {
                panel = panel.child(self.program(name, open == Some(name), c));
            }
        }
        stack()
            .child(
                hint(
                    l.t(
                        "Project paths take priority.",
                        "Пути проекта имеют приоритет.",
                    ),
                    c,
                )
                .text_xs(),
            )
            .child(panel)
    }
    fn program(&self, name: &'static str, open: bool, c: &Cx) -> Div {
        use gpui_kit::{
            assets::IconName as A,
            component::{Icon, IconName as I},
        };
        let l = self.locale;
        let key = format!("global-{name}");
        let configured = self.desk.settings["paths"][name]
            .as_str()
            .unwrap_or_default();
        let found = self.desk.data["tools"][name].as_str();
        let automatic = configured.is_empty();
        let path = if automatic {
            found.unwrap_or_default()
        } else {
            configured
        };
        let (status, color, icon) = if self.desk.data.is_null() && self.desk.busy {
            (
                l.t("Checking…", "Проверка…"),
                c.theme().muted_foreground,
                A::Search,
            )
        } else if found.is_none() {
            (
                l.t("Not found", "Не найдено"),
                c.theme().danger,
                A::TriangleAlert,
            )
        } else if automatic {
            (
                l.t("Automatic", "Автопоиск"),
                c.theme().success,
                A::CircleCheck,
            )
        } else {
            (l.t("Manual", "Вручную"), c.theme().foreground, A::Pencil)
        };
        let short = match name {
            "ruff" | "ty" => "Py",
            "cargo" | "clippy" => "Rs",
            "bunlint" | "bunfmt" => "JS",
            _ => ">_",
        };
        let preview = if path.is_empty() {
            l.t("Set path", "Указать путь")
        } else {
            path
        };
        let header = h_flex()
            .gap_2()
            .w_full()
            .min_w_0()
            .child(stamp(short, c))
            .child(div().w_20().child(name))
            .child(
                h_flex()
                    .gap_1()
                    .w_32()
                    .text_xs()
                    .text_color(color)
                    .child(Icon::new(icon).small())
                    .child(status),
            )
            .child(
                code(if open { String::new() } else { preview.into() }, c)
                    .text_color(c.theme().muted_foreground)
                    .min_w_0()
                    .flex_1()
                    .truncate(),
            )
            .child(
                Icon::new(if open {
                    I::ChevronDown
                } else {
                    I::ChevronRight
                })
                .small(),
            );
        let mut row = v_flex()
            .border_t_1()
            .border_color(c.theme().border)
            .min_w_0()
            .child(
                command(format!("program-{name}"), c, move |s, _, _| {
                    s.desk.open_program = Some(if open { "" } else { name });
                })
                .ghost()
                .w_full()
                .h_10()
                .accessibility_label(format!("{name} · {status} · {preview}"))
                .when(!path.is_empty(), |b| b.tooltip(path.to_owned()))
                .when(open, |b| b.bg(c.theme().primary.opacity(0.10)))
                .child(header),
            );
        if open {
            let reset = if automatic {
                l.t("Detect", "Автопоиск")
            } else {
                l.t("Reset path", "Сбросить путь")
            };
            row = row.child(
                field_row()
                    .px_3()
                    .py_2()
                    .child(self.field(&key, l.t("Executable path", "Путь к программе"), c))
                    .child(
                        act(format!("path-false-{name}"), reset, c, move |s, w, c| {
                            s.change_location(name, false, w, c)
                        })
                        .icon(A::RotateCcw),
                    )
                    .child(
                        act(
                            format!("path-true-{name}"),
                            l.t("Save", "Сохранить"),
                            c,
                            move |s, w, c| s.change_location(name, true, w, c),
                        )
                        .primary()
                        .icon(I::Check),
                    ),
            );
        }
        row
    }
}
#[cfg(test)]
mod tests {
    use super::{Page, Workspace, json};
    use gpui_kit::{AppContext, TestAppContext, WindowOptions, test::TestWindowExt};
    #[gpui_kit::test]
    async fn resetting_a_manual_program_requires_confirmation(cx: &mut TestAppContext) {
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
                s.desk.page = Page::Locations;
                s.desk.settings = json!(burnish::settings::Settings::default());
                s.desk.settings["paths"]["ruff"] = json!("/custom/ruff");
                s.put("global-ruff", "/custom/ruff", w, c);
            });
            w.render_frame(c);
            w.click("path-false-ruff", c);
            assert!(workspace.read(c).desk.confirm.is_some());
            w.render_frame(c);
            w.click("abort", c);
            let s = workspace.read(c);
            assert!(!s.desk.busy);
            assert_eq!(s.desk.settings["paths"]["ruff"], "/custom/ruff");
            assert_eq!(s.read("global-ruff", c), "/custom/ruff");
        })
        .unwrap();
    }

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
