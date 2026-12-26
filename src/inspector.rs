use super::*;
use gpui_kit::component::{Icon, IconName as I};

// Columns are one-based character positions; StyledText requires byte ranges.
// There is no end column in a Finding. Extend only across an identifier.
fn token(line: &str, column: u64) -> Option<std::ops::Range<usize>> {
    let offset = usize::try_from(column.checked_sub(1)?).ok()?;
    let (start, first) = line.char_indices().nth(offset)?;
    if first.is_whitespace() {
        return None;
    }
    let mut end = start + first.len_utf8();
    let word = |ch: char| ch.is_alphanumeric() || ch == '_';
    if word(first) {
        for ch in line[end..].chars().take_while(|ch| word(*ch)) {
            end += ch.len_utf8();
        }
    }
    Some(start..end)
}

impl Workspace {
    fn disclosure(&self, key: &'static str, label: &'static str, detail: String, c: &Cx) -> Button {
        let open = self.desk.data[key] == true;
        Button::new(key)
            .small()
            .ghost()
            .h_9()
            .w_full()
            .accessibility_label(label)
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        Icon::new(if open {
                            I::ChevronDown
                        } else {
                            I::ChevronRight
                        })
                        .small(),
                    )
                    .child(label)
                    .child(div().flex_1())
                    .child(hint(detail, c).min_w_0().truncate().text_xs()),
            )
            .on_click(c.listener(move |s, _, _, c| {
                s.desk.data[key] = json!(!open);
                c.notify()
            }))
    }

    pub(super) fn inspector(&self, below: bool, cx: &Context<Self>) -> impl IntoElement {
        let l = self.locale;
        let mut body = v_flex()
            .p_3()
            .gap_2()
            .min_w_0()
            .when(below, |v| v.py_2().gap_1());
        if let Some((id, number, f)) = self.selected(cx) {
            let table = self.table.read(cx);
            let row = table.selected_row().unwrap_or_default();
            let count = table.delegate().count();
            let (severity, color) = match f.severity.as_str() {
                "error" => (I::CircleAlert, cx.theme().danger),
                "warning" => (I::TriangleAlert, cx.theme().warning),
                _ => (I::Info, cx.theme().info),
            };
            let arrow = |id: &'static str, label: &'static str, icon: I, target: Option<usize>| {
                Button::new(id)
                    .ghost()
                    .small()
                    .size_7()
                    .icon(icon)
                    .accessibility_label(label)
                    .tooltip(label)
                    .disabled(target.is_none() || self.desk.confirm.is_some() || self.desk.busy)
                    .on_click(cx.listener(move |s, _, w, c| {
                        if let Some(i) = target {
                            s.choose_finding(i, w, c);
                            if s.desk.grid {
                                s.table.update(c, |t, c| t.scroll_to_row(i, c));
                            }
                        }
                    }))
            };
            let copy = if self.copied {
                l.t("Copied", "Скопировано")
            } else {
                l.t("Copy", "Копировать")
            };
            body = body
                .child(
                    h_flex()
                        .gap_1()
                        .pb_2()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .child(Icon::new(severity).small().text_color(color))
                        .child(code(f.code.clone(), cx).min_w_0().truncate())
                        .child(
                            hint(crate::report_bar::tool_name(&f.tool).to_owned(), cx)
                                .text_xs()
                                .px_1()
                                .bg(cx.theme().background)
                                .rounded_md()
                                .truncate()
                                .min_w_0(),
                        )
                        .child(div().flex_1())
                        .child(
                            hint(format!("{} / {}", row + 1, count), cx)
                                .text_xs()
                                .flex_shrink_0(),
                        )
                        .child(arrow(
                            "previous-finding",
                            l.t("Previous finding", "Предыдущее замечание"),
                            I::ChevronUp,
                            row.checked_sub(1),
                        ))
                        .child(arrow(
                            "next-finding",
                            l.t("Next finding", "Следующее замечание"),
                            I::ChevronDown,
                            (row + 1 < count).then_some(row + 1),
                        ))
                        .child(
                            Button::new("copy")
                                .small()
                                .ghost()
                                .size_7()
                                .icon(if self.copied { I::Check } else { I::Copy })
                                .accessibility_label(copy)
                                .tooltip(format!("{} · {}", copy, f.code))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some((_, _, f)) = this.selected(cx) {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            f.compact(),
                                        ));
                                        this.copied = true;
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .child(f.message.clone()),
                );
            let path = || {
                // Shrink the directory first. A file wider than the whole inspector
                // may also shorten, but the line and column stay visible.
                let (folder, name) = f.file.split_at(f.file.rfind('/').unwrap_or(0));
                let position = format!(":{}:{}", f.line, f.column);
                let full = format!("{}{position}", f.file);
                let segment = |text: &str| {
                    div()
                        .min_w_0()
                        .truncate()
                        .text_ellipsis_middle()
                        .child(text.to_owned())
                };
                h_flex()
                    .id("finding-location")
                    .test_support()
                    .role(Role::Label)
                    .min_w_0()
                    .text_xs()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().muted_foreground)
                    .aria_label(full.clone())
                    .tooltip(move |w, c| {
                        gpui_kit::component::tooltip::Tooltip::new(full.clone()).build(w, c)
                    })
                    .when(!folder.is_empty(), |row| row.child(segment(folder)))
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .max_w_full()
                            .child(segment(name))
                            .child(
                                div()
                                    .id("finding-coordinates")
                                    .test_support()
                                    .flex_shrink_0()
                                    .child(position),
                            ),
                    )
            };
            let compact_actions =
                below && matches!(&self.detail, Some(Ok(d)) if d["context"].is_array());
            if !compact_actions {
                body = body.child(path());
            }
            match &self.detail {
                None => body = body.child(gpui_kit::component::spinner::Spinner::new()),
                Some(Err(e)) => body = body.child(e.clone()),
                Some(Ok(detail)) => {
                    if let Some(lines) = detail["context"].as_array() {
                        let mut code = v_flex()
                            .py_2()
                            .bg(cx.theme().background)
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs();
                        for line in lines {
                            let current = line[0].as_u64() == Some(f.line);
                            let text = line[1].as_str().unwrap_or_default();
                            let mark = if current { token(text, f.column) } else { None };
                            let rich = StyledText::new(text.to_owned()).with_highlights(mark.map(
                                |range| {
                                    (
                                        range,
                                        HighlightStyle {
                                            underline: Some(UnderlineStyle {
                                                thickness: px(1.),
                                                color: Some(color),
                                                wavy: true,
                                            }),
                                            ..Default::default()
                                        },
                                    )
                                },
                            ));
                            code = code.child(
                                h_flex()
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .when(current, |r| r.bg(cx.theme().accent))
                                    .child(div().text_color(cx.theme().muted_foreground).child(
                                        format!(
                                            "{}{:>3}",
                                            if current { "›" } else { " " },
                                            line[0]
                                        ),
                                    ))
                                    .child(div().flex_1().min_w_0().child(rich)),
                            );
                        }
                        let preferred = string(&self.desk.editor["name"]);
                        let items = [
                            ("code", "VS Code"),
                            ("zed", "Zed"),
                            ("cursor", "Cursor"),
                            ("idea", "IntelliJ IDEA"),
                            ("custom", l.t("Custom…", "Своя команда…")),
                        ]
                        .into_iter()
                        .map(|(k, v)| (k, v.into(), k == preferred))
                        .collect();
                        let actions = line()
                            .when(below, |r| r.child(path().flex_1()))
                            .child(choice_menu(
                                Button::new("editor")
                                    .small()
                                    .outline()
                                    .label(l.t("Open in editor", "В редакторе"))
                                    .icon(I::ChevronDown),
                                items,
                                cx,
                                move |s, name, w, c| {
                                    if name == "custom" {
                                        s.go(Page::Editor, w, c)
                                    } else {
                                        s.open_editor(id, number, name, c)
                                    }
                                },
                            ))
                            .when(!below, |r| r.child(div().flex_1()))
                            .child(self.exclude_buttons(cx));
                        let code = code.rounded_lg();
                        body = if below {
                            body.child(actions).child(code)
                        } else {
                            body.child(code).child(actions)
                        };
                    } else {
                        body =
                            body.child(div().text_color(cx.theme().muted_foreground).child(l.t(
                                "Source changed or unavailable.",
                                "Файл изменён или недоступен.",
                            )));
                        body = body.child(self.exclude_buttons(cx));
                    }
                    let description = detail["rule"]["description"].as_str().filter(|text| {
                        !text.contains('{') && *text != f.message && !text.is_empty()
                    });
                    let example = detail["example"].as_str();
                    if description.is_some() || example.is_some() {
                        body = body.child(self.disclosure(
                            "rule-detail",
                            l.t("Rule", "Правило"),
                            f.code.clone(),
                            cx,
                        ));
                        if self.desk.data["rule-detail"] == true {
                            for text in description.into_iter().chain(example) {
                                body = body.child(text.to_owned());
                            }
                        }
                    }
                    body = body.child(self.disclosure(
                        "source-detail",
                        l.t("Sources", "Источники"),
                        string(&detail["preset"]),
                        cx,
                    ));
                    if self.desk.data["source-detail"] == true {
                        let mut sources = stack()
                            .gap_1()
                            .pt_3()
                            .border_t_1()
                            .border_color(cx.theme().border);
                        for (label, key) in [
                            (l.t("Profile", "Профиль"), "profile"),
                            (l.t("Preset", "Пресет"), "preset"),
                            (l.t("Version", "Версия"), "version"),
                            (l.t("Profile source", "Источник профиля"), "profile_source"),
                            (l.t("Definition", "Определение"), "definition_source"),
                            (l.t("Severity", "Важность"), "severity_source"),
                        ] {
                            let value = if key.ends_with("_source") {
                                l.label(&string(&detail[key]))
                            } else {
                                string(&detail[key])
                            };
                            if !value.is_empty() {
                                sources = sources.child(
                                    line()
                                        .child(hint(label, cx).text_xs())
                                        .child(div().flex_1())
                                        .child(code(value, cx)),
                                )
                            }
                        }
                        for selector in rows(&detail["selectors"]) {
                            sources = sources.child(code(
                                format!("{}   ←   {}", string(&selector[0]), join(&selector[1])),
                                cx,
                            ))
                        }
                        if let Some(url) = detail["rule"]["url"].as_str() {
                            sources = sources.child(hint(url.to_owned(), cx).text_xs())
                        }
                        body = body.child(sources);
                    }
                }
            }
        } else {
            body = body.child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(l.t("Check summary", "Сводка проверки")),
            );
        }
        if let Some(run) = &self.table.read(cx).delegate().run {
            if !run.warning.is_empty() {
                body = body.child(l.warning(&run.warning));
            }
            for step in &run.steps {
                if !step.status.complete()
                    || !step.output.trim().is_empty()
                    || self.selected(cx).is_none()
                {
                    body = body.child(
                        div()
                            .pt_3()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{}  ·  {}", step.tool, l.status(step.status))),
                    );
                    if !step.output.trim().is_empty() {
                        body = body.child(
                            div()
                                .text_xs()
                                .font_family(cx.theme().mono_font_family.clone())
                                .child(step.output.trim().to_owned()),
                        );
                    }
                }
            }
        }
        div()
            .size_full()
            .bg(cx.theme().sidebar)
            .rounded_xl()
            .child(body)
            .overflow_y_scrollbar()
            .id("inspector")
    }
}

