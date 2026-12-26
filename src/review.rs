use super::*;
use burnish::outcome::Change;

pub fn collect(run: engine::Run, policy: Policy) -> Result<(Results, Value)> {
    let previous = history::previous_ms(&*history::connection()?, run.id)?;
    let quality = policy.evaluate(&run);
    let active = run
        .reports
        .iter()
        .flat_map(|r| &r.findings)
        .filter(|f| !f.excluded)
        .count();
    let meta = json!({"project":run.project,"id":run.id,"compared":run.compared_to,"timings":run.timings,"previous":previous,
        "active":active,"quality":quality,"blocker":history::pin_blocker(&run),"policy":policy});
    Ok((Results::from(run), meta))
}
impl Workspace {
    pub fn load_run(&mut self, id: i64, level: Option<&'static str>, w: &mut Window, c: &mut Cx) {
        let policy = if self.desk.meta["id"] == id {
            self.desk.meta["policy"].clone()
        } else {
            json!({})
        };
        self.desk.busy = true;
        c.spawn_in(w, async move |this, c| {
            let result = c
                .background_spawn(async move {
                    let run = history::load(&*history::connection()?, id, false)?;
                    let policy = match &run.snapshot {
                        Some(snapshot) => snapshot.request.policy.clone(),
                        None => serde_json::from_value(policy)?,
                    };
                    collect(run, policy)
                })
                .await;
            this.update_in(c, |s, w, c| {
                s.desk.busy = false;
                match result {
                    Ok((r, m)) => {
                        if s.desk.meta["id"] != id {
                            s.reset(w, c);
                            s.init_options(w, c);
                            if let Some(level) = level {
                                s.level = level;
                            }
                            s.project = Some(PathBuf::from(string(&m["project"])));
                        }
                        s.go(Page::Check, w, c);
                        s.desk.meta = m;
                        s.filter(|d| d.run = Some(Arc::new(r)), c);
                        s.inspect(c)
                    }
                    Err(e) => s.error = Some(format!("{e:#}")),
                }
                c.notify()
            })
            .ok();
        })
        .detach();
    }
    fn refresh_run(&mut self, w: &mut Window, c: &mut Cx) {
        if let Some(id) = self.desk.meta["id"].as_i64() {
            self.load_run(id, None, w, c)
        }
    }
    pub fn timing(&self, c: &Cx) -> Div {
        let l = self.locale;
        let m = &self.desk.meta;
        let t = &m["timings"];
        let q = &m["quality"];
        let blocker = match m["blocker"].as_str() {
            Some("external") => l.t("External project settings", "Внешние настройки проекта"),
            Some(_) => l.t("Incomplete check", "Незавершённая проверка"),
            None => "",
        };
        let mut body = stack()
            .child(
                line()
                    .child(title(format!(
                        "#{}    {} {}",
                        m["id"],
                        display(&t["total_ms"]),
                        l.t("ms", "мс")
                    )))
                    .child(hint(
                        format!(
                            "{}  {}   ·   {}  {}",
                            l.t("Previous", "Ранее"),
                            display(&m["previous"]),
                            l.t("Baseline", "База"),
                            display(&m["compared"])
                        ),
                        c,
                    ))
                    .child(
                        act(
                            "pin",
                            l.t("Pin baseline", "Закрепить базу"),
                            c,
                            move |s, _, _| {
                                s.ask(
                                    l.t(
                                        "Replace the baseline for this scope?",
                                        "Заменить базу для этой области?",
                                    ),
                                    |s, w, c| {
                                        s.call(
                                            "pin",
                                            s.desk.meta["id"].clone(),
                                            w,
                                            c,
                                            |s, _, _, _| {
                                                s.desk.notice =
                                                    s.locale.t("Pinned", "Закреплено").into()
                                            },
                                        )
                                    },
                                )
                            },
                        )
                        .disabled(!blocker.is_empty()),
                    )
                    .child(hint(blocker, c)),
            )
            .child(
                card(c)
                    .child(title(l.t("Quality", "Качество")))
                    .child(facts(
                        l,
                        m,
                        &[("active", "Active findings", "Активные замечания")],
                        c,
                    ))
                    .when_else(
                        m["compared"].is_null(),
                        |card| {
                            card.child(hint(
                                l.t("No baseline for comparison", "Нет базы для сравнения"),
                                c,
                            ))
                            .child(facts(
                                l,
                                q,
                                &[
                                    ("reason", "Gate", "Порог качества"),
                                    ("code", "Exit code", "Код выхода"),
                                    ("missing", "Missing tools", "Нет инструментов"),
                                    ("excluded", "Excluded", "Исключены"),
                                ],
                                c,
                            ))
                        },
                        |card| card.child(quality(l, q, c)),
                    ),
            )
            .child(
                card(c)
                    .child(title(l.t("Duration · ms", "Время · мс")))
                    .child(facts(
                        l,
                        t,
                        &[
                            ("setup_ms", "Setup", "Подготовка"),
                            ("queue_ms", "Queue", "Очередь"),
                            ("git_ms", "Git", "Git"),
                            ("reference_ms", "Reference", "База"),
                            ("doctor_ms", "Doctor", "Doctor"),
                            ("history_ms", "History", "История"),
                            ("cleanup_ms", "Cleanup", "Очистка"),
                            (
                                "process_peak_bytes",
                                "Peak memory · bytes",
                                "Пик памяти · байты",
                            ),
                        ],
                        c,
                    )),
            );
        for step in rows(&t["steps"]) {
            let ratio = step["elapsed_ms"].as_f64().unwrap_or(0.)
                / t["total_ms"].as_f64().unwrap_or(1.).max(1.);
            body = body.child(
                card(c)
                    .child(line().child(title(string(&step["tool"]))).child(format!(
                        "{} {}     ·   {}  {}    ·    {} {}",
                        step["elapsed_ms"],
                        l.t("ms", "мс"),
                        l.t("Reused", "Повторно"),
                        step["reused"],
                        step["cache_bytes"],
                        l.t("B", "Б")
                    )))
                    .child(
                        div()
                            .rounded_full()
                            .bg(c.theme().primary)
                            .h_1()
                            .w(relative(ratio.min(1.) as f32)),
                    )
                    .child(code(string(&step["cache_directory"]), c)),
            )
        }
        body
    }
    pub fn exclude_buttons(&self, c: &Cx) -> Div {
        let Some((id, _, f)) = self.selected(c) else {
            return div();
        };
        if f.excluded || f.change == Change::Resolved || f.code.is_empty() || f.file.is_empty() {
            return div();
        }
        let l = self.locale;
        let mut choices = vec![];
        for directory in [false, true] {
            let file = if directory {
                f.file.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
            } else {
                &f.file
            };
            if file.is_empty() {
                continue;
            }
            let data =
                json!({"id":id,"code":f.code,"tool":f.tool,"file":file,"directory":directory});
            let msg = format!("{}  {}  ·  {}?", l.t("Exclude", "Исключить"), f.code, file);
            let label = if directory {
                l.t("In folder…", "В папке…")
            } else {
                l.t("In file…", "В файле…")
            };
            choices.push(((data, msg), label.into(), false));
        }
        div().child(choice_menu(
            Button::new("exclude-finding")
                .outline()
                .small()
                .label(l.t("Exclude…", "Исключить…")),
            choices,
            c,
            |s, (data, msg), _, _| {
                s.ask(msg, move |s, w, c| {
                    s.call("exclude", data, w, c, |s, _, w, c| s.refresh_run(w, c))
                })
            },
        ))
    }
    pub fn exclusions(&mut self, w: &mut Window, c: &mut Cx) {
        self.call("exclusions", json!(self.path()), w, c, |s, v, _, _| {
            s.desk.data = v
        })
    }
    pub fn excluded(&self, c: &Cx) -> Div {
        let l = self.locale;
        let mut body = stack().child(hint(
            format!("{}   ·   {}", self.path(), rows(&self.desk.data).len()),
            c,
        ));
        for item in rows(&self.desk.data) {
            let id = item["id"].as_i64().unwrap_or_default();
            let disabled = item["state"] == "disabled";
            let mut row = line()
                .child(title(format!(
                    "{}  ·  {}",
                    string(&item["tool"]),
                    string(&item["rule"])
                )))
                .child(string(&item["path"]));
            for (op, label, payload) in [
                (
                    "revoke",
                    l.t("Revoke", "Отозвать"),
                    json!({"id":id,"expected":item,"project":self.path()}),
                ),
                (
                    "set_exclusion_disabled",
                    if disabled {
                        l.t("Enable", "Включить")
                    } else {
                        l.t("Disable", "Отключить")
                    },
                    json!({"id":id,"expected":item,"project":self.path(),"disabled":!disabled}),
                ),
            ] {
                row = row.child(act(format!("{op}-{id}"), label, c, move |s, w, c| {
                    let data = payload.clone();
                    let title = format!("{label} #{id}?");
                    let detail = format!(
                        "{} · {}",
                        string(&data["expected"]["rule"]),
                        string(&data["expected"]["path"])
                    );
                    let apply = move |s: &mut Workspace, w: &mut Window, c: &mut Cx| {
                        s.call(op, data, w, c, |s, _, w, c| s.refresh_run(w, c))
                    };
                    if op == "revoke" {
                        s.danger(title, detail, label, w, c, apply)
                    } else {
                        s.ask(title, apply)
                    }
                }))
            }
            body = body.child(
                card(c)
                    .child(row)
                    .child(facts(
                        l,
                        item,
                        &[
                            ("state", "State", "Состояние"),
                            ("author", "Author", "Автор"),
                            ("reason", "Reason", "Причина"),
                            ("hits", "Matches", "Совпадения"),
                            ("run", "Run", "Проверка"),
                        ],
                        c,
                    ))
                    .child(hint(
                        format!(
                            "{}  {}    ·    {}  {}",
                            l.t("Last used", "Применено"),
                            crate::preferences::local_time(&item["last_used"]),
                            l.t("Expires", "До"),
                            crate::preferences::local_time(&item["expires"])
                        ),
                        c,
                    )),
            )
        }
        body
    }
    pub(super) fn output(
        &mut self,
        format: &'static str,
        offset: usize,
        w: &mut Window,
        c: &mut Cx,
    ) {
        let d = self.table.read(c).delegate();
        let m = &self.desk.meta;
        let opts = report_options(d, m, format, offset);
        let (op, data) = if format == "original" {
            ("original", json!({"id":m["id"],"tool":d.tool}))
        } else {
            ("render", json!({"id":m["id"],"options":opts}))
        };
        self.call(op, data, w, c, move |s, v, w, c| {
            s.go(Page::Output, w, c);
            s.desk.data = json!({"format":format,"offset":offset,"value":v});
        })
    }
    pub fn output_view(&self, c: &Cx) -> Div {
        let l = self.locale;
        let m = &self.desk.data;
        let v = &m["value"];
        let offset = m["offset"].as_u64().unwrap_or(0) as usize;
        let format = match m["format"].as_str() {
            Some("json") => "json",
            Some("agent") => "agent",
            _ => "original",
        };
        let text = if v.is_string() {
            string(v)
        } else {
            format!("{}\n{}", string(&v["stdout"]), string(&v["stderr"]))
        };
        let copy = text.clone();
        let mut header = line().child(title(format)).child(act(
            "copy-output",
            if format == "original" {
                l.t("Copy all", "Копировать всё")
            } else {
                l.t("Copy page", "Копировать страницу")
            },
            c,
            move |_, _, c| c.write_to_clipboard(ClipboardItem::new_string(copy.clone())),
        ));
        if format != "original" {
            header = header
                .child(hint(
                    format!(
                        "{}  {}    ·    {}  {}",
                        l.t("Exit code", "Код выхода"),
                        v["code"],
                        l.t("Page", "Страница"),
                        offset / 50 + 1
                    ),
                    c,
                ))
                .child(
                    named(
                        act("prev", "←", c, move |s, w, c| {
                            s.output(format, offset.saturating_sub(50), w, c)
                        }),
                        l.t("Previous page", "Предыдущая страница"),
                    )
                    .disabled(offset == 0),
                )
                .child(
                    named(
                        act("next", "→", c, move |s, w, c| {
                            s.output(format, offset + 50, w, c)
                        }),
                        l.t("Next page", "Следующая страница"),
                    )
                    .disabled(v["remaining"].as_u64().unwrap_or(0) == 0),
                )
        }
        stack().child(header).child(card(c).child(code(text, c)))
    }
    pub fn editor(&self, c: &Cx) -> Div {
        let l = self.locale;
        stack()
            .child(self.field("editor-path", l.t("Executable", "Программа"), c))
            .child(self.field(
                "editor-args",
                l.t("Arguments · JSON array", "Аргументы · массив JSON"),
                c,
            ))
            .child(line().child(act(
                "run-editor",
                l.t("Open in editor", "Открыть в редакторе"),
                c,
                move |s, _, c| {
                    let Some((id, n, _)) = s.selected(c) else {
                        return;
                    };
                    s.open_editor(id, n, "custom", c)
                },
            )))
    }
}
fn report_options(d: &Diagnostics, m: &Value, format: &str, offset: usize) -> Value {
    let mut opts = m["policy"].clone();
    opts["tool"] = json!(d.tool);
    opts["format"] = json!(format);
    opts["offset"] = json!(offset);
    opts["limit"] = 50.into();
    opts["severity"] = json!((!d.severity.is_empty()).then_some(d.severity));
    opts["search"] = json!(d.query);
    opts["excluded_only"] = json!(d.mode == "excluded");
    opts["change"] = json!((!matches!(d.mode, "" | "excluded")).then_some(d.mode));
    opts
}

