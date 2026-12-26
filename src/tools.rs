mod view;
use super::*;
const LANGUAGES: [&str; 6] = ["python", "rust", "javascript", "shell", "markdown", "toml"];
const FORMATS: [&str; 5] = ["text", "json", "jsonl", "regex", "sarif"];
fn base() -> Value {
    json!({"executable":"","args":["{target}"],"scope":"native","parser":{"format":"json","fields":{},"records":"","pattern":""},"trusted":false,"config":"","extension":"toml","stream":"stdout","findings":[1],"variables":{}})
}
fn templates() -> Value {
    serde_json::from_str(include_str!("templates.json")).expect("bundled templates")
}
fn template(name: &str) -> Value {
    let t = &templates()[name];
    let mut d = base();
    d["executable"] = t[1].clone();
    d["args"] = t[2].clone();
    d["scope"] = if rows(&d["args"]).contains(&json!("{target}")) {
        "native"
    } else {
        "project"
    }
    .into();
    d["parser"] = if name == "shellcheck" {
        json!({"format":"json","fields":{"severity":"level","rule":"code"}})
    } else {
        json!({"format":"text"})
    };
    d["findings"] = match name {
        "pylint" => json!((1..=15).map(|i| 2 * i).collect::<Vec<_>>()),
        "tsc" => json!([1, 2]),
        _ => json!([1]),
    };
    d
}
fn register(mut next: Value, editing: &str, id: &str, lang: &str, d: Value) -> Result<Value> {
    ensure!(
        burnish::cases::valid_id(id) && !string(&d["executable"]).is_empty(),
        "Invalid ID or executable"
    );
    ensure!(
        editing == id || next["tools"][id].is_null(),
        "ID already exists"
    );
    ensure!(
        d["scope"] != "native" || rows(&d["args"]).contains(&json!("{target}")),
        "Missing {{target}}"
    );
    ensure!(
        d["scope"] != "filter" || d["parser"]["format"] != "text",
        "Filtering requires structured output"
    );
    next["tools"][id] = d;
    if editing != id {
        let key = format!("{id}-standard");
        let profile = format!("{lang}-standard");
        if next["presets"][&key].is_null() {
            next["presets"][&key] = json!({"directory":".","timeout":120})
        }
        if next["tools"][id]["trusted"] != true {
            return Ok(next);
        }
        let mut steps = rows(&next["profiles"][&profile]).to_vec();
        if !steps.contains(&json!(key)) {
            steps.push(json!(key))
        }
        next["profiles"][&profile] = json!(steps);
        if next["levels"][&profile].is_null() {
            next["levels"][&profile] = json!(profile)
        }
    }
    Ok(next)
}
impl Workspace {
    pub fn init_tool(&mut self, w: &mut Window, c: &mut Cx) {
        self.desk.data = json!({"language":"python","project":self.project,"kind":"tool"});
        self.area("sample", r#"[{"message":"Example"}]"#, w, c);
        self.area("signed", "", w, c);
        self.put("package-id", "", w, c);
        self.put("test-target", "", w, c);
        self.load_tool("", base(), false, w, c)
    }
    fn args(&self, c: &App) -> Vec<String> {
        (0..self.desk.data["count"].as_u64().unwrap_or_default())
            .map(|i| self.read(&format!("arg-{i}"), c))
            .collect()
    }
    fn populate_args(&mut self, args: &[String], w: &mut Window, c: &mut Cx) {
        let old = self.desk.data["count"].as_u64().unwrap_or_default() as usize;
        for i in args.len()..old {
            let key = format!("arg-{i}");
            self.desk.inputs.remove(&key);
            self.desk.watchers.remove(&key);
        }
        self.desk.data["count"] = json!(args.len());
        for (i, arg) in args.iter().enumerate() {
            self.put(&format!("arg-{i}"), arg.clone(), w, c)
        }
    }
    fn set_args(&mut self, args: &[String], w: &mut Window, c: &mut Cx) {
        self.populate_args(args, w, c);
        self.sync_tool_json(w, c)
    }

    // Only the editor uses id and language. Neither an import nor a pasted
    // JSON document can authorize an executable.
    fn populate_tool(
        &mut self,
        name: &str,
        mut d: Value,
        w: &mut Window,
        c: &mut Cx,
    ) -> Result<()> {
        let object = d.as_object_mut().context("Expected a JSON object")?;
        let id = object.remove("id").unwrap_or_else(|| json!(name));
        let language = object
            .remove("language")
            .unwrap_or_else(|| self.desk.data["language"].clone());
        ensure!(id.is_string(), "Invalid id");
        ensure!(
            LANGUAGES.contains(&string(&language).as_str()),
            "Invalid language"
        );
        ensure!(
            d["executable"].is_string()
                && d["args"].is_array()
                && FORMATS.contains(&string(&d["parser"]["format"]).as_str()),
            "Invalid executable, args or parser.format"
        );
        let tool: burnish::custom::Tool = serde_json::from_value(d.clone())?;
        d["trusted"] = false.into();
        self.put("tool-name", string(&id), w, c);
        self.put("command", tool.executable, w, c);
        self.populate_args(&tool.args, w, c);
        self.desk.data["scope"] = d["scope"]
            .as_str()
            .unwrap_or(if tool.args.iter().any(|v| v == "{target}") {
                "native"
            } else {
                "project"
            })
            .into();
        self.desk.data["language"] = language;
        self.desk.data["format"] = d["parser"]["format"].clone();
        self.desk.data["definition"] = d;
        self.desk.data["json_error"] = Value::Null;
        Ok(())
    }
    fn tool_profiles(&self, id: &str) -> Vec<String> {
        let profiles = &self.desk.settings["profiles"];
        keys(profiles)
            .into_iter()
            .filter(|name| {
                rows(&profiles[name])
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|step| step.split('-').next() == Some(id))
            })
            .collect()
    }
    pub(super) fn load_tool(
        &mut self,
        name: &str,
        d: Value,
        editing: bool,
        w: &mut Window,
        c: &mut Cx,
    ) {
        let trusted = editing && d["trusted"] == true;
        if let Err(e) = self.populate_tool(name, d, w, c) {
            self.error = Some(e.to_string());
            return;
        }
        if editing {
            let profiles = self.tool_profiles(name);
            // Language is a suggestion for a new ID. Never move existing profile entries.
            let language = LANGUAGES
                .into_iter()
                .find(|lang| profiles.contains(&format!("{lang}-standard")))
                .map(Value::from)
                .or_else(|| templates().get(name).map(|t| t[0].clone()))
                .unwrap_or_else(|| "python".into());
            self.desk.data["language"] = language;
        }
        self.desk.data["package"] = false.into();
        self.desk.data["editing"] = json!(if editing { name } else { "" });
        self.desk.data["output"] = Value::Null;
        self.desk.data["trusted"] = trusted.into();
        self.area("advanced", self.tool_json(c), w, c);
    }
    pub(super) fn definition(&self, c: &App) -> Result<Value> {
        ensure!(
            self.desk.data["json_error"].is_null(),
            "{}",
            self.locale
                .t("Fix the JSON first", "Сначала исправьте JSON")
        );
        Ok(self.form_definition(c))
    }
    fn form_definition(&self, c: &App) -> Value {
        let mut d = self.desk.data["definition"].clone();
        d["executable"] = json!(self.read("command", c));
        d["args"] = json!(self.args(c));
        d["scope"] = self.desk.data["scope"].clone();
        d["parser"]["format"] = self.desk.data["format"].clone();
        d["trusted"] = false.into();
        d
    }
    fn tool_draft(&self, c: &App) -> Value {
        let mut d = self.form_definition(c);
        let mut draft = json!({"id": self.read("tool-name",c),"executable":d["executable"],"args":d["args"],"language":self.desk.data["language"],"scope":d["scope"]});
        if let (Some(fields), Some(extra)) = (draft.as_object_mut(), d.as_object_mut()) {
            fields.append(extra);
        }
        draft
    }
    fn tool_json(&self, c: &App) -> String {
        format!("{:#}", self.tool_draft(c))
    }
    fn format_tool_json(&mut self, w: &mut Window, c: &mut Cx) {
        let text = self.read("advanced", c);
        let draft = self.tool_draft(c);
        if serde_json::from_str::<Value>(&text).is_ok_and(|raw| raw == draft) {
            let formatted = format!("{draft:#}");
            if formatted != text {
                self.area("advanced", formatted, w, c);
            }
        } else {
            self.apply_tool_json(w, c);
            self.sync_tool_json(w, c);
        }
    }
    pub(super) fn sync_tool_json(&mut self, w: &mut Window, c: &mut Cx) {
        self.desk.data["trusted"] = false.into();
        self.desk.data["output"] = Value::Null;
        if self.desk.data["json_error"].is_null() {
            let text = self.tool_json(c);
            self.desk.areas["advanced"].update(c, |a, c| a.set_value(text, w, c));
        }
    }
    pub(super) fn apply_tool_json(&mut self, w: &mut Window, c: &mut Cx) {
        self.desk.data["trusted"] = false.into();
        self.desk.data["output"] = Value::Null;
        let result = serde_json::from_str(&self.read("advanced", c))
            .map_err(anyhow::Error::from)
            .and_then(|d| self.populate_tool(&self.read("tool-name", c), d, w, c));
        if let Err(e) = result {
            self.desk.data["json_error"] = e.to_string().into();
        }
    }
    fn tool_op(&mut self, op: &str, w: &mut Window, c: &mut Cx) -> Result<()> {
        let mut d = self.definition(c)?;
        let data = &self.desk.data;
        let id = self.read("tool-name", c);
        match op {
            "parse" => self.call(
                "parse",
                json!({"parser":d["parser"],"sample":self.read("sample",c)}),
                w,
                c,
                |s, v, _, _| s.desk.data["output"] = v,
            ),
            "preview" => {
                d["trusted"] = true.into();
                let payload = json!({"project":data["project"],"target":self.read("test-target",c),"definition":d});
                self.ask(
                    format!(
                        "{}  {}  {} · {}",
                        self.locale.t("Run once?", "Запустить один раз?"),
                        string(&d["executable"]),
                        d["args"],
                        string(&data["project"])
                    ),
                    move |s, w, c| {
                        s.desk.data["output"] = Value::Null;
                        s.call("preview_tool", payload, w, c, |s, v, _, _| {
                            s.desk.data["output"] = v
                        })
                    },
                )
            }
            _ => {
                d["trusted"] = data["trusted"].clone();
                let next = register(
                    self.desk.settings.clone(),
                    &string(&data["editing"]),
                    &id,
                    &string(&data["language"]),
                    d.clone(),
                )?;
                let attach = data["editing"] != id && data["trusted"] == true;
                let save = move |s: &mut Self, w: &mut Window, c: &mut Cx| {
                    s.call("save", next, w, c, move |s, v, w, c| {
                        s.desk.settings = v;
                        s.load_tool(&id, d, true, w, c);
                        s.desk.notice = s.locale.t("Saved", "Сохранено").into()
                    })
                };
                if data["trusted"] == true {
                    self.ask(
                        format!(
                            "{}  {}  {}{}",
                            self.locale.t("Trust and save?", "Доверять и сохранить?"),
                            self.read("command", c),
                            json!(self.args(c)),
                            if attach {
                                format!(
                                    "\n{} {}-standard",
                                    self.locale.t("Add to profile", "Добавить в профиль"),
                                    string(&data["language"])
                                )
                            } else {
                                String::new()
                            }
                        ),
                        save,
                    )
                } else {
                    save(self, w, c)
                }
            }
        }
        Ok(())
    }
    pub(super) fn clear_verification(&mut self) {
        self.desk.data["diff"] = Value::Null;
        self.desk.data["verified"] = Value::Null;
    }

