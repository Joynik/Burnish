use super::*;
use crate::report_bar::tool_name;
use gpui_kit::component::{Icon, IconName as I};

impl Workspace {
    // Entering a page or changing the project/level drops the pending task.
    // A preview never takes the busy lock or runs Doctor.
    pub(super) fn prepare_home(&mut self, c: &mut Cx) {
        if !self.desk.persistent
            || self.desk.page != Page::Check
            || self.desk.busy
            || self.pending
            || self.project.is_none()
            || !self.desk.data.is_null()
            || self.table.read(c).delegate().run.is_some()
        {
            return;
        }
        self.desk.data = json!({"loading":true});
        let req = self.request(c);
        self.desk.watch = Some(c.spawn(async move |owner, c| {
            let data = c
                .background_spawn(async move {
                    let mut data = json!({});
                    match req.and_then(|r| dispatch("explain", r)) {
                        Ok(plan) => data["plan"] = plan,
                        Err(err) => data["plan_error"] = json!(format!("{err:#}")),
                    }
                    match dispatch("latest_runs", Value::Null) {
                        Ok(v) => data["recent"] = v,
                        Err(err) => data["history_error"] = json!(format!("{err:#}")),
                    }
                    data
                })
                .await;
            owner
                .update(c, |s, c| {
                    if s.desk.page == Page::Check && s.desk.data["loading"] == true {
                        s.desk.data = data;
                        c.notify();
                    }
                })
                .ok();
        }));
    }

    pub(super) fn home(&self, c: &Cx) -> impl IntoElement {
        let l = self.locale;
        let path = self.path();
        let data = &self.desk.data;
        let steps = rows(&data["plan"]);
        let recent = rows(&data["recent"]);
        let mut options = recent
            .iter()
            .map(|g| string(&g["project"]))
            .filter(|p| p != &path && !self.desk.settings["projects"][p].is_null())
            .take(8)
            .map(|p| (Some(p.clone()), p, false))
            .collect::<Vec<_>>();
        options.push((None, l.t("All projects…", "Все проекты…").into(), false));
        let top = h_flex()
            .gap_2()
            .child(Icon::new(I::FolderOpen).text_color(c.theme().primary))
            .child(div().flex_1().min_w_0().truncate().child(path.clone()))
            .child(choice_menu(
                Button::new("recent")
                    .small()
                    .outline()
                    .label(l.t("Recent", "Недавние"))
                    .icon(I::ChevronDown),
                options,
                c,
                |s, v, w, c| match v {
                    Some(p) => s.choose(p.into(), w, c),
                    None => s.go(Page::Projects, w, c),
                },
            ));
        let scope = self.scope_summary(c);
        let mut plan = v_flex()
            .border_1()
            .border_color(c.theme().border)
            .rounded_lg()
            .overflow_hidden()
            .child(
                h_flex()
                    .gap_3()
                    .px_4()
                    .py_2()
                    .bg(c.theme().sidebar)
                    .child(
                        div()
                            .text_base()
                            .child(l.t("Execution plan", "План проверки")),
                    )
                    .when(!steps.is_empty(), |v| {
                        v.child(
                            hint(steps.len().to_string(), c)
                                .px_2()
                                .rounded_md()
                                .bg(c.theme().background),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        hint(
                            if scope.is_empty() {
                                l.t("Entire project", "Весь проект").to_owned()
                            } else {
                                scope
                            },
                            c,
                        )
                        .min_w_0()
                        .truncate(),
                    )
                    .child(
                        act(
                            "home-files",
                            if self.git_scope() {
                                l.t("Preview files", "Список файлов")
                            } else {
                                l.t("Choose files…", "Выбрать файлы…")
                            },
                            c,
                            |s, w, c| {
                                if !s.git_scope() {
                                    s.desk.options["scope"] = "files".into();
                                    s.go(Page::Scope, w, c)
                                } else {
                                    s.preview("git_files", w, c)
                                }
                            },
                        )
                        .ghost()
                        .icon(I::FileText),
                    ),
            );
        if steps.is_empty() {
            plan = plan.child(
                hint(
                    data["plan_error"]
                        .as_str()
                        .unwrap_or_else(|| {
                            if data["loading"] == true {
                                l.t("Preparing plan…", "Готовим план…")
                            } else {
                                l.t("No tools selected", "Нет выбранных инструментов")
                            }
                        })
                        .to_owned(),
                    c,
                )
                .p_4(),
            );
        }
        for (i, step) in steps.iter().enumerate() {
            let tool = tool_name(step["tool"].as_str().unwrap_or_default()).to_owned();
            let label = format!(
                "{} · {} · {}",
                tool,
                string(&step["preset"]),
                string(&step["profile"])
            );
            plan = plan.child(
                div().border_t_1().border_color(c.theme().border).child(
                    Button::new(SharedString::from(format!("home-step-{i}")))
                        .ghost()
                        .small()
                        .w_full()
                        .h_11()
                        .px_4()
                        .accessibility_label(label.clone())
                        .tooltip(label)
                        .child(
                            h_flex()
                                .w_full()
                                .gap_3()
                                .child(
                                    hint((i + 1).to_string(), c)
                                        .px_2()
                                        .rounded_md()
                                        .bg(c.theme().sidebar),
                                )
                                .child(div().max_w_48().truncate().child(tool))
                                .child(
                                    hint(string(&step["preset"]), c)
                                        .truncate()
                                        .flex_1()
                                        .min_w_0(),
                                )
                                .child(hint(string(&step["profile"]), c).truncate().max_w_48())
                                .child(
                                    Icon::new(I::ChevronRight)
                                        .small()
                                        .text_color(c.theme().muted_foreground),
                                ),
                        )
                        .disabled(self.desk.busy || self.desk.confirm.is_some())
                        .on_click(c.listener(move |s, _, w, c| {
                            let plan = s.desk.data["plan"].take();
                            s.go(Page::Plan, w, c);
                            s.desk.data = json!({"op":"explain","value":plan,"expanded":i});
                        })),
                ),
            );
        }
        let mut body = stack().p_5().child(top).child(plan);
        if let Some(last) = recent
            .iter()
            .find(|g| g["project"] == path)
            .and_then(|g| rows(&g["runs"]).first())
        {
            body = body
                .child(hint(l.t("Last check", "Последняя проверка"), c))
                .child(self.history_row(last, c));
        } else if let Some(error) = data["history_error"].as_str() {
            body = body.child(hint(error.to_owned(), c));
        }
        body = body.child(
            h_flex()
                .gap_2()
                .child(
                    act("doctor", "Doctor", c, |s, w, c| {
                        s.preview("plan_doctor", w, c)
                    })
                    .ghost(),
                )
                .child(div().flex_1())
                .child(nav("home-history", l.t("History", "История"), Page::History, c).ghost()),
        );
        div()
            .flex_1()
            .min_h_0()
            .child(body)
            .overflow_y_scrollbar()
            .id("home")
    }
}
