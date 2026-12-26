use super::*;
use burnish::replay::{self, Difference, Field, Preview};
use gpui_kit::{assets::IconName as I, component::Icon};
use std::collections::HashSet;

pub struct Replay {
    pub id: i64,
    pub details: bool,
    saved: bool,
    unchanged: bool,
    expanded: HashSet<usize>,
    result: Option<Result<Preview, String>>,
    _loading: Task<()>,
}

fn name(d: &Difference, l: Locale) -> String {
    use Field::*;
    let tool = match d.name.as_str() {
        "ruff" => "Ruff",
        "clippy" => "Clippy",
        "cargo" => "Cargo",
        a => a,
    };
    let label = match d.field {
        Rules => l.t("Rules", "Правила"),
        Selectors => l.t("Selectors", "Селекторы"),
        Tool | Runtime => return tool.to_owned(),
        Catalog => l.t("Catalog", "Каталог"),
        Profile => l.t("Profile", "Профиль"),
        Options => l.t("Options", "Параметры"),
        Executable => l.t("Executable", "Программа"),
        Runner => l.t("Runner", "Запуск"),
        Revision => l.t("Revision", "Ревизия"),
        Order => l.t("Tool order", "Порядок программ"),
        Targets => l.t("Files", "Файлы"),
        Git => "Git",
        Platform => l.t("System", "Система"),
        Isolation => l.t("Isolation", "Изоляция"),
        Cache => l.t("Cache", "Кеш"),
        Temporary => l.t("Temporary files", "Временные файлы"),
        Burnish => "Burnish",
    };
    format!("{label} {tool}").trim().to_owned()
}

fn value(field: Field, raw: &str, compact: bool) -> String {
    if raw.is_empty() {
        return "—".into();
    }
    if field == Field::Git
        && let Some((branch, oid)) = raw.split_once(" · ")
    {
        return format!(
            "{branch} · {}{}",
            oid.chars().take(8).collect::<String>(),
            if oid.ends_with('*') { " *" } else { "" }
        );
    }
    if compact && raw.chars().count() > 15 {
        return format!(
            "…{}",
            raw.chars()
                .skip(raw.chars().count() - 13)
                .collect::<String>()
        );
    }
    raw.into()
}