    fn package_action(&mut self, catalog: bool, action: &'static str, w: &mut Window, c: &mut Cx) {
        let kind = string(&self.desk.data["kind"]);
        let id = self.read("package-id", c);
        let text = self.read("signed", c);
        let key = json!([id, kind, text]);
        if action == "install" && self.desk.data["verified"] != key {
            self.error = Some(
                self.locale
                    .t("Verify this version first", "Проверьте эту версию")
                    .into(),
            );
            return;
        }
        let (op, payload) = if catalog {
            (
                if action == "preview" {
                    "preview_catalog"
                } else {
                    "update_catalog"
                },
                json!({"tool":self.catalog_tool(),"text":(action!="rollback").then_some(&text)}),
            )
        } else {
            (
                "editor_package",
                json!({"kind":kind,"id":id,"text":text,"action":action}),
            )
        };
        let invoke = move |s: &mut Self, w: &mut Window, c: &mut Cx| {
            s.call(op, payload, w, c, move |s, v, w, c| {
                if v.is_null() {
                    s.error = Some(
                        s.locale
                            .t("No active package", "Нет активного пакета")
                            .into(),
                    );
                    return;
                }
                if action == "preview" {
                    if s.read("package-id", c) != id
                        || string(&s.desk.data["kind"]) != kind
                        || s.read("signed", c) != text
                    {
                        s.clear_verification();
                        return;
                    }
                    s.desk.data["verified"] = key;
                    s.desk.data["diff"] = v;
                    return;
                }
                if catalog {
                    s.load_catalog(w, c);
                    return;
                }
                let mut draft = v["data"].clone();
                let mut name = id;
                let mut editing = false;
                if kind == "parser" {
                    let Ok(mut def) = s.definition(c) else {
                        s.error = Some(s.locale.t("Invalid draft", "Проверьте черновик").into());
                        return;
                    };
                    def["parser"] = draft;
                    draft = def;
                    name = s.read("tool-name", c);
                    editing = s.desk.data["editing"] == name;
                }
                s.load_tool(&name, draft, editing, w, c);
                s.desk.data["trusted"] = false.into();
                s.desk.data["package"] = false.into();
                s.clear_verification();
                s.area("signed", "", w, c);
            })
        };
        match action {
            "install" => self.ask(
                self.locale.t(
                    "Install the verified package?",
                    "Установить проверенный пакет?",
                ),
                invoke,
            ),
            "rollback" => self.ask(
                self.locale
                    .t("Restore previous package?", "Вернуть предыдущий пакет?"),
                invoke,
            ),
            _ => invoke(self, w, c),
        }
    }
    pub fn package_panel(&self, catalog: bool, c: &Cx) -> Div {
        let l = self.locale;
        let d = &self.desk.data;
        let action = |op: &'static str, label: &'static str| {
            act(format!("pack-{op}"), label, c, move |s, w, c| {
                s.package_action(catalog, op, w, c)
            })
        };
        let mut pane = card(c).child(line().child(act(
            "close-pack",
            l.t("Back", "Назад"),
            c,
            |s, _, _| {
                s.desk.data["package"] = false.into();
                s.desk.data["update"] = false.into()
            },
        )));
        if !catalog {
            pane = pane.child(
                field_row()
                    .child(select(
                        "kind",
                        string(&d["kind"]),
                        vec!["tool".into(), "parser".into()],
                        c,
                        |s, v, _, _| {
                            if s.desk.data["kind"] != v {
                                s.clear_verification();
                                s.desk.data["kind"] = v.into();
                            }
                        },
                    ))
                    .child(self.field("package-id", "ID", c))
                    .child(action("load", l.t("Load active", "Загрузить текущий"))),
            )
        }
        pane = pane
            .child(self.field("signed", l.t("Signed JSON", "Подписанный JSON"), c))
            .child(
                line()
                    .child(action(
                        "preview",
                        l.t("Verify and review", "Проверить подпись и содержимое"),
                    ))
                    .child(action("rollback", l.t("Roll back", "Откатить"))),
            );
        if !d["diff"].is_null() {
            pane = pane
                .child(code(format!("{:#}", d["diff"]), c))
                .child(line().child(action("install", l.t("Install", "Установить"))))
        }
        pane
    }
}
#[cfg(test)]
mod tests {
    use super::{json, keys, register, template, templates};
    #[test]
    fn bundled_templates_only_request_diagnostics() {
        let data = templates();
        assert_eq!(keys(&data).len(), 13);
        for name in keys(&data) {
            let tool = template(&name);
            assert!(!tool["executable"].as_str().unwrap().is_empty());
            let args = tool["args"].as_array().unwrap();
            assert!(
                args.iter()
                    .all(|a| !matches!(a.as_str(), Some("--fix" | "--write" | "--apply")))
            );
            if name == "bunfmt" {
                assert!(args.contains(&json!("--check")));
            }
            if name == "bunlint" {
                assert!(args.contains(&json!("--no-script")));
            }
        }
    }

