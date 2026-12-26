use super::*;

pub fn select(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    items: Vec<String>,
    c: &Cx,
    choose: impl Fn(&mut Workspace, String, &mut Window, &mut Cx) + 'static,
) -> AnyElement {
    let label = label.into();
    let choices = items
        .into_iter()
        .map(|item| {
            let current = item == label.as_ref();
            (item.clone(), item, current)
        })
        .collect();
    choice_menu(
        Button::new(id.into())
            .small()
            .h_8()
            .px_3()
            .outline()
            .label(label)
            .icon(gpui_kit::component::IconName::ChevronDown),
        choices,
        c,
        choose,
    )
}
pub fn join(v: &Value) -> String {
    rows(v).iter().map(string).collect::<Vec<_>>().join(", ")
}
pub fn remove(v: &mut Value, k: &str) {
    if let Some(m) = v.as_object_mut() {
        m.remove(k);
    }
}
fn valid_var(k: &str) -> bool {
    !k.is_empty()
        && !k.starts_with(|ch: char| ch.is_ascii_digit())
        && k.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        && !matches!(
            k,
            "config"
                | "temp"
                | "cache"
                | "project"
                | "venv"
                | "python"
                | "profile"
                | "target"
                | "__proto__"
                | "constructor"
                | "prototype"
        )
}
pub(super) fn scope<'a>(v: &'a mut Value, path: &str) -> &'a mut Value {
    if path.is_empty() {
        v
    } else {
        &mut v["projects"][path]
    }
}
fn runner_selected(value: &Value, key: &str) -> bool {
    match value.as_str().unwrap_or_default() {
        "direct" => key.is_empty(),
        runner => runner == key,
    }
}