impl Replay {
    fn summary(&self, preview: &Preview, l: Locale) -> String {
        let req = preview.request();
        let project = req
            .project
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let scope = if req.git.staged {
            l.t("Staged", "Индекс")
        } else if req.git.since.is_some() {
            l.t("Since commit", "От коммита")
        } else if req.git.active() {
            l.t("Git changes", "Изменения Git")
        } else if req.path.is_empty() {
            l.t("Entire project", "Весь проект")
        } else {
            l.t("Selected files", "Выбранные файлы")
        };
        let mode = req
            .tool
            .as_deref()
            .or(req.profile.as_deref())
            .unwrap_or_else(|| l.level(&req.level));
        format!("{project}  ·  {scope}  ·  {mode}")
    }
    fn segment(&self, legacy: bool, base: Hsla, l: Locale, c: &Cx) -> Div {
        let id = self.id;
        let details = self.details;
        h_flex()
            .p_1()
            .gap_1()
            .rounded_lg()
            .bg(if c.theme().is_dark() {
                rgb(0x111118)
            } else {
                rgb(0xeeeef4)
            })
            .when(details, |v| v.w(px(320.)))
            .children(
                [
                    (false, "replay-current", l.t("Current", "Текущие")),
                    (true, "replay-saved", l.t("Saved", "Сохранённые")),
                ]
                .map(|(saved, key, label)| {
                    let active = self.saved == saved;
                    act(key, label, c, move |s, w, c| {
                        if !active {
                            s.open_replay(id, saved, details, w, c)
                        }
                    })
                    .ghost()
                    .flex_1()
                    .rounded_md()
                    .selected(active)
                    .disabled(legacy && saved)
                    .when(active, |b| {
                        b.icon(I::Check).bg(base).text_color(accent::ink(base))
                    })
                }),
            )
    }
    fn row(&self, i: usize, d: &Difference, l: Locale, c: &Cx) -> Div {
        let label = name(d, l);
        let interactive = self.details && (!d.added.is_empty() || !d.removed.is_empty());
        let open = self.expanded.contains(&i);
        let icon = if interactive {
            if open {
                I::ChevronDown
            } else {
                I::ChevronRight
            }
        } else {
            match d.field {
                Field::Rules | Field::Selectors | Field::Options => I::Settings2,
                Field::Git => I::GitBranch,
                Field::Executable | Field::Tool | Field::Runtime => I::SquareTerminal,
                Field::Cache | Field::Temporary => I::Folder,
                _ => I::Info,
            }
        };
        let cell = |raw: &str| {
            let text = value(d.field, raw, !self.details);
            code(text, c).when(self.details, |v| v.flex_1().min_w_0().truncate())
        };
        let row = h_flex()
            .gap_2()
            .w_full()
            .when(self.details, |v| {
                v.child(Icon::new(icon).small().text_color(if interactive {
                    c.theme().primary
                } else {
                    c.theme().muted_foreground
                }))
            })
            .child(
                div()
                    .text_sm()
                    .truncate()
                    .when(self.details, |v| v.w(px(220.)))
                    .when(!self.details, |v| {
                        v.flex_1().min_w_0().text_color(c.theme().muted_foreground)
                    })
                    .child(label.clone()),
            )
            .child(cell(&d.before))
            .child(
                Icon::new(I::ArrowRight)
                    .small()
                    .text_color(c.theme().muted_foreground),
            )
            .child(cell(&d.after));
        if !self.details {
            return row;
        }
        let tooltip = format!("{label}   {}  →  {}", d.before, d.after);
        let mut body = v_flex().border_b_1().border_color(c.theme().border);
        if interactive {
            body = body.child(
                Button::new(SharedString::from(format!("replay-rule-{i}")))
                    .ghost()
                    .w_full()
                    .px_3()
                    .h_9()
                    .child(row)
                    .accessibility_label(tooltip.clone())
                    .tooltip(tooltip)
                    .on_click(c.listener(move |s, _, _, c| {
                        if let Some(p) = &mut s.desk.replay
                            && !p.expanded.remove(&i)
                        {
                            p.expanded.insert(i);
                        }
                        c.notify();
                    })),
            );
            if open {
                let mut diff = stack().px_4().py_3().bg(c.theme().sidebar);
                for (sign, caption, codes, color) in [
                    ("+", l.t("Added", "Добавлено"), &d.added, c.theme().success),
                    ("−", l.t("Removed", "Убрано"), &d.removed, c.theme().danger),
                ] {
                    if !codes.is_empty() {
                        diff = diff.child(
                            h_flex()
                                .items_start()
                                .child(
                                    div()
                                        .w_40()
                                        .text_sm()
                                        .text_color(color)
                                        .child(format!("{sign} {caption} · {}", codes.len())),
                                )
                                .child(div().flex_1().min_w_0().child(code(codes.join("   "), c))),
                        );
                    }
                }
                body = body.child(diff);
            }
        } else {
            body = body.child(
                div()
                    .id(SharedString::from(format!("replay-pair-{i}")))
                    .px_3()
                    .py_2()
                    .child(row)
                    .tooltip(move |w, c| {
                        gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(w, c)
                    }),
            );
        }
        body
    }

    fn comparison(&self, preview: &Preview, l: Locale, c: &Cx) -> Div {
        let count = preview.changes();
        let extra = preview.differences.len() - count;
        let mut body = v_flex().gap_2().when(self.details, |v| v.gap_0());
        if preview.legacy {
            body = body.child(
                hint(
                    l.t(
                        "No snapshot. Only current settings are available.",
                        "Снимка нет. Доступны только текущие настройки.",
                    ),
                    c,
                )
                .py_2(),
            );
        }
        if let Some(tool) = preview.changed_commands().first().cloned() {
            body = body
                .child(div().text_sm().text_color(c.theme().warning).child(format!(
                    "{} {}",
                    l.t(
                        "Review changed commands for",
                        "Проверьте изменённые команды для"
                    ),
                    preview.changed_commands().join(", ")
                )))
                .child(
                    act(
                        "review-command",
                        l.t("Tool editor…", "Конструктор…"),
                        c,
                        move |s, w, c| s.review_command(&tool, w, c),
                    )
                    .ghost(),
                );
        }
        let before = format!("{} №{}", l.t("Run", "В проверке"), self.id);
        let after = if self.saved {
            l.t("On replay", "При повторе")
        } else {
            l.t("Now", "Сейчас")
        };
        if count == 0 && !preview.legacy {
            body = body.child(
                h_flex()
                    .py_2()
                    .gap_2()
                    .child(Icon::new(I::Check).small().text_color(c.theme().success))
                    .child(hint(
                        l.t("No recorded differences", "По данным снимка изменений нет"),
                        c,
                    )),
            );
        }
        if self.details {
            body = body.child(
                h_flex()
                    .bg(c.theme().muted)
                    .px_3()
                    .py_2()
                    .gap_2()
                    .child(hint(l.t("Parameter", "Параметр"), c).w(px(244.)))
                    .child(hint(before, c).flex_1())
                    .child(div().w_4())
                    .child(hint(after, c).flex_1()),
            );
        } else if count > 0 {
            body = body.child(hint(format!("{before} → {after}"), c).text_xs());
        }
        let limit = if self.details { count } else { count.min(4) };
        for (i, d) in preview.differences.iter().take(limit).enumerate() {
            body = body.child(self.row(i, d, l, c));
        }
        if !self.details && count > limit {
            body = body.child(hint(
                format!("{} {}", l.t("More changes", "Ещё изменений"), count - limit),
                c,
            ));
        }
        if self.details && extra > 0 {
            body = body.child(
                h_flex().py_2().child(
                    act(
                        "replay-unchanged",
                        format!("{} · {extra}", l.t("Unchanged", "Без изменений")),
                        c,
                        |s, _, _| {
                            if let Some(p) = &mut s.desk.replay {
                                p.unchanged = !p.unchanged;
                            }
                        },
                    )
                    .ghost()
                    .icon(if self.unchanged {
                        I::ChevronDown
                    } else {
                        I::ChevronRight
                    }),
                ),
            );
            if self.unchanged {
                for (i, d) in preview.differences.iter().enumerate().skip(count) {
                    body = body.child(self.row(i, d, l, c))
                }
            }
        }
        body
    }
}