    #[test]
    fn templates_start_untrusted() {
        for k in keys(&templates()) {
            let d = template(&k);
            assert_eq!(d["trusted"], false);
            serde_json::from_value::<burnish::custom::Tool>(d).unwrap();
        }
    }
    #[test]
    fn editing_a_tool_preserves_its_actual_profile_memberships() {
        let settings = json!({
            "profiles":{"python-standard":["ruff-standard"], "shell-standard":["shellcheck-standard"], "custom":["shellcheck-alt"]},
            "tools":{"shellcheck":template("shellcheck")}
        });
        let next = register(
            settings.clone(),
            "shellcheck",
            "shellcheck",
            "python",
            template("shellcheck"),
        )
        .unwrap();
        assert_eq!(next["profiles"], settings["profiles"]);
    }

    #[test]
    fn untrusted_tools_stay_out_of_active_profiles() {
        let settings = json!(burnish::settings::Settings::default());
        let mut d = template("mypy");
        let next = register(settings.clone(), "", "mypy", "python", d.clone()).unwrap();
        assert!(next["presets"]["mypy-standard"].is_object());
        assert_eq!(next["profiles"], settings["profiles"]);
        assert_eq!(next["levels"], settings["levels"]);
        d["trusted"] = json!(true);
        let trusted = register(settings, "", "mypy", "python", d).unwrap();
        assert!(
            trusted["profiles"]["python-standard"]
                .as_array()
                .unwrap()
                .contains(&json!("mypy-standard"))
        );
    }
    #[test]
    fn custom_names_do_not_replace_builtin_or_existing_tools() {
        let s = json!(burnish::settings::Settings::default());
        let d = template("mypy");
        assert!(register(s.clone(), "", "ruff", "python", d.clone()).is_err());
        let next = register(s, "", "mypy", "python", d.clone()).unwrap();
        assert!(register(next, "", "mypy", "python", d).is_err());
    }
}

