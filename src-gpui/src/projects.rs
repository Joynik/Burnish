use super::*;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use std::rc::Rc;

pub fn select(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    items: Vec<String>,
    c: &Cx,
    choose: impl Fn(&mut Workspace, String, &mut Window, &mut Cx) + 'static,
) -> AnyElement {
    let owner = c.weak_entity();
    let choose = Rc::new(choose);
    Button::new(id.into())
        .small()
        .outline()
        .label(label)
        .icon(gpui_kit::component::IconName::ChevronDown)
        .dropdown_menu(move |mut menu, _, _| {
            for name in &items {
                let name = name.clone();
                let owner = owner.clone();
                let choose = choose.clone();
                menu = menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, w, c| {
                    owner
                        .update(c, |s, c| {
                            if !s.desk.busy && !s.pending && s.desk.confirm.is_none() {
                                choose(s, name.clone(), w, c);
                                c.notify()
                            }
                        })
                        .ok();
                }))
            }
            menu
        })
        .into_any_element()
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
fn scope<'a>(v: &'a mut Value, path: &str) -> &'a mut Value {
    if path.is_empty() {
        v
    } else {
        &mut v["projects"][path]
    }
}
impl Workspace {
    pub fn tools(&self) -> Vec<String> {
        burnish::adapters::names()
            .map(String::from)
            .chain(keys(&self.desk.settings["tools"]))
            .collect()
    }
    pub fn projects(&self, c: &Cx) -> Div {
        let l = self.locale;
        let mut body = stack().child(
            line().child(
                act(
                    "add-project",
                    l.t("Add project", "Добавить проект"),
                    c,
                    |s, w, c| s.pick(&PickProject, w, c),
                )
                .primary(),
            ),
        );
        for (i, p) in keys(&self.desk.settings["projects"])
            .into_iter()
            .enumerate()
        {
            let name = p.rsplit('/').next().unwrap_or(&p).to_string();
            let a = p.clone();
            let b = p.clone();
            body = body.child(
                card(c)
                    .child(
                        line()
                            .child(title(name))
                            .child(hint(
                                join(&self.desk.settings["projects"][&p]["languages"]),
                                c,
                            ))
                            .child(div().flex_1())
                            .child(
                                act(
                                    format!("project-{i}"),
                                    l.t("Open", "Открыть"),
                                    c,
                                    move |s, w, c| s.choose(a.clone().into(), w, c),
                                )
                                .selected(p == self.path()),
                            )
                            .child(act(
                                format!("edit-{i}"),
                                l.t("Configure", "Настроить"),
                                c,
                                move |s, w, c| {
                                    s.desk.local = b.clone();
                                    s.go(Page::Project, w, c)
                                },
                            ))
                            .child(act(
                                format!("forget-{i}"),
                                l.t("Remove", "Убрать"),
                                c,
                                {
                                    let p = p.clone();
                                    move |s, _, _| {
                                        let path = p.clone();
                                        s.ask(
                                            format!(
                                                "{}  {path}?",
                                                l.t(
                                                    "Remove from list and forget overrides for",
                                                    "Убрать из списка и удалить настройки"
                                                )
                                            ),
                                            move |s, w, c| {
                                                let mut next = s.desk.settings.clone();
                                                remove(&mut next["projects"], &path);
                                                s.call("save", next, w, c, move |s, v, w, c| {
                                                    s.desk.settings = v;
                                                    if s.path() == path {
                                                        s.project = None;
                                                        s.reset(w, c);
                                                        s.init_options(w, c)
                                                    }
                                                })
                                            },
                                        )
                                    }
                                },
                            )),
                    )
                    .child(code(p, c)),
            )
        }
        body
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
        let mut body = stack()
            .child(title(self.desk.local.clone()))
            .child(
                line()
                    .child(nav(
                        "projects-back",
                        l.t("Projects", "Проекты"),
                        Page::Projects,
                        c,
                    ))
                    .child(nav(
                        "local-vars",
                        l.t("Variables", "Переменные"),
                        Page::Variables,
                        c,
                    ))
                    .child(nav(
                        "local-profiles",
                        l.t("Profiles", "Профили"),
                        Page::Profiles,
                        c,
                    ))
                    .child(nav(
                        "local-levels",
                        l.t("Levels", "Уровни"),
                        Page::Levels,
                        c,
                    ))
                    .child(act(
                        "usage",
                        l.t("Project data", "Данные проекта"),
                        c,
                        |s, w, c| s.usage(w, c),
                    )),
            )
            .child(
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
                                        l.t(
                                            "Trust these executable paths and runners?",
                                            "Доверять этим программам и способам запуска?",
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
            let mut group = line().child(div().w_24().child(tool.clone()));
            for key in ["", "uv", "mise"] {
                let tool = tool.clone();
                let active = string(&p["runners"][&tool]) == key;
                group = group.child(
                    act(
                        format!("runner-{tool}-{key}"),
                        if key.is_empty() {
                            l.t("Direct", "Напрямую")
                        } else {
                            key
                        },
                        c,
                        move |s, _, _| s.desk.data["runners"][&tool] = key.into(),
                    )
                    .selected(active),
                );
            }
            body = body.child(group.child(self.field(
                &format!("path-{tool}"),
                l.t("Trusted executable", "Доверенная программа"),
                c,
            )))
        }
        body
    }
    fn usage(&mut self, w: &mut Window, c: &mut Cx) {
        self.call(
            "project_data",
            json!(self.desk.local),
            w,
            c,
            |s, v, w, c| {
                s.go(Page::Usage, w, c);
                s.desk.data = v
            },
        )
    }
    pub fn usage_view(&self, c: &Cx) -> Div {
        let l = self.locale;
        let data = &self.desk.data;
        let mut body = stack().child(self.local_back(c)).child(title(format!(
            "{}   {}    ·    {}   {}",
            data["runs"],
            l.t("runs", "проверок"),
            data["exclusions"],
            l.t("exclusions", "исключений")
        )));
        for item in rows(&data["caches"]) {
            body = body.child(code(format!("{}  {} B", string(&item[0]), item[1]), c))
        }
        body.child(
            line().children(
                [
                    (
                        "revoke_agents",
                        l.t("Revoke agent exclusions", "Отозвать исключения агентов"),
                    ),
                    (
                        "reset_project",
                        l.t(
                            "Delete runs, pins, exclusions and caches",
                            "Удалить историю, базу, исключения и кеши",
                        ),
                    ),
                ]
                .map(|(op, label)| {
                    act(op, label, c, move |s, _, _| {
                        s.ask(format!("{label} · {}?", s.desk.local), move |s, w, c| {
                            s.call(op, json!(s.desk.local), w, c, |s, _, w, c| {
                                if s.desk.local == s.path() {
                                    s.reset(w, c)
                                }
                                s.usage(w, c)
                            })
                        })
                    })
                }),
            ),
        )
    }
    pub fn local_back(&self, c: &Cx) -> Div {
        if self.desk.local.is_empty() {
            return self.tool_tabs(c);
        }
        line()
            .child(nav(
                "project-back",
                self.locale.t("Project", "Проект"),
                Page::Project,
                c,
            ))
            .child(hint(self.desk.local.clone(), c))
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
        let mut body = stack().child(self.local_back(c)).child(
            card(c).child(
                line()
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
                        move |s, _, _| {
                            let mut next = s.desk.settings.clone();
                            remove(&mut scope(&mut next, &s.desk.local)["variables"], &name);
                            s.ask(
                                format!("{} {name}?", l.t("Remove", "Удалить")),
                                move |s, w, c| s.save(next, w, c),
                            )
                        },
                    )),
            )
        }
        body
    }
    pub fn levels(&self, c: &Cx) -> Div {
        let mut body = stack().child(self.local_back(c));
        let mut profiles = keys(&self.desk.settings["profiles"]);
        if !self.desk.local.is_empty() {
            profiles.extend(keys(&self.scoped()["profiles"]));
            profiles.sort();
            profiles.dedup();
            profiles.insert(0, "—".into());
        }
        for k in keys(&self.desk.settings["levels"]) {
            let inherited = string(&self.desk.settings["levels"][&k]);
            let current = self.scoped()["levels"][&k].as_str().unwrap_or("—");
            body = body.child(
                line()
                    .child(div().w_48().child(k.clone()))
                    .child(select(
                        format!("level-{k}"),
                        current.to_owned(),
                        profiles.clone(),
                        c,
                        move |s, v, w, c| {
                            let mut next = s.desk.settings.clone();
                            let levels = &mut scope(&mut next, &s.desk.local)["levels"];
                            if v == "—" {
                                remove(levels, &k)
                            } else {
                                levels[&k] = v.into()
                            }
                            s.save(next, w, c)
                        },
                    ))
                    .when(current == "—", |v| v.child(hint(inherited, c))),
            )
        }
        body
    }
    pub fn profiles(&self, c: &Cx) -> Div {
        let l = self.locale;
        let data = &self.desk.data;
        let profiles = &self.scoped()["profiles"];
        let choices = keys(&self.desk.settings["presets"])
            .into_iter()
            .filter(|k| {
                !rows(data)
                    .iter()
                    .any(|v| string(v).split('-').next() == k.split('-').next())
            })
            .collect();
        let mut edit = card(c).child(
            line()
                .child(self.field("profile-name", l.t("Profile name", "Название профиля"), c))
                .child(select(
                    "add-step",
                    l.t("Add step", "Добавить шаг"),
                    choices,
                    c,
                    |s, v, _, _| s.desk.data.as_array_mut().unwrap().push(v.into()),
                ))
                .child(
                    act(
                        "save-profile",
                        l.t("Save", "Сохранить"),
                        c,
                        move |s, w, c| {
                            let key = s.read("profile-name", c).trim().to_owned();
                            if key.is_empty() || rows(&s.desk.data).is_empty() {
                                s.error = Some(
                                    l.t(
                                        "Enter a name and add steps",
                                        "Укажите имя и добавьте шаги",
                                    )
                                    .into(),
                                );
                                return;
                            }
                            let mut next = s.desk.settings.clone();
                            scope(&mut next, &s.desk.local)["profiles"][key] = s.desk.data.clone();
                            s.save(next, w, c)
                        },
                    )
                    .primary(),
                ),
        );
        for (i, step) in rows(data).iter().enumerate() {
            edit = edit.child(
                line()
                    .child(title(string(step)))
                    .child(
                        act(format!("up-{i}"), "↑", c, move |s, _, _| {
                            s.desk.data.as_array_mut().unwrap().swap(i, i - 1)
                        })
                        .disabled(i == 0),
                    )
                    .child(act(format!("remove-{i}"), "×", c, move |s, _, _| {
                        s.desk.data.as_array_mut().unwrap().remove(i);
                    })),
            )
        }
        let mut body = stack().child(self.local_back(c)).child(edit);
        for name in keys(profiles) {
            let steps = profiles[&name].clone();
            body = body.child(
                line()
                    .child(div().w_48().child(name.clone()))
                    .child(hint(join(&steps), c))
                    .child(act(
                        format!("load-{name}"),
                        l.t("Edit", "Изменить"),
                        c,
                        move |s, w, c| {
                            s.desk.data = steps.clone();
                            s.put("profile-name", name.clone(), w, c)
                        },
                    )),
            )
        }
        body
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn variable_names() {
        assert!(super::valid_var("MY_PATH2"));
        for key in ["", "2x", "config", "ve-nv", "project", "target"] {
            assert!(!super::valid_var(key))
        }
    }
}