impl Workspace {
    pub fn replay_details(&self) -> bool {
        self.desk.replay.as_ref().is_some_and(|p| p.details)
    }
    pub fn open_replay(&mut self, id: i64, saved: bool, details: bool, w: &mut Window, c: &mut Cx) {
        if self.pending || self.desk.busy || self.desk.confirm.is_some() {
            return;
        }
        let loading = c.spawn_in(w, async move |this, c| {
            let result = c
                .background_spawn(async move {
                    replay::preview(id, saved).map_err(|e| format!("{e:#}"))
                })
                .await;
            this.update_in(c, |s, _, c| {
                if let Some(p) = &mut s.desk.replay
                    && p.id == id
                    && p.saved == saved
                {
                    p.result = Some(result);
                    c.notify();
                }
            })
            .ok();
        });
        self.desk.replay = Some(Replay {
            id,
            details,
            saved,
            unchanged: false,
            expanded: HashSet::new(),
            result: None,
            _loading: loading,
        });
        c.notify()
    }
    fn review_command(&mut self, tool: &str, w: &mut Window, c: &mut Cx) {
        self.go(Page::Tools, w, c);
        let definition = self.desk.settings["tools"][tool].clone();
        if definition.is_object() {
            self.load_tool(tool, definition, true, w, c);
        }
    }
    pub(super) fn start_replay(&mut self, w: &mut Window, c: &mut Cx) {
        let Some(Ok(preview)) = self.desk.replay.as_ref().and_then(|p| p.result.as_ref()) else {
            return;
        };
        if preview.changed_commands().is_empty() {
            self.run_replay(false, w, c);
        } else {
            self.ask(
                format!(
                    "{} {}?",
                    self.locale.t(
                        "Run the changed, currently trusted commands for",
                        "Запустить изменённые команды с действующим доверием для"
                    ),
                    preview.changed_commands().join(", ")
                ),
                |s, w, c| s.run_replay(true, w, c),
            );
        }
    }
    fn run_replay(&mut self, confirmed: bool, w: &mut Window, c: &mut Cx) {
        let Some(Ok(preview)) = self.desk.replay.take().and_then(|p| p.result) else {
            return;
        };
        self.restore_replay(preview.request(), w, c);
        self.launch(Value::Null, Some((preview, confirmed)), w, c);
    }
    fn restore_replay(&mut self, req: &Request, w: &mut Window, c: &mut Cx) {
        self.project = Some(req.project.clone());
        self.level = history_view::saved_level(&json!({"level":req.level})).unwrap_or("standard");
        self.init_options(w, c);
        let policy = &req.policy;
        if policy.enabled() {
            // CLI policies without a named gate use the strict defaults.
            self.desk.options["gate"] = policy.gate.as_deref().unwrap_or("strict").into();
            self.desk.options["deny"] = policy.deny_excluded.into();
            let (errors, warnings) = policy.limits();
            self.put("errors", errors.to_string(), w, c);
            self.put("warnings", warnings.to_string(), w, c);
            self.put("required", policy.require_tool.join(", "), w, c);
        }
        self.desk.options["scope"] = json!(if req.git.staged {
            "staged"
        } else if req.git.since.is_some() {
            "since"
        } else if req.git.active() {
            "changed"
        } else if !req.path.is_empty() {
            "files"
        } else {
            "all"
        });
        self.desk.options["review"] = req.git.review.into();
        self.desk.options["lines"] = req.git.lines.into();
        self.desk.options["incremental"] = req.incremental.into();
        self.desk.options["skip"] = req.no_doctor.into();
        if let Some(profile) = &req.profile {
            self.desk.options["profile"] = profile.clone().into();
        }
        if let Some(lang) = &req.lang {
            self.desk.options["lang"] = json!(csv(lang));
        }
        if let Some(revision) = &req.git.since {
            self.put("revision", revision.clone(), w, c);
        }
        self.desk.paths = req.path.clone();
    }
    pub fn replay_panel(&self, p: &Replay, c: &Cx) -> Div {
        let l = self.locale;
        let base = rgb(self.accents.get(c.theme().is_dark())).into();
        let id = p.id;
        let details = p.details;
        let preview = p.result.as_ref().and_then(|v| v.as_ref().ok());
        let close = l.t("Close", "Закрыть");
        let context = || {
            h_flex()
                .gap_2()
                .min_w_0()
                .child(Icon::new(I::Folder).small())
                .child(
                    hint(preview.map_or_else(String::new, |r| p.summary(r, l)), c)
                        .truncate()
                        .min_w_0(),
                )
        };
        let header = h_flex()
            .gap_2()
            .child(
                Icon::new(I::RotateCcw)
                    .small()
                    .text_color(c.theme().primary),
            )
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("{} №{id}", l.t("Replay", "Повторить"))),
            )
            .child(div().flex_1())
            .when(details, |v| v.child(context()))
            .when(!details, |v| {
                v.child(
                    Button::new("replay-close")
                        .ghost()
                        .small()
                        .icon(I::X)
                        .accessibility_label(close)
                        .tooltip(close)
                        .on_click(c.listener(|s, _, _, c| {
                            s.desk.replay = None;
                            s.desk.confirm = None;
                            c.notify()
                        })),
                )
            });
        let mut body = stack()
            .child(header)
            .when(!details && preview.is_some(), |v| v.child(context()))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .when(details, |v| v.flex_row().items_center())
                    .when(!details, |v| v.flex_col())
                    .child(div().text_sm().child(l.t("Settings", "Настройки")))
                    .child(p.segment(preview.is_some_and(|p| p.legacy), base, l, c))
                    .when(details, |v| {
                        v.child(div().flex_1()).when_some(preview, |v, r| {
                            v.child(hint(
                                format!("{} · {}", l.t("Changes", "Изменения"), r.changes()),
                                c,
                            ))
                        })
                    }),
            );
        body = match &p.result {
            None => body.child(hint(
                l.t("Checking the environment…", "Проверяю окружение…"),
                c,
            )),
            Some(Err(e)) => body
                .child(hint(
                    l.t(
                        "Cannot replay. Check the project and tool settings.",
                        "Повтор недоступен. Проверьте проект и настройки программы.",
                    ),
                    c,
                ))
                .child(
                    div()
                        .text_sm()
                        .text_color(c.theme().warning)
                        .child(e.clone()),
                )
                .child(
                    line()
                        .child(act(
                            "replay-review",
                            l.t("Tool editor…", "Конструктор…"),
                            c,
                            {
                                let tool = e
                                    .strip_prefix("untrusted tool: ")
                                    .unwrap_or_default()
                                    .to_owned();
                                move |s, w, c| s.review_command(&tool, w, c)
                            },
                        ))
                        .child(act(
                            "replay-refresh",
                            l.t("Refresh", "Обновить"),
                            c,
                            move |s, w, c| {
                                let saved = s.desk.replay.as_ref().is_some_and(|p| p.saved);
                                s.open_replay(id, saved, details, w, c)
                            },
                        )),
                ),
            Some(Ok(preview)) => body.child(p.comparison(preview, l, c)),
        };
        let note = if p.saved {
            l.t(
                "Saved settings apply once. Files and tools stay current.",
                "Настройки на один запуск. Файлы и программы остаются текущими.",
            )
        } else {
            l.t(
                "Uses current files and tools.",
                "Используются текущие файлы и программы.",
            )
        };
        let footer = h_flex()
            .gap_2()
            .pt_3()
            .border_t_1()
            .border_color(c.theme().border)
            .when(details, |v| v.child(hint(note, c).flex_1().min_w_0()))
            .when(!details, |v| v.child(div().flex_1()))
            .child(
                act(
                    "replay-details",
                    if details {
                        l.t("Back", "Назад")
                    } else {
                        l.t("Details…", "Подробнее…")
                    },
                    c,
                    |s, _, _| {
                        if let Some(p) = &mut s.desk.replay {
                            p.details = !p.details;
                        }
                    },
                )
                .ghost()
                .disabled(preview.is_none() && !details),
            )
            .child(
                act(
                    "replay-launch",
                    l.t("Run", "Запустить"),
                    c,
                    |s, w, c| s.start_replay(w, c),
                )
                .primary()
                .bg(base)
                .text_color(accent::ink(base))
                .icon(I::Play)
                .disabled(preview.is_none() || self.desk.confirm.is_some()),
            );
        v_flex()
            .h_full()
            .min_w_0()
            .p_4()
            .gap_3()
            .when(details, |v| v.flex_1().p_5())
            .when(!details, |v| {
                v.w(px(360.))
                    .flex_shrink_0()
                    .border_l_1()
                    .border_color(c.theme().border)
                    .bg(c.theme().sidebar)
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .overflow_y_scrollbar()
                    .id(if details {
                        "replay-table"
                    } else {
                        "replay-inspector"
                    }),
            )
            .when(!details, |v| v.child(hint(note, c).text_xs()))
            .child(footer)
    }
}