#[cfg(test)]
mod trust_tests {
    use super::{Workspace, base, json};
    use gpui_kit::{AppContext, TestAppContext, WindowOptions, test::TestWindowExt};

    #[gpui_kit::test]
    async fn edits_sync_in_both_directions_without_losing_a_broken_draft(cx: &mut TestAppContext) {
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
                s.go(crate::Page::Tools, w, c);
                s.desk.inputs["command"].update(c, |input, c| input.replace_all("demo", w, c));
            })
        })
        .unwrap();
        cx.update_window(handle, |_, w, c| {
            let s = workspace.read(c);
            let raw: serde_json::Value = serde_json::from_str(&s.read("advanced", c)).unwrap();
            assert_eq!(raw["executable"], "demo");
            s.desk.areas["advanced"]
                .clone()
                .update(c, |a, c| a.replace_all("{", w, c));
        })
        .unwrap();
        cx.update_window(handle,|_,w,c|{
            w.render_frame(c);
            w.click("toggle-json",c);
            assert_eq!(workspace.read(c).read("advanced",c),"{");
            assert!(workspace.read(c).definition(c).is_err());
            assert!(w.try_find("import-json").is_none());
            w.click("toggle-json",c);
            let raw=json!({"id":"shellcheck","language":"shell","executable":"shellcheck","args":["-f","json","{target}"],"parser":{"format":"json","fields":{"rule":"code"}},"trusted":true});
            workspace.read(c).desk.areas["advanced"].clone().update(c,|a,c|a.replace_all(raw.to_string(),w,c));
        }).unwrap();
        cx.update_window(handle, |_, w, c| {
            let s = workspace.read(c);
            assert_eq!(s.read("tool-name", c), "shellcheck");
            assert_eq!(s.read("command", c), "shellcheck");
            assert_eq!(s.read("arg-1", c), "json");
            assert_eq!(s.desk.data["language"], "shell");
            assert_eq!(s.desk.data["trusted"], false);
            w.render_frame(c);
            w.click("append", c);
            let s = workspace.read(c);
            let d = s.definition(c).unwrap();
            assert!(d.get("language").is_none() && d.get("id").is_none());
            assert_eq!(d["trusted"], false);
            assert_eq!(d["parser"]["fields"]["rule"], "code");
            let raw: serde_json::Value = serde_json::from_str(&s.read("advanced", c)).unwrap();
            assert_eq!(raw["args"], json!(["-f", "json", "{target}", ""]));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn imported_definition_cannot_grant_itself_trust(cx: &mut TestAppContext) {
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
                s.go(crate::Page::Tools, w, c);
                let mut original = base();
                original["executable"] = json!("/bin/echo");
                s.load_tool("fixture", original.clone(), true, w, c);
                original["trusted"] = true.into();
                original["executable"] = json!("/usr/bin/true");
                s.area("advanced", original.to_string(), w, c);
            });
            w.render_frame(c);
            w.click("import-json", c);
            let s = workspace.read(c);
            assert_eq!(s.read("command", c), "/usr/bin/true");
            assert_eq!(s.desk.data["trusted"], false);
            w.click("trusted", c);
            assert_eq!(workspace.read(c).desk.data["trusted"], true);
            w.click("append", c);
            assert_eq!(workspace.read(c).desk.data["trusted"], false);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn changing_package_id_hides_the_previous_install_action(cx: &mut TestAppContext) {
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
                s.go(crate::Page::Tools, w, c);
                s.desk.data["package"] = true.into();
                s.desk.data["verified"] = json!(["old", "tool", "signed"]);
                s.desk.data["diff"] = json!({"id":"old"});
                s.desk.inputs["package-id"].update(c, |input, c| input.set_value("next", w, c));
            });
        })
        .unwrap();
        cx.update(|c| {
            let d = &workspace.read(c).desk.data;
            assert!(d["diff"].is_null());
            assert!(d["verified"].is_null());
        });
    }
    #[gpui_kit::test]
    async fn selecting_the_current_editor_preserves_the_draft(cx: &mut TestAppContext) {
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
                s.go(crate::Page::Tools, w, c);
                s.put("tool-name", "draft", w, c);
            });
            w.render_frame(c);
            w.click("tools-editor", c);
            assert_eq!(workspace.read(c).read("tool-name", c), "draft");
        })
        .unwrap();
    }
    #[gpui_kit::test]
    async fn formatting_unchanged_json_preserves_trust_and_output(cx: &mut TestAppContext) {
        crate::with_test_workspace(cx, |workspace, w, c| {
            workspace.update(c, |s, c| {
                s.go(crate::Page::Tools, w, c);
                let mut tool = super::template("mypy");
                tool["trusted"] = true.into();
                s.load_tool("mypy", tool, true, w, c);
                s.desk.data["output"] = json!({"status":"passed"});
            });
            w.render_frame(c);
            w.click("import-json", c);
            let d = &workspace.read(c).desk.data;
            assert_eq!(d["trusted"], true);
            assert_eq!(d["output"]["status"], "passed");
        })
        .await;
    }
    #[gpui_kit::test]
    async fn loading_a_template_opens_the_form_from_packages(cx: &mut TestAppContext) {
        crate::with_test_workspace(cx, |workspace, w, c| {
            workspace.update(c, |s, c| {
                s.go(crate::Page::Tools, w, c);
                s.desk.data["package"] = true.into();
                s.load_tool("mypy", super::template("mypy"), false, w, c);
                assert_ne!(s.desk.data["package"], true);
                assert_eq!(s.read("command", c), "mypy");
            });
        })
        .await;
    }
    #[gpui_kit::test]
    async fn new_tool_id_does_not_inherit_old_profile_labels(cx: &mut TestAppContext) {
        crate::with_test_workspace(cx, |workspace, w, c| {
            workspace.update(c, |s, c| {
                s.go(crate::Page::Tools, w, c);
                s.desk.settings = json!({"profiles":{
                    "custom":["shellcheck-test"],
                    "shell-standard":["shellcheck-standard"]
                }});
                s.load_tool("shellcheck", super::template("shellcheck"), true, w, c);
                assert!(s.profile_description(c).contains("custom"));
                s.put("tool-name", "copy", w, c);
                assert!(!s.profile_description(c).contains("custom"));
                s.desk.data["trusted"] = true.into();
                assert!(s.profile_description(c).contains("shell-standard"));
            });
        })
        .await;
    }
    #[gpui_kit::test]
    async fn saved_template_without_profiles_does_not_reuse_the_previous_language(
        cx: &mut TestAppContext,
    ) {
        crate::with_test_workspace(cx, |workspace, w, c| {
            workspace.update(c, |s, c| {
                s.go(crate::Page::Tools, w, c);
                s.desk.settings = json!({"profiles": {}});
                s.desk.data["language"] = "rust".into();
                s.load_tool("shellcheck", super::template("shellcheck"), true, w, c);
                let raw: serde_json::Value = serde_json::from_str(&s.read("advanced", c)).unwrap();
                assert_eq!(raw["language"], "shell");
            })
        })
        .await;
    }
}
