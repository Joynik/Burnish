use super::*;
use crate::{preferences::local_time, report_bar::tool_name};
use gpui_kit::component::{Icon, IconName as I};

struct ProjectRow<'a> {
    path: &'a str,
    languages: String,
    tools: String,
    run: &'a Value,
}

fn matching<'a>(
    projects: &'a Value,
    recent: &'a Value,
    query: &str,
    ascending: bool,
) -> Vec<ProjectRow<'a>> {
    let newest: std::collections::HashMap<_, _> = rows(recent)
        .iter()
        .filter_map(|g| Some((g["project"].as_str()?, rows(&g["runs"]).first()?)))
        .collect();
    let query = query.trim().to_lowercase();
    let mut entries = Vec::new();
    for (path, project) in projects.as_object().into_iter().flatten() {
        let run = newest.get(path.as_str()).copied().unwrap_or(&Value::Null);
        let languages = join(&project["languages"]);
        let tools = rows(&run["tools"])
            .iter()
            .filter_map(Value::as_str)
            .map(tool_name)
            .collect::<Vec<_>>()
            .join(", ");
        if [path, &languages, &tools]
            .iter()
            .any(|s| s.to_lowercase().contains(&query))
        {
            entries.push(ProjectRow {
                path,
                languages,
                tools,
                run,
            });
        }
    }
    entries.sort_by_key(|entry| {
        let id = entry.run["id"].as_i64();
        (id.is_none(), id.map(|id| if ascending { id } else { -id }))
    });
    entries
}