#[cfg(test)]
mod tests {
    use super::token;
    #[test]
    fn manual_inspector_position_only_affects_the_current_width_class() {
        let mut desk = crate::desk::Desk::new();
        assert!(desk.inspector_below(true));
        assert!(!desk.inspector_below(false));
        desk.inspector_override[1] = Some(false);
        desk.inspector_override[0] = Some(true);
        assert!(!desk.inspector_below(true));
        assert!(desk.inspector_below(false));
    }
    #[test]
    fn source_token_uses_character_columns_and_preserves_unicode() {
        let line = "    имя = delivery_fee + 3";
        assert_eq!(&line[token(line, 5).unwrap()], "имя");
        assert_eq!(&line[token(line, 11).unwrap()], "delivery_fee");
        assert_eq!(&line[token(line, 24).unwrap()], "+");
        for col in [0, 1, 27, u64::MAX] {
            assert_eq!(token(line, col), None)
        }
    }
    #[gpui_kit::test]
    async fn long_locations_keep_coordinates_inside_both_inspectors(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use burnish::outcome::{Change, Severity};
        use gpui_kit::test::TestWindowExt;
        crate::with_test_workspace(cx, |workspace, w, c| {
            let file = format!("{}проверка.py", "folder/".repeat(35));
            workspace.update(c, |s, c| {
                s.desk.grid = false;
                let result = crate::Results {
                    id: 1,
                    elapsed: 0,
                    warning: String::new(),
                    steps: vec![],
                    findings: vec![burnish::diagnostics::Finding {
                        file: file.clone(),
                        line: 42,
                        column: 7,
                        code: "F821".into(),
                        tool: "ruff".into(),
                        message: "Undefined name".into(),
                        severity: Severity::Error,
                        fingerprint: None,
                        excluded: false,
                        change: Change::Unknown,
                    }],
                };
                s.filter(|d| d.run = Some(result.into()), c);
                s.detail = Some(Ok(serde_json::json!({"context":[]})));
            });
            for below in [false, true] {
                workspace.update(c, |s, c| {
                    s.desk.inspector_override = [Some(below); 2];
                    c.notify();
                });
                w.render_frame(c);
                let path = w.find("finding-location");
                let coordinates = w.find("finding-coordinates");
                assert_eq!(path.label(), Some(format!("{file}:42:7").as_str()));
                assert!(coordinates.visible());
                assert!(coordinates.bounds().right() <= path.bounds().right() + gpui_kit::px(1.));
            }
        })
        .await;
    }
}
