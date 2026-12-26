//! Local integration tests for the current, possibly untrusted, editor draft.
use super::*;
use burnish::{
    cases::{self, Case, Event, Expected, Sample},
    custom::{Preview, Tool},
    outcome::StepStatus,
};

mod view;

pub struct Book {
    id: String,
    tool: Arc<Tool>,
    tests: Arc<Vec<Case>>,
    results: Vec<Option<Expected>>,
    selected: usize,
    pub editor: Option<Editor>,
}

pub struct Editor {
    index: Option<usize>,
    json: bool,
    stderr: bool,
    timeout: bool,
    status: StepStatus,
    severity: Option<String>,
    captured: bool,
    dirty: bool,
    checked: Option<(Expected, Expected)>,
}

impl Editor {
    fn changed(&mut self) {
        self.checked = None;
        self.dirty = true;
    }
}

impl Book {
    pub(super) fn dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.dirty)
    }

    fn new(id: String, tool: Tool, tests: Vec<Case>) -> Self {
        Self {
            id,
            tool: Arc::new(tool),
            results: vec![None; tests.len()],
            tests: Arc::new(tests),
            selected: 0,
            editor: None,
        }
    }
}

fn clean(name: String, json: bool) -> Case {
    Case {
        name,
        sample: Sample {
            event: Event::Exit(0),
            stdout: if json { "[]".into() } else { String::new() },
            stderr: String::new(),
        },
        expected: Expected {
            status: StepStatus::Passed,
            count: Some(0),
            rule: None,
            severity: None,
        },
    }
}

fn examples(l: Locale) -> Vec<Case> {
    use StepStatus::*;
    let warning = r#"[{
  "file": "deploy.sh", "line": 7,
  "code": 2086, "rule": "2086",
  "level": "warning", "severity": "warning",
  "message": "Quote $file"
}]"#;
    [
        (
            l.t("Clean file", "Чистый файл"),
            Event::Exit(0),
            "[]",
            Passed,
        ),
        (
            l.t("Warning", "Предупреждение"),
            Event::Exit(1),
            warning,
            Findings,
        ),
        (
            l.t("Malformed JSON", "Повреждённый JSON"),
            Event::Exit(0),
            "[{",
            ParseFailed,
        ),
        (
            l.t("Empty output", "Пустой вывод"),
            Event::Exit(0),
            "",
            ParseFailed,
        ),
        (
            l.t("Command failure", "Сбой программы"),
            Event::Exit(2),
            "",
            Failed,
        ),
        (l.t("Timeout", "Тайм-аут"), Event::Timeout, "", TimedOut),
    ]
    .into_iter()
    .map(|(name, event, stdout, status)| {
        let finding = status == Findings;
        Case {
            name: name.into(),
            sample: Sample {
                event,
                stdout: stdout.into(),
                stderr: String::new(),
            },
            expected: Expected {
                status,
                count: Some(usize::from(finding)),
                rule: finding.then(|| "2086".into()),
                severity: finding.then(|| "warning".into()),
            },
        }
    })
    .collect()
}