impl Workspace {
    pub(super) fn localize_project_search(&self, w: &mut Window, c: &mut Cx) {
        if let Some(input) = self.desk.inputs.get("project-search") {
            input.update(c, |input, c| {
                input.set_placeholder(self.locale.t("Find project…", "Найти проект…"), w, c)
            });
        }
    }
    pub(super) fn prepare_projects(&mut self, w: &mut Window, c: &mut Cx) {
        if !self.desk.inputs.contains_key("project-search") {
            self.put("project-search", "", w, c);
            self.localize_project_search(w, c);
            let input = &self.desk.inputs["project-search"];
            self.desk.watchers.insert(
                "project-search".into(),
                c.subscribe(input, |_, _, e, c| {
                    if matches!(e, TextInputEvent::Change) {
                        c.notify()
                    }
                }),
            );
        }
        if self.desk.persistent {
            self.call("latest_runs", Value::Null, w, c, |s, v, _, _| {
                s.desk.data["recent"] = v
            })
        }
    }
    fn forget_project(&mut self, path: String, w: &mut Window, c: &mut Cx) {
        self.danger(
            self.locale.t("Forget project?", "Забыть проект?"),
            format!(
                "{}  {path}?",
                self.locale.t(
                    "Remove from list and forget overrides for",
                    "Убрать из списка и удалить настройки"
                )
            ),
            self.locale.t("Forget project", "Забыть проект"),
            w,
            c,
            move |s, w, c| {
                let mut next = s.desk.settings.clone();
                crate::projects::remove(&mut next["projects"], &path);
                s.call("save", next, w, c, move |s, v, w, c| {
                    s.desk.settings = v;
                    if s.desk.target.as_deref() == Some(std::path::Path::new(&path)) {
                        s.desk.target = None;
                    }
                    if s.path() == path {
                        s.project = None;
                        s.reset(w, c);
                        s.init_options(w, c)
                    }
                })
            },
        )
    }
    pub(super) fn projects(&self, c: &Cx) -> Div {
        use gpui_kit::component::input::Input;
        let l = self.locale;
        let project_map = &self.desk.settings["projects"];
        let ascending = self.desk.data["ascending"] == true;
        let entries = matching(
            project_map,
            &self.desk.data["recent"],
            &self.read("project-search", c),
            ascending,
        );
        let count = entries.len();
        let path = self.path();
        let header = h_flex()
            .gap_3()
            .child(hint(
                format!("{}   {}", l.t("Projects", "Проекты"), count),
                c,
            ))
            .child(div().flex_1())
            .child(
                div().w_56().child(
                    Input::new(&self.desk.inputs["project-search"])
                        .small()
                        .id("project-search")
                        .aria_label(l.t("Find project", "Найти проект"))
                        .prefix(Icon::new(I::Search).small())
                        .cleanable(true),
                ),
            )
            .child(
                act(
                    "add-project",
                    l.t("Add project", "Добавить проект"),
                    c,
                    |s, w, c| s.pick(&PickProject, w, c),
                )
                .icon(I::Plus),
            );
        let sort = l.t("Last check", "Проверка");
        let mut table = v_flex()
            .rounded_lg()
            .border_1()
            .border_color(c.theme().border)
            .overflow_hidden()
            .child(
                h_flex()
                    .h_10()
                    .px_3()
                    .gap_3()
                    .bg(c.theme().sidebar)
                    .child(hint(l.t("Folder", "Папка"), c).flex_1())
                    .child(hint(l.t("Languages", "Языки"), c).w(px(112.)))
                    .child(hint(l.t("Last tools", "Инструменты"), c).w_32())
                    .child(
                        div().w(px(176.)).child(
                            act("project-sort", sort, c, move |s, _, _| {
                                s.desk.data["ascending"] = json!(!ascending)
                            })
                            .ghost()
                            .icon(if ascending {
                                I::ChevronUp
                            } else {
                                I::ChevronDown
                            }),
                        ),
                    )
                    .child(div().w_16()),
            );
        if entries.is_empty() {
            table = table.child(
                hint(
                    if project_map.as_object().is_none_or(|p| p.is_empty()) {
                        l.t("Add a folder to get started.", "Добавьте папку проекта.")
                    } else {
                        l.t("No matching projects", "Проекты не найдены")
                    },
                    c,
                )
                .p_4(),
            );
        }
        for (i, entry) in entries.into_iter().enumerate() {
            let folder = entry.path;
            let name = folder.rsplit('/').next().unwrap_or(folder).to_owned();
            let open = folder.to_owned();
            let edit = open.clone();
            let configure = l.t("Configure", "Настроить");
            let more = l.t("Project actions", "Действия с проектом");
            let label = format!("{}  {folder}", l.t("Open", "Открыть"));
            let tools = if entry.tools.is_empty() {
                "—".to_owned()
            } else {
                entry.tools
            };
            let time = local_time(&entry.run["created"]);
            let level = crate::history_view::saved_level(entry.run);
            let last = entry.run["id"].as_i64();
            let mut choices = Vec::new();
            if let Some(id) = last {
                choices.push((
                    Some(id),
                    l.t("Open last check", "Открыть последнюю проверку").into(),
                    false,
                ));
            }
            choices.push((None, l.t("Remove project…", "Убрать проект…").into(), false));
            let remove = open.clone();
            table = table.child(
                div().border_t_1().border_color(c.theme().border).child(
                    h_flex()
                        .gap_3()
                        .px_3()
                        .py_1()
                        .when(folder == path, |v| {
                            v.bg(c.theme().accent)
                                .border_l_2()
                                .border_color(c.theme().primary)
                        })
                        .child(
                            Button::new(SharedString::from(format!("project-{i}")))
                                .ghost()
                                .small()
                                .h_12()
                                .px_0()
                                .min_w_0()
                                .flex_1()
                                .accessibility_label(label.clone())
                                .tooltip(label)
                                .child(
                                    h_flex()
                                        .w_full()
                                        .gap_2()
                                        .child(Icon::new(I::Folder).small())
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .child(div().truncate().child(name))
                                                .child(hint(open.clone(), c).text_xs().truncate()),
                                        ),
                                )
                                .on_click(c.listener(move |s, _, w, c| {
                                    s.choose(open.clone().into(), w, c)
                                })),
                        )
                        .child(
                            div()
                                .w(px(112.))
                                .truncate()
                                .child(if entry.languages.is_empty() {
                                    l.t("Auto", "Авто").to_owned()
                                } else {
                                    entry.languages
                                }),
                        )
                        .child(hint(tools, c).w_32().truncate())
                        .child(hint(time, c).w(px(176.)).truncate())
                        .child(
                            h_flex()
                                .w_16()
                                .child(
                                    act(format!("edit-{i}"), "", c, move |s, w, c| {
                                        s.visit(Page::Project, edit.clone(), w, c)
                                    })
                                    .ghost()
                                    .size_8()
                                    .px_0()
                                    .icon(I::Settings)
                                    .accessibility_label(configure)
                                    .tooltip(configure),
                                )
                                .child(choice_menu(
                                    Button::new(SharedString::from(format!("project-actions-{i}")))
                                        .small()
                                        .ghost()
                                        .size_8()
                                        .icon(I::Ellipsis)
                                        .accessibility_label(more)
                                        .tooltip(more),
                                    choices,
                                    c,
                                    move |s, key, w, c| match key {
                                        Some(id) => s.load_run(id, level, w, c),
                                        None => s.forget_project(remove.clone(), w, c),
                                    },
                                )),
                        ),
                ),
            );
        }
        stack().child(header).child(table)
    }
}

#[cfg(test)]
mod tests {
    use super::matching;
    use serde_json::json;
    #[test]
    fn project_search_matches_path_language_or_latest_tool_and_keeps_unchecked_last() {
        let p = json!({"/a/demo":{"languages":["python"]},"/b/demo":{"languages":["rust"]},"/c/demo":{}});
        let r = json!([{"project":"/a/demo","runs":[{"id":5,"tools":["ruff"]}]},{"project":"/b/demo","runs":[{"id":8,"tools":["clippy"]}]}]);
        assert_eq!(matching(&p, &r, " DEMO ", false)[0].path, "/b/demo");
        assert_eq!(matching(&p, &r, "", true)[0].path, "/a/demo");
        assert_eq!(matching(&p, &r, "", true)[2].path, "/c/demo");
        assert_eq!(matching(&p, &r, "rUsT", false)[0].path, "/b/demo");
        assert_eq!(matching(&p, &r, "RUFF", false)[0].path, "/a/demo");
        assert!(matching(&p, &r, "unknown", false).is_empty());
    }
}