pub(super) fn review_modes(
    l: Locale,
    m: &Value,
    selected: &str,
) -> impl Iterator<Item = (&'static str, &'static str)> {
    [
        ("", l.t("Active", "Активные")),
        ("new", l.t("New", "Новые")),
        ("existing", l.t("Existing", "Прежние")),
        ("resolved", l.t("Resolved", "Устранены")),
        ("excluded", l.t("Excluded", "Исключены")),
        ("ambiguous", l.t("Ambiguous", "Неоднозначные")),
    ]
    .into_iter()
    .filter(move |(key, _)| {
        matches!(*key, "" | "excluded")
            || (m["compared"].is_number()
                && (*key != "ambiguous"
                    || m["quality"]["ambiguous"] != 0
                    || selected == "ambiguous"))
    })
}

#[cfg(test)]
mod tests {
    use super::{Locale, Value, json, review_modes};
    #[test]
    fn agent_and_json_reports_follow_the_selected_change_filter() {
        let mut d = super::Diagnostics::default();
        for format in ["agent", "json"] {
            for mode in ["", "new", "existing", "excluded", "ambiguous", "resolved"] {
                d.mode = mode;
                let options = super::report_options(&d, &json!({"policy":{}}), format, 0);
                assert_eq!(options["excluded_only"], mode == "excluded");
                if matches!(mode, "" | "excluded") {
                    assert!(options["change"].is_null())
                } else {
                    assert_eq!(options["change"], mode)
                }
            }
        }
    }
    #[test]
    fn comparison_modes_require_a_baseline_in_both_languages() {
        for locale in Locale::OPTIONS {
            let keys = |m: Value| {
                review_modes(locale, &m, "")
                    .map(|(key, _)| key)
                    .collect::<Vec<_>>()
            };
            assert_eq!(keys(json!({"compared":null})), ["", "excluded"]);
            assert_eq!(
                keys(json!({"compared":1,"quality":{"ambiguous":1}})),
                ["", "new", "existing", "resolved", "excluded", "ambiguous"]
            );
        }
    }
}