impl Workspace {
    fn case_task<T: Send + 'static>(
        &mut self,
        w: &mut Window,
        c: &mut Cx,
        work: impl FnOnce() -> Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Cx) + 'static,
    ) {
        if self.pending || self.desk.busy || self.desk.confirm.is_some() {
            return;
        }
        self.desk.busy = true;
        self.error = None;
        c.spawn_in(w, async move |this, c| {
            let result = c.background_spawn(async move { work() }).await;
            this.update_in(c, |s, w, c| {
                s.desk.busy = false;
                if s.desk.page == Page::Tools {
                    match result {
                        Ok(v) => done(s, v, w, c),
                        Err(e) => s.error = Some(format!("{e:#}")),
                    }
                }
                c.notify()
            })
            .ok();
        })
        .detach();
        c.notify();
    }

    pub(super) fn open_tests(&mut self, capture: bool, w: &mut Window, c: &mut Cx) -> Result<()> {
        let id = self.read("tool-name", c);
        ensure!(
            cases::valid_id(&id),
            "{}",
            self.locale.t(
                "Enter a custom tool ID first.",
                "Сначала укажите ID своего инструмента."
            )
        );
        let tool: Tool = serde_json::from_value(self.definition(c)?)?;
        let preview = if capture {
            let p: Preview = serde_json::from_value(self.desk.data["output"].clone())?;
            Some(p.sample()?)
        } else {
            None
        };
        self.case_task(
            w,
            c,
            move || {
                let tests = cases::load(&engine::home()?, &id)?;
                let draft = if let Some(sample) = preview {
                    let expected = sample.observe(&id, &tool)?;
                    Some((sample, expected))
                } else {
                    None
                };
                Ok((Book::new(id, tool, tests), draft))
            },
            |s, (book, draft), w, c| {
                let next = book.tests.len() + 1;
                s.desk.book = Some(book);
                if let Some((sample, expected)) = draft {
                    let name = format!("{} {next}", s.locale.t("Sample", "Пример"));
                    s.edit_case(
                        None,
                        Case {
                            name,
                            sample,
                            expected,
                        },
                        true,
                        w,
                        c,
                    );
                }
            },
        );
        Ok(())
    }
    fn edit_case(
        &mut self,
        index: Option<usize>,
        case: Case,
        captured: bool,
        w: &mut Window,
        c: &mut Cx,
    ) {
        let Some(b) = self.desk.book.as_mut() else {
            return;
        };
        let expected = case.expected;
        let stderr = b.tool.stream == "stderr";
        b.editor = Some(Editor {
            index,
            json: false,
            stderr,
            timeout: case.sample.event == Event::Timeout,
            status: expected.status,
            severity: expected.severity.clone(),
            captured,
            dirty: false,
            checked: index
                .and_then(|i| b.results.get(i)?.clone())
                .map(|got| (expected.clone(), got)),
        });
        self.put("case-name", case.name, w, c);
        self.put(
            "case-exit",
            match case.sample.event {
                Event::Exit(n) => n.to_string(),
                Event::Timeout => "0".into(),
            },
            w,
            c,
        );
        self.area("case-stdout", case.sample.stdout, w, c);
        self.area("case-stderr", case.sample.stderr, w, c);
        self.case_fields(expected, w, c);
        self.focus.focus(w, c);
    }
    fn case_fields(&mut self, e: Expected, w: &mut Window, c: &mut Cx) {
        self.put(
            "case-count",
            e.count.map(|v| v.to_string()).unwrap_or_default(),
            w,
            c,
        );
        self.put("case-rule", e.rule.unwrap_or_default(), w, c);
        if let Some(edit) = self.editor_mut() {
            edit.status = e.status;
            edit.severity = e.severity;
        }
    }
    fn editor_mut(&mut self) -> Option<&mut Editor> {
        self.desk.book.as_mut()?.editor.as_mut()
    }
    pub(super) fn case_changed(&mut self, c: &mut Cx) {
        if let Some(e) = self.editor_mut() {
            e.changed();
            c.notify()
        }
    }
    fn expected(&self, e: &Editor, c: &App) -> Result<Expected> {
        let l = self.locale;
        let expected =
            if e.json {
                serde_json::from_str(&self.read("case-json", c)).with_context(|| {
                    l.t(
                        "Invalid expected JSON",
                        "Проверьте JSON ожидаемого результата",
                    )
                })?
            } else {
                let count = self.read("case-count", c);
                let rule = self.read("case-rule", c);
                let has = matches!(e.status, StepStatus::Findings | StepStatus::Partial);
                Expected {
                    status: e.status,
                    count: if count.trim().is_empty() {
                        None
                    } else {
                        Some(count.trim().parse().context(
                            l.t("Enter a nonnegative count", "Введите целое число от нуля"),
                        )?)
                    },
                    rule: (has && !rule.trim().is_empty()).then(|| rule.trim().to_owned()),
                    severity: if has { e.severity.clone() } else { None },
                }
            };
        expected.validate().context(l.t(
            "Check the expected status, count and first finding",
            "Проверьте статус, количество и первое замечание",
        ))?;
        Ok(expected)
    }
    fn toggle_json(&mut self, json: bool, w: &mut Window, c: &mut Cx) -> Result<()> {
        let Some(e) = self.desk.book.as_ref().and_then(|b| b.editor.as_ref()) else {
            return Ok(());
        };
        if e.json == json {
            return Ok(());
        }
        let expected = self.expected(e, c)?;
        if json {
            self.area("case-json", serde_json::to_string_pretty(&expected)?, w, c)
        } else {
            self.case_fields(expected, w, c)
        }
        if let Some(e) = self.editor_mut() {
            e.json = json
        }
        Ok(())
    }
    fn read_case(&self, e: &Editor, c: &App) -> Result<Case> {
        let l = self.locale;
        let event = if e.timeout {
            Event::Timeout
        } else {
            Event::Exit(self.read("case-exit", c).trim().parse().context(l.t(
                "Exit code must be 0–255",
                "Код выхода должен быть от 0 до 255",
            ))?)
        };
        let case = Case {
            name: self.read("case-name", c).trim().to_owned(),
            sample: Sample {
                event,
                stdout: self.read("case-stdout", c),
                stderr: self.read("case-stderr", c),
            },
            expected: self.expected(e, c)?,
        };
        case.validate().context(l.t(
            "Check the test name and sample size",
            "Проверьте название теста и размер примера",
        ))?;
        Ok(case)
    }
    fn check_draft(&mut self, save: bool, w: &mut Window, c: &mut Cx) -> Result<()> {
        let Some(b) = self.desk.book.as_ref() else {
            return Ok(());
        };
        let Some(e) = b.editor.as_ref() else {
            return Ok(());
        };
        let case = self.read_case(e, c)?;
        if save {
            ensure!(
                !b.tests
                    .iter()
                    .enumerate()
                    .any(|(i, t)| Some(i) != e.index && t.name == case.name),
                "{}",
                self.locale.t(
                    "This test name is in use",
                    "Тест с таким названием уже есть"
                )
            );
            let mut next = b.tests.as_ref().clone();
            let i = e.index.unwrap_or(next.len());
            if i == next.len() {
                next.push(case)
            } else {
                next[i] = case
            }
            self.replace_cases(next, i, w, c);
        } else {
            let (id, tool) = (b.id.clone(), b.tool.clone());
            self.case_task(
                w,
                c,
                move || Ok((case.expected, case.sample.observe(&id, &tool)?)),
                |s, result, _, _| {
                    if let Some(e) = s.editor_mut() {
                        e.checked = Some(result)
                    }
                },
            );
        }
        Ok(())
    }
    fn replace_cases(&mut self, tests: Vec<Case>, selected: usize, w: &mut Window, c: &mut Cx) {
        let Some(b) = self.desk.book.as_ref() else {
            return;
        };
        let (id, tool, old) = (b.id.clone(), b.tool.clone(), b.tests.clone());
        self.case_task(
            w,
            c,
            move || {
                let results = tests
                    .iter()
                    .map(|t| t.sample.observe(&id, &tool).map(Some))
                    .collect::<Result<Vec<_>>>()?;
                cases::save(&engine::home()?, &id, &old, &tests)?;
                Ok((tests, results))
            },
            move |s, (tests, results), w, c| {
                if let Some(b) = s.desk.book.as_mut() {
                    b.selected = selected.min(tests.len().saturating_sub(1));
                    b.tests = Arc::new(tests);
                    b.results = results;
                    b.editor = None;
                }
                s.clear_case_inputs();
                s.desk.notice = s
                    .locale
                    .t("Tests saved locally", "Тесты сохранены локально")
                    .into();
                s.focus.focus(w, c);
            },
        );
    }
    fn run_cases(&mut self, all: bool, w: &mut Window, c: &mut Cx) {
        let Some(b) = self.desk.book.as_ref() else {
            return;
        };
        let (id, tool, tests, selected) =
            (b.id.clone(), b.tool.clone(), b.tests.clone(), b.selected);
        self.case_task(
            w,
            c,
            move || {
                tests
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| all || *i == selected)
                    .map(|(i, t)| Ok((i, t.sample.observe(&id, &tool)?)))
                    .collect::<Result<Vec<_>>>()
            },
            |s, results, _, _| {
                if let Some(b) = s.desk.book.as_mut() {
                    for (i, actual) in results {
                        b.results[i] = Some(actual)
                    }
                }
                s.desk.notice = s.locale.t("Tests complete", "Проверка завершена").into();
            },
        );
    }
    pub(super) fn test_shortcut(&mut self, w: &mut Window, c: &mut Cx) {
        if self.pending || self.desk.busy || self.desk.confirm.is_some() {
            return;
        }
        if self.editor_mut().is_some() {
            if let Err(e) = self.check_draft(false, w, c) {
                self.error = Some(format!("{e:#}"))
            }
        } else {
            self.run_cases(true, w, c)
        }
        c.notify();
    }
    pub(super) fn confirm_case_discard(
        &mut self,
        c: &mut Cx,
        done: impl FnOnce(&mut Self, &mut Window, &mut Cx) + 'static,
    ) {
        self.desk.confirm = Some((
            Confirmation::DiscardTest,
            Box::new(move |s, w, c| {
                if let Some(e) = s.editor_mut() {
                    e.dirty = false;
                }
                done(s, w, c);
            }),
        ));
        c.notify();
    }

    pub(super) fn back_tests(&mut self, w: &mut Window, c: &mut Cx) {
        if let Some(e) = self.editor_mut() {
            if e.dirty {
                self.confirm_case_discard(c, Self::back_tests);
                return;
            }
            if let Some(b) = self.desk.book.as_mut() {
                b.editor = None
            }
        } else {
            self.desk.book = None
        }
        self.finish_test_navigation(w, c);
    }
    pub(super) fn finish_test_navigation(&mut self, w: &mut Window, c: &mut Cx) {
        self.clear_case_inputs();
        self.error = None;
        self.desk.notice.clear();
        self.focus.focus(w, c);
        c.notify()
    }
}