#[cfg(test)]
mod shortcut_tests {
    use super::{AppContext, Page, Replay, RunCheck, WindowOptions, Workspace};
    use gpui_kit::TestAppContext;
    #[gpui_kit::test]
    async fn shortcut_waits_for_replay_instead_of_starting_the_active_project(
        cx: &mut TestAppContext,
    ) {
        cx.update(gpui_kit::init);
        let (handle, workspace) = cx
            .update(|c| {
                gpui_kit::open_window(WindowOptions::default(), c, |w, c| {
                    c.new(|c| Workspace::new(None, w, c))
                })
            })
            .await
            .unwrap();
        let project = tempfile::tempdir().unwrap();
        cx.update_window(handle, |_, w, c| {
            workspace.update(c, |s, c| {
                s.desk.page = Page::History;
                s.project = Some(project.path().into());
                s.desk.replay = Some(Replay {
                    id: 2,
                    details: true,
                    saved: false,
                    unchanged: false,
                    expanded: Default::default(),
                    result: None,
                    _loading: c.spawn(async |_, _| {}),
                });
                s.check(&RunCheck, w, c);
                assert!(!s.pending);
                assert_eq!(s.desk.page, Page::History);
                assert!(s.desk.replay.is_some());
            })
        })
        .unwrap();
    }
    #[gpui_kit::test]
    async fn replay_restores_quality_gate_for_the_next_check(cx: &mut TestAppContext) {
        crate::with_test_workspace(cx, |workspace, w, c| {
            workspace.update(c, |s, c| {
                for (gate, warnings) in [("strict", 2), ("standard", 5), ("off", 0)] {
                    let mut req = super::Request::default();
                    if gate != "off" {
                        req.policy.gate = Some(gate.to_owned());
                        req.policy.max_new_errors = Some(1);
                        req.policy.max_new_warnings = (gate == "strict").then_some(2);
                        req.policy.require_tool = vec!["ruff".into(), "mypy".into()];
                        req.policy.deny_excluded = true;
                    }
                    s.restore_replay(&req, w, c);
                    let next = s.request(c).unwrap();
                    if gate == "off" {
                        assert_eq!(next["policy"], serde_json::json!({}));
                    } else {
                        let expected = serde_json::json!({
                            "gate":gate, "max_new_errors":1, "max_new_warnings":warnings,
                            "deny_excluded":true, "require_tool":["ruff","mypy"]
                        });
                        assert_eq!(next["policy"], expected);
                    }
                }
            });
        })
        .await;
    }
    #[gpui_kit::test]
    async fn closing_replay_cancels_its_pending_confirmation(cx: &mut TestAppContext) {
        crate::with_test_workspace(cx, |workspace, w, c| {
            use gpui_kit::test::TestWindowExt;
            workspace.update(c, |s, c| {
                s.desk.page = Page::History;
                s.desk.replay = Some(Replay {
                    id: 1,
                    details: false,
                    saved: false,
                    unchanged: false,
                    expanded: Default::default(),
                    result: None,
                    _loading: c.spawn(async |_, _| {}),
                });
                s.ask("Run changed command?", |_, _, _| {
                    panic!("unexpected execution")
                });
            });
            w.render_frame(c);
            w.click("replay-close", c);
            assert!(workspace.read(c).desk.replay.is_none());
            assert!(workspace.read(c).desk.confirm.is_none());
        })
        .await;
    }
}