impl Workspace {
    pub fn tools(&self) -> Vec<String> {
        burnish::adapters::names()
            .map(String::from)
            .chain(keys(&self.desk.settings["tools"]))
            .collect()
    }
    pub fn prepare_project(&mut self, w: &mut Window, c: &mut Cx) {
        let project = self.desk.settings["projects"][&self.desk.local].clone();
        self.put("languages", join(&project["languages"]), w, c);
        for tool in self.tools() {
            self.put(
                &format!("path-{tool}"),
                string(&project["paths"][&tool]),
                w,
                c,
            )
        }
        self.desk.data = project
    }
    pub fn project_config(&self, c: &Cx) -> Div {
        let l = self.locale;
        let p = &self.desk.data;
        let mut body = stack().child(
            card(c)
                .child(self.field(
                    "languages",
                    l.t(
                        "Languages · python, rust, javascript",
                        "Языки · python, rust, javascript",
                    ),
                    c,
                ))
                .child(
                    line().child(
                        act(
                            "save-project",
                            l.t("Save languages and tools", "Сохранить языки и инструменты"),
                            c,
                            move |s, _, c| {
                                let mut next = s.desk.settings.clone();
                                let draft = &mut next["projects"][&s.desk.local];
                                draft["languages"] = json!(csv(&s.read("languages", c)));
                                draft["runners"] = s.desk.data["runners"].clone();
                                for tool in s.tools() {
                                    let path = s.read(&format!("path-{tool}"), c);
                                    if path.is_empty() {
                                        remove(&mut draft["paths"], &tool)
                                    } else {
                                        draft["paths"][&tool] = path.into()
                                    }
                                }
                                s.ask(
                                    format!(
                                        "{}\n{}\n{}  {}",
                                        l.t(
                                            "Trust these executable paths and runners?",
                                            "Доверять этим программам и способам запуска?",
                                        ),
                                        s.desk.local,
                                        draft["paths"],
                                        draft["runners"]
                                    ),
                                    move |s, w, c| s.save(next, w, c),
                                )
                            },
                        )
                        .primary(),
                    ),
                ),
        );
        for tool in self.tools() {
            let mut group =
                field_row().child(div().w_24().h_8().flex().items_center().child(tool.clone()));
            for key in ["", "uv", "mise"] {
                let tool = tool.clone();
                let active = runner_selected(&p["runners"][&tool], key);
                group = group.child(selected_action(
                    act(
                        format!("runner-{tool}-{key}"),
                        if key.is_empty() {
                            l.t("Direct", "Напрямую")
                        } else {
                            key
                        },
                        c,
                        move |s, _, _| s.desk.data["runners"][&tool] = key.into(),
                    ),
                    active,
                    c,
                ));
            }
            body = body.child(group.child(self.field(
                &format!("path-{tool}"),
                l.t("Trusted executable", "Доверенная программа"),
                c,
            )))
        }
        body
    }
    pub fn usage(&mut self, w: &mut Window, c: &mut Cx) {
        self.call(
            "project_data",
            json!(self.desk.local),
            w,
            c,
            |s, v, _, _| s.desk.data = v,
        )
    }
    pub fn usage_view(&self, c: &Cx) -> Div {
        let l = self.locale;
        let data = &self.desk.data;
        if data.is_null() {
            return div();
        }
        let caches = rows(&data["caches"]);
        let size =
            crate::preferences::bytes(caches.iter().filter_map(|item| item[1].as_u64()).sum());
        let runs = &data["runs"];
        let exclusions = &data["exclusions"];
        let agents = &data["agents"];
        let metrics = h_flex().gap_4().children(
            [
                (l.t("Runs", "Проверки"), runs.to_string()),
                (l.t("Exclusions", "Исключения"), exclusions.to_string()),
                (l.t("Cache", "Кеш"), size.clone()),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (label, value))| {
                stack()
                    .gap_1()
                    .flex_1()
                    .when(i > 0, |v| {
                        v.pl_4().border_l_1().border_color(c.theme().border)
                    })
                    .child(hint(label, c))
                    .child(title(value))
            }),
        );
        let revoke = l.t("Revoke", "Отозвать");
        let delete = l.t("Delete data", "Удалить данные");
        let project = &self.desk.local;
        let name = project.rsplit('/').next().unwrap_or(project);
        let confirm = |op, heading: String, detail: String, verb| {
            act(op, format!("{verb}…"), c, move |s, w, c| {
                let project = s.desk.local.clone();
                s.danger(
                    heading.clone(),
                    format!("{detail}\n\n{project}"),
                    verb,
                    w,
                    c,
                    move |s, w, c| {
                        s.call(op, json!(project), w, c, |s, _, w, c| {
                            if s.desk.local == s.path() {
                                s.reset(w, c)
                            }
                            s.usage(w, c)
                        })
                    },
                )
            })
        };
        let row = |title: &'static str, subtitle: String, button: Button| {
            h_flex()
                .gap_3()
                .border_t_1()
                .border_color(c.theme().border)
                .pt_4()
                .child(
                    stack()
                        .flex_1()
                        .gap_1()
                        .child(title)
                        .child(hint(subtitle, c)),
                )
                .child(button)
        };
        let summary = format!(
            "{} · {runs}    {} · {exclusions}    {} · {size}",
            l.t("Runs", "Проверки"),
            l.t("Exclusions", "Исключения"),
            l.t("Cache", "Кеш")
        );
        card(c).gap_4().child(metrics)
            .when(!caches.is_empty(),|v|v.child(line().children(caches.iter().map(|item|{
                code(format!("{}  {}",string(&item[0]),crate::preferences::bytes(item[1].as_u64().unwrap_or_default())),c)
            }))))
            .child(row(l.t("Agent exclusions","Исключения агентов"),
                format!("{agents} {} {exclusions}",l.t("of","из")),
                confirm("revoke_agents",format!("{} «{name}»?",l.t("Revoke agent exclusions for","Отозвать исключения агентов для")),
                    format!("{} · {agents}",l.t("Only exclusions created by agents will be removed","Будут удалены только исключения агентов")),revoke)
                    .disabled(agents==0)))
            .child(row(l.t("Data deletion","Удаление данных"),
                l.t("History, pinned baselines, exclusions and cache","История, закреплённые базы, исключения и кеш").into(),
                confirm("reset_project",format!("{} «{name}»?",l.t("Delete data for","Удалить данные")),
                    format!("{summary}\n{}",l.t("Pinned baselines will also be removed. Project files and settings will stay intact. This cannot be undone.",
                      "Закреплённые базы тоже будут удалены. Файлы и настройки проекта сохранятся. Отменить удаление нельзя.")),delete)
                    .text_color(c.theme().danger)))
    }
    pub fn scoped(&self) -> &Value {
        if self.desk.local.is_empty() {
            &self.desk.settings
        } else {
            &self.desk.settings["projects"][&self.desk.local]
        }
    }
    pub fn variables(&self, c: &Cx) -> Div {
        let l = self.locale;
        let vars = &self.scoped()["variables"];
        let mut body = stack().child(
            card(c).child(
                field_row()
                    .child(self.field("var", l.t("Name", "Имя"), c))
                    .child(self.field("value", l.t("Value", "Значение"), c))
                    .child(act(
                        "add-var",
                        l.t("Save", "Сохранить"),
                        c,
                        move |s, w, c| {
                            let key = s.read("var", c);
                            if !valid_var(&key) {
                                s.error = Some(
                                    l.t(
                                        "Invalid or reserved name",
                                        "Недопустимое или зарезервированное имя",
                                    )
                                    .into(),
                                );
                                return;
                            }
                            let mut next = s.desk.settings.clone();
                            scope(&mut next, &s.desk.local)["variables"][key] =
                                json!(s.read("value", c));
                            s.save(next, w, c)
                        },
                    )),
            ),
        );
        for name in keys(vars) {
            let key = name.clone();
            let val = string(&vars[&name]);
            body = body.child(
                line()
                    .child(title(name.clone()))
                    .child(code(val.clone(), c))
                    .child(act(
                        format!("change-{key}"),
                        l.t("Edit", "Изменить"),
                        c,
                        move |s, w, c| {
                            s.put("var", key.clone(), w, c);
                            s.put("value", val.clone(), w, c)
                        },
                    ))
                    .child(act(
                        format!("del-{name}"),
                        l.t("Remove", "Удалить"),
                        c,
                        move |s, w, c| {
                            let mut next = s.desk.settings.clone();
                            remove(&mut scope(&mut next, &s.desk.local)["variables"], &name);
                            s.danger(
                                format!("{} {name}?", l.t("Remove variable", "Удалить переменную")),
                                if s.desk.local.is_empty() {
                                    l.t("Global settings", "Общие настройки")
                                } else {
                                    &s.desk.local
                                },
                                l.t("Remove variable", "Удалить переменную"),
                                w,
                                c,
                                move |s, w, c| s.save(next, w, c),
                            )
                        },
                    )),
            )
        }
        body
    }
}
#[cfg(test)]
mod tests {
    use super::{Value, json, runner_selected};

    #[test]
    fn variable_names() {
        assert!(super::valid_var("MY_PATH2"));
        for key in ["", "2x", "config", "ve-nv", "project", "target"] {
            assert!(!super::valid_var(key))
        }
    }

    #[test]
    fn explicit_direct_runner_selects_the_default_button() {
        assert!(runner_selected(&json!("direct"), ""));
        assert!(runner_selected(&Value::Null, ""));
        assert!(!runner_selected(&json!("uv"), ""));
    }
}