#[cfg(test)]
mod tests {
    use super::{Book, Page, Tool, Value, Workspace, clean, json};
    use gpui_kit::{AppContext, TestAppContext, WindowOptions};

    #[gpui_kit::test]
    async fn invalid_json_stays_editable_and_valid_expectations_survive_switching(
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
        cx.update_window(handle, |_, w, c| {
            workspace.update(c, |s, c| {
                s.desk.settings = json!(burnish::settings::Settings::default());
                s.go(Page::Tools, w, c);
                s.desk.book = Some(Book::new("example".into(), Tool::default(), vec![]));
                s.edit_case(None, clean("Example".into(), true), false, w, c);
                s.toggle_json(true, w, c).unwrap();
                s.area("case-json", "{", w, c);
                s.case_changed(c);
                assert!(s.toggle_json(false, w, c).is_err());
                assert!(s.check_draft(true, w, c).is_err());
                assert_eq!(s.read("case-json", c), "{");
                assert!(s.editor_mut().unwrap().json);
                let valid = json!({"status":"findings","severity":"custom","rule":"R12","count":2});
                s.area("case-json", valid.to_string(), w, c);
                s.toggle_json(false, w, c).unwrap();
                assert_eq!(s.read("case-count", c), "2");
                assert_eq!(s.read("case-rule", c), "R12");
                s.toggle_json(true, w, c).unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(&s.read("case-json", c)).unwrap(),
                    valid
                );
                s.go(Page::Check, w, c);
                assert!(s.desk.page == Page::Tools);
                assert!(s.desk.confirm.is_some());
                assert_eq!(s.read("case-stdout", c), "[]");
                let (_, discard) = s.desk.confirm.take().unwrap();
                discard(s, w, c);
                assert!(s.desk.page == Page::Check);
                assert!(s.desk.book.is_none());
                assert!(s.read("case-stdout", c).is_empty());
            })
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn changing_project_or_quitting_waits_for_the_test_draft(cx: &mut TestAppContext) {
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
                s.desk.settings = json!(burnish::settings::Settings::default());
                s.go(Page::Tools, w, c);
                s.desk.book = Some(Book::new("demo".into(), Tool::default(), vec![]));
                s.edit_case(None, clean("Unsaved".into(), true), false, w, c);
                s.case_changed(c);
                s.desk.meta = json!({"id":17});
                s.choose(project.path().into(), w, c);
                assert!(s.desk.confirm.take().is_some());
                assert!(s.project.is_none());
                assert_eq!(s.desk.meta["id"], 17);
                assert!(!s.can_close(c));
                assert!(!s.can_close(c));
                assert!(s.desk.confirm.take().is_some());
                assert_eq!(s.read("case-name", c), "Unsaved");
                s.choose(project.path().into(), w, c);
                let (_, discard) = s.desk.confirm.take().unwrap();
                discard(s, w, c);
                assert_eq!(s.project, Some(project.path().canonicalize().unwrap()));
                assert_eq!(s.desk.page, Page::Check);
                assert!(s.desk.book.is_none());
            })
        })
        .unwrap();
    }
    #[gpui_kit::test]
    async fn returning_via_the_editor_tab_keeps_the_tool_draft(cx: &mut TestAppContext) {
        crate::with_test_workspace(cx, |workspace, w, c| {
            use gpui_kit::test::TestWindowExt;
            workspace.update(c, |s, c| {
                s.go(Page::Tools, w, c);
                s.put("tool-name", "draft", w, c);
                s.area("sample", "my output", w, c);
                s.desk.book = Some(Book::new("draft".into(), Tool::default(), vec![]));
            });
            w.render_frame(c);
            w.click("tools-editor", c);
            let s = workspace.read(c);
            assert!(s.desk.book.is_none());
            assert_eq!(s.read("tool-name", c), "draft");
            assert_eq!(s.read("sample", c), "my output");
        })
        .await;
    }
    #[gpui_kit::test]
    async fn discard_buttons_name_their_outcome_and_keep_the_draft_until_confirmed(
        cx: &mut TestAppContext,
    ) {
        use gpui_kit::test::TestWindowExt;
        crate::with_test_workspace(cx, |workspace, w, c| {
            for l in crate::Locale::OPTIONS {
                workspace.update(c, |s, c| {
                    s.locale = l;
                    s.go(Page::Tools, w, c);
                    s.desk.book = Some(Book::new("example".into(), Tool::default(), vec![]));
                    s.edit_case(None, clean("Draft".into(), true), false, w, c);
                    s.case_changed(c);
                    s.go(Page::Check, w, c);
                });
                w.render_frame(c);
                assert_eq!(
                    w.find("abort").label(),
                    Some(l.t("Keep editing", "Продолжить правку"))
                );
                assert_eq!(
                    w.find("confirm").label(),
                    Some(l.t("Discard changes", "Сбросить изменения"))
                );
                w.click("abort", c);
                let s = workspace.read(c);
                assert!(s.desk.book.as_ref().unwrap().dirty());
                assert_eq!(s.read("case-name", c), "Draft");
                workspace.update(c, |s, c| s.go(Page::Check, w, c));
                w.render_frame(c);
                w.click("confirm", c);
                assert!(workspace.read(c).desk.book.is_none());
                workspace.update(c, |s, _| s.ask("Continue?", |_, _, _| {}));
                w.render_frame(c);
                assert_eq!(w.find("abort").label(), Some(l.t("Cancel", "Отмена")));
                assert_eq!(
                    w.find("confirm").label(),
                    Some(l.t("Confirm", "Подтвердить"))
                );
                w.click("abort", c);
            }
        })
        .await;
    }
}
