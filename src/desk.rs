use super::*;
use gpui_kit::component::input::{Input, Textarea, TextareaState};
use std::collections::HashMap;

pub type Cx<'a> = Context<'a, Workspace>;
pub type Callback = Box<dyn FnOnce(&mut Workspace, &mut Window, &mut Cx)>;
#[derive(Default, PartialEq, Eq, Clone, Copy, Debug)]
pub enum Page {
    #[default]
    Check,
    Scope,
    Plan,
    Projects,
    Project,
    Usage,
    Levels,
    Variables,
    Profiles,
    Factory,
    Presets,
    Catalog,
    Tools,
    Timing,
    Output,
    Editor,
    Exclusions,
    History,
    Locations,
    Storage,
    Agents,
    Repository,
    Settings,
}
pub enum Confirmation {
    Message(String),
    DiscardTest,
}

#[derive(Default)]
pub struct Desk {
    pub book: Option<crate::tool_tests::Book>,
    pub replay: Option<crate::replay_view::Replay>,
    pub settings: Value,
    pub local: String,
    pub draft: Value,
    pub preset: String,
    pub drafts: HashMap<String, Value>,
    pub target: Option<PathBuf>,
    pub persistent: bool,
    pub links: Option<[burnish::links::LinkState; 3]>,
    pub watch: Option<Task<()>>,
    pub busy: bool,
    pub page: Page,
    pub trail: Vec<crate::navigation::Visit>,
    pub options: Value,
    pub paths: Vec<PathBuf>,
    pub data: Value,
    pub meta: Value,
    pub inspector_override: [Option<bool>; 2],
    pub grid: bool,
    pub json_hidden: bool,
    pub folded_languages: std::collections::HashSet<String>,
    pub editing_profile: Option<String>,
    pub open_program: Option<&'static str>,
    pub folded_projects: std::collections::HashSet<String>,
    pub editor: Value,
    pub notice: String,
    pub confirm: Option<(Confirmation, Callback)>,
    pub(super) watchers: HashMap<String, Subscription>,
    pub(super) inputs: HashMap<String, Entity<InputState>>,
    pub(super) areas: HashMap<String, Entity<TextareaState>>,
}
impl Desk {
    pub fn inspector_below(&self, compact: bool) -> bool {
        self.inspector_override[usize::from(compact)].unwrap_or(compact)
    }

    pub fn new() -> Self {
        Self {
            grid: true,
            ..Self::default()
        }
    }
}
pub fn string(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}
pub fn keys(v: &Value) -> Vec<String> {
    v.as_object()
        .into_iter()
        .flat_map(|m| m.keys().cloned())
        .collect()
}
pub fn rows(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
pub fn csv(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .collect()
}
pub fn line() -> Div {
    h_flex().gap_2().flex_wrap()
}
pub fn field_row() -> Div {
    line().items_end()
}
pub fn stack() -> Div {
    v_flex().gap_3().min_w_0()
}
pub fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}
pub fn title(text: impl Into<SharedString>) -> Div {
    div()
        .text_lg()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}
pub fn list_panel(c: &App) -> Div {
    v_flex()
        .min_w_0()
        .rounded_lg()
        .border_1()
        .border_color(c.theme().border)
        .text_size(rems(13. / 16.))
}
pub fn list_row(c: &App) -> Div {
    h_flex()
        .min_w_0()
        .gap_3()
        .px_3()
        .py_1p5()
        .border_t_1()
        .border_color(c.theme().border)
}
pub fn stamp(label: &'static str, c: &App) -> Div {
    let tint = match label {
        "Py" => c.theme().info,
        "Rs" => c.theme().primary,
        "JS" => c.theme().warning,
        _ => c.theme().muted_foreground,
    };
    h_flex()
        .justify_center()
        .size_6()
        .flex_none()
        .rounded_md()
        .text_xs()
        .text_color(tint)
        .bg(tint.opacity(0.12))
        .child(label)
}
pub fn card(cx: &App) -> Div {
    stack().p_4().rounded_xl().bg(cx.theme().sidebar)
}
pub fn code(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_family(cx.theme().mono_font_family.clone())
        .text_xs()
        .child(text.into())
}
pub fn named(button: Button, name: impl Into<SharedString>) -> Button {
    let name = name.into();
    button.accessibility_label(name.clone()).tooltip(name)
}

impl Workspace {
    /// Only an explicit activation of the destructive button can run the action.
    /// The dialog focuses the first control (Cancel). Escape and backdrop never commit.
    pub fn danger(
        &self,
        title: impl Into<String>,
        detail: impl Into<String>,
        verb: &'static str,
        w: &mut Window,
        c: &mut Cx,
        done: impl FnOnce(&mut Workspace, &mut Window, &mut Cx) + 'static,
    ) {
        use gpui_kit::component::{IconName, WindowExt};
        use std::{cell::RefCell, rc::Rc};
        let owner = c.weak_entity();
        let cancel = self.locale.t("Cancel", "Отмена");
        let (title, detail) = (title.into(), detail.into());
        let pending = Rc::new(RefCell::new(Some(done)));
        w.open_dialog(c, move |dialog, _, _| {
            let owner = owner.clone();
            let pending = pending.clone();
            dialog
                .centered()
                .entrance(gpui_kit::component::dialog::DialogEntrance::None)
                .width(px(468.))
                .overlay_closable(false)
                .close_button(false)
                .title(title.clone())
                .child(div().text_sm().child(detail.clone()))
                .footer(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("abort")
                                .outline()
                                .label(cancel)
                                .on_click(|_, w, c| w.close_dialog(c)),
                        )
                        .child(
                            Button::new("confirm")
                                .danger()
                                .icon(IconName::TriangleAlert)
                                .label(verb)
                                .on_click(move |_, w, c| {
                                    if let Some(run) = pending.take() {
                                        w.close_dialog(c);
                                        let _ = owner.update(c, |s, c| run(s, w, c));
                                    }
                                }),
                        ),
                )
        });
    }
}

pub fn selected_action(button: Button, active: bool, c: &App) -> Button {
    button.selected(active).when(active, |b| {
        b.border_color(c.theme().primary)
            .bg(c.theme().primary.opacity(0.14))
            .text_color(c.theme().primary)
    })
}

pub fn act(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    cx: &Cx,
    action: impl Fn(&mut Workspace, &mut Window, &mut Cx) + 'static,
) -> Button {
    command(id, cx, action).label(label)
}
pub fn command(
    id: impl Into<SharedString>,
    cx: &Cx,
    action: impl Fn(&mut Workspace, &mut Window, &mut Cx) + 'static,
) -> Button {
    Button::new(id.into())
        .small()
        .px_3()
        .h_8()
        .outline()
        .on_click(cx.listener(move |s, _, w, c| {
            if !s.desk.busy && !s.pending && s.desk.confirm.is_none() {
                s.error = None;
                s.desk.notice.clear();
                action(s, w, c);
                c.notify()
            }
        }))
}
/// Bind menu choices to stable keys so localized labels never become data.
pub fn choice_menu<K: Clone + 'static>(
    button: Button,
    items: Vec<(K, String, bool)>,
    c: &Cx,
    choose: impl Fn(&mut Workspace, K, &mut Window, &mut Cx) + 'static,
) -> AnyElement {
    use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
    let owner = c.weak_entity();
    let choose = std::rc::Rc::new(choose);
    button
        .dropdown_menu(move |mut menu, _, _| {
            for (key, label, checked) in &items {
                let owner = owner.clone();
                let choose = choose.clone();
                let key = key.clone();
                menu = menu.item(
                    PopupMenuItem::new(label.clone())
                        .checked(*checked)
                        .on_click(move |_, w, c| {
                            owner
                                .update(c, |s, c| {
                                    if !s.desk.busy && !s.pending && s.desk.confirm.is_none() {
                                        choose(s, key.clone(), w, c);
                                        c.notify()
                                    }
                                })
                                .ok();
                        }),
                );
            }
            menu
        })
        .into_any_element()
}

pub fn nav(id: &'static str, label: impl Into<SharedString>, page: Page, cx: &Cx) -> Button {
    act(id, label, cx, move |s, w, c| {
        if s.desk.page == page && s.desk.book.is_none() && s.desk.replay.is_none() {
            if page == Page::Tools {
                s.desk.data["package"] = false.into();
            }
            return;
        }
        s.go(page, w, c)
    })
}
impl Workspace {
    pub fn path(&self) -> String {
        self.project
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    }
    pub fn put(&mut self, key: &str, value: impl Into<SharedString>, w: &mut Window, c: &mut Cx) {
        let input = c.new(|c| InputState::new(w, c).default_value(value));
        if key == "target" {
            self.desk
                .watchers
                .insert(key.into(), c.observe(&input, |_, _, c| c.notify()));
        }
        let command = key == "command" || key.starts_with("arg-");
        if key == "package-id" {
            self.desk.watchers.insert(
                key.into(),
                c.observe(&input, |s, input, c| {
                    if s.desk.page == Page::Tools
                        && let Some(id) = s.desk.data["verified"][0].as_str()
                        && input.read(c).value().as_ref() != id
                    {
                        s.clear_verification();
                        c.notify();
                    }
                }),
            );
        }
        let tool_field = command || key == "tool-name";
        if tool_field || key == "test-target" {
            self.desk.watchers.insert(
                key.into(),
                c.subscribe_in(&input, w, move |s, _, event, w, c| {
                    if matches!(event, TextInputEvent::Change) && s.desk.page == Page::Tools {
                        s.desk.data["output"] = Value::Null;
                        if tool_field {
                            s.sync_tool_json(w, c);
                        }
                        c.notify();
                    }
                }),
            );
        }
        if key.starts_with("case-") {
            self.desk.watchers.insert(
                key.into(),
                c.subscribe(&input, |s, _, event, c| {
                    if matches!(event, TextInputEvent::Change) {
                        s.case_changed(c)
                    }
                }),
            );
        }
        self.desk.inputs.insert(key.into(), input);
    }
    pub fn area(&mut self, key: &str, value: impl Into<SharedString>, w: &mut Window, c: &mut Cx) {
        let rows = if key == "advanced" {
            12
        } else if key.starts_with("case-") {
            6
        } else {
            5
        };
        let area = c.new(|c| TextareaState::new(w, c).rows(rows).default_value(value));
        if matches!(key, "advanced" | "signed") {
            let signed = key == "signed";
            self.desk.watchers.insert(
                key.into(),
                c.subscribe_in(&area, w, move |s, _, event, w, c| {
                    if !matches!(event, TextInputEvent::Change) {
                        return;
                    }
                    if signed && matches!(s.desk.page, Page::Catalog | Page::Tools) {
                        s.clear_verification();
                    }
                    if !signed && s.desk.page == Page::Tools {
                        s.apply_tool_json(w, c)
                    }
                    c.notify()
                }),
            );
        }
        if key.starts_with("case-") {
            self.desk.watchers.insert(
                key.into(),
                c.subscribe(&area, |s, _, event, c| {
                    if matches!(event, TextInputEvent::Change) {
                        s.case_changed(c)
                    }
                }),
            );
        }
        self.desk.areas.insert(key.into(), area);
    }
    pub(super) fn clear_case_inputs(&mut self) {
        self.desk.watchers.retain(|k, _| !k.starts_with("case-"));
        self.desk.inputs.retain(|k, _| !k.starts_with("case-"));
        self.desk.areas.retain(|k, _| !k.starts_with("case-"));
    }
    pub fn read(&self, key: &str, c: &App) -> String {
        if let Some(v) = self.desk.areas.get(key) {
            return v.read(c).value().to_string();
        }
        self.desk
            .inputs
            .get(key)
            .map(|v| v.read(c).value().to_string())
            .unwrap_or_default()
    }
    pub fn field(&self, key: &str, label: impl Into<SharedString>, c: &App) -> Div {
        let label = label.into();
        let mut el = v_flex()
            .gap_1()
            .min_w_0()
            .flex_1()
            .child(hint(label.clone(), c));
        if let Some(v) = self.desk.areas.get(key) {
            el = el.child(
                Textarea::new(v)
                    .aria_label(label)
                    .disabled(self.desk.busy || self.desk.confirm.is_some()),
            )
        } else if let Some(v) = self.desk.inputs.get(key) {
            el = el.child(Input::new(v).aria_label(label).disabled(
                self.desk.busy
                    || self.desk.confirm.is_some()
                    || (self.desk.page == Page::Tools
                        && self.desk.data["json_error"].is_string()
                        && matches!(key, "command" | "tool-name")),
            ))
        }
        el
    }
    pub fn ask(
        &mut self,
        msg: impl Into<String>,
        f: impl FnOnce(&mut Self, &mut Window, &mut Cx) + 'static,
    ) {
        self.desk.confirm = Some((Confirmation::Message(msg.into()), Box::new(f)))
    }
    pub fn call(
        &mut self,
        op: &'static str,
        data: Value,
        w: &mut Window,
        c: &mut Cx,
        done: impl FnOnce(&mut Self, Value, &mut Window, &mut Cx) + 'static,
    ) {
        if self.desk.busy || self.pending {
            return;
        }
        self.desk.busy = true;
        self.error = None;
        let data = if op == "save" {
            json!({"expected":self.desk.settings,"next":data})
        } else {
            data
        };
        c.spawn_in(w, async move |this, c| {
            let result = c.background_spawn(async move { dispatch(op, data) }).await;
            this.update_in(c, |s, w, c| {
                s.desk.busy = false;
                match result {
                    Ok(v) => {
                        if op == "save" && v != s.desk.settings {
                            s.desk.trail.retain(|visit| visit.page != Page::Plan);
                        }
                        done(s, v, w, c)
                    }
                    Err(e) => s.error = Some(format!("{e:#}")),
                }
                c.notify()
            })
            .ok();
        })
        .detach();
        c.notify();
    }
    pub fn save(&mut self, next: Value, w: &mut Window, c: &mut Cx) {
        self.call("save", next, w, c, |s, v, _, _| {
            s.desk.settings = v;
            s.desk.notice = s.locale.t("Saved", "Сохранено").into();
        })
    }
    pub fn enter(&mut self, page: Page, local: String, w: &mut Window, c: &mut Cx) {
        if self.desk.page == Page::Presets {
            self.keep_draft(c);
        }
        self.desk.watch = None;
        self.desk.notice.clear();
        self.desk.page = page;
        self.desk.replay = None;
        if self.desk.book.take().is_some() {
            self.clear_case_inputs()
        }
        self.desk.local = local;
        self.desk.data = Value::Null;
        self.error = None;
        match page {
            Page::Exclusions => self.exclusions(w, c),
            Page::Catalog => self.load_catalog(w, c),
            Page::Tools => self.init_tool(w, c),
            Page::Agents => self.watch_jobs(c),
            Page::Repository => self.check_repo(w, c),
            Page::Locations => self.locate(None, w, c),
            Page::Storage => self.init_storage(w, c),
            Page::History => self.call("history_groups", Value::Null, w, c, |s, v, _, _| {
                s.desk.data = v
            }),
            Page::Usage => self.usage(w, c),
            Page::Projects => self.prepare_projects(w, c),
            Page::Project => self.prepare_project(w, c),
            Page::Presets => {
                let name = if self.desk.settings["presets"][&self.desk.preset].is_null() {
                    "ruff-standard".into()
                } else {
                    self.desk.preset.clone()
                };
                self.edit_preset(name, w, c)
            }
            Page::Variables => {
                self.put("var", "", w, c);
                self.put("value", "", w, c)
            }
            Page::Profiles => {
                self.desk.editing_profile = None;
                self.put("profile-name", "", w, c);
                self.desk.data = json!([])
            }
            Page::Factory => self.call("factory", Value::Null, w, c, |s, v, _, _| s.desk.data = v),
            _ => {}
        }
        self.focus.focus(w, c);
        c.notify();
    }
    pub fn panel(&self, c: &Cx) -> AnyElement {
        let l = self.locale;
        let (heading, content) = match self.desk.page {
            Page::Scope => (l.t("Check settings", "Параметры проверки"), self.scope(c)),
            Page::Plan => (l.t("Execution plan", "План проверки"), self.plan(c)),
            Page::Timing => (l.t("Run details", "Итоги проверки"), self.timing(c)),
            Page::Output => (l.t("Output", "Вывод"), self.output_view(c)),
            Page::Editor => (l.t("Custom editor", "Свой редактор"), self.editor(c)),
            Page::Exclusions => (l.t("Exclusions", "Исключения"), self.excluded(c)),
            Page::Projects => (l.t("Projects", "Проекты"), self.projects(c)),
            Page::Project => (
                l.t("Project settings", "Настройки проекта"),
                self.project_config(c),
            ),
            Page::Usage => (l.t("Project data", "Данные проекта"), self.usage_view(c)),
            Page::Profiles => (l.t("Profiles", "Профили"), self.profiles(c)),
            Page::Presets => (l.t("Presets", "Пресеты"), self.presets(c)),
            Page::Factory => (
                l.t("Factory profiles", "Заводские профили"),
                self.factory(c),
            ),
            Page::Variables => (
                l.t("Command variables", "Переменные команд"),
                self.variables(c),
            ),
            Page::Levels => (l.t("Levels", "Уровни"), self.levels(c)),
            Page::Tools => (l.t("Tool editor", "Конструктор"), self.tool_editor(c)),
            Page::Catalog => (l.t("Rule catalog", "Каталог правил"), self.catalog(c)),
            Page::History => (
                l.t("History", "История"),
                if self.replay_details() {
                    div()
                } else {
                    self.history_view(c)
                },
            ),
            Page::Settings => (l.t("Appearance", "Внешний вид"), self.preferences(c)),
            Page::Locations => (l.t("Executables", "Программы"), self.locations(c)),
            Page::Agents => (l.t("Agents", "Агенты"), self.agents(c)),
            Page::Repository => ("Git", self.repository(c)),
            Page::Storage => (l.t("Storage", "Хранилище"), self.storage(c)),
            Page::Check => unreachable!(),
        };
        let scroll = match self.desk.book.as_ref() {
            Some(b) if b.editor.is_some() => "case-editor".to_owned(),
            Some(_) => "case-list".to_owned(),
            None => format!("page-{:?}", self.desk.page),
        };
        let body = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(stack().p_5().child(content))
            .overflow_y_scrollbar()
            .id(SharedString::from(scroll));
        v_flex()
            .flex_1()
            .min_h_0()
            .child(self.breadcrumbs(heading, c))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .children(self.sections(c))
                    .when(!self.replay_details(), |v| v.child(body))
                    .when_some(self.desk.replay.as_ref(), |v, p| {
                        v.child(self.replay_panel(p, c))
                    }),
            )
            .into_any_element()
    }
    pub fn messages(&self, c: &Cx) -> Div {
        let l = self.locale;
        let mut bar = v_flex().flex_shrink_0();
        if let Some((prompt, _)) = &self.desk.confirm {
            let (msg, cancel, accept) = match prompt {
                Confirmation::Message(text) => (
                    text.clone(),
                    l.t("Cancel", "Отмена"),
                    l.t("Confirm", "Подтвердить"),
                ),
                Confirmation::DiscardTest => (
                    l.t(
                        "Discard unsaved test changes?",
                        "Сбросить несохранённые изменения теста?",
                    )
                    .to_owned(),
                    l.t("Keep editing", "Продолжить правку"),
                    l.t("Discard changes", "Сбросить изменения"),
                ),
            };
            bar =
                bar.child(
                    line()
                        .px_4()
                        .py_3()
                        .bg(c.theme().muted)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .max_h_24()
                                .child(msg)
                                .overflow_y_scrollbar()
                                .id("confirmation-message"),
                        )
                        .child(Button::new("abort").label(cancel).on_click(c.listener(
                            |s, _, _, c| {
                                s.desk.confirm = None;
                                c.notify()
                            },
                        )))
                        .child(Button::new("confirm").primary().label(accept).on_click(
                            c.listener(|s, _, w, c| {
                                if let Some((_, f)) = s.desk.confirm.take() {
                                    f(s, w, c)
                                }
                                c.notify()
                            }),
                        )),
                )
        } else if let Some(e) = &self.error {
            let cancelled = matches!(e.as_str(), "cancelled" | "cancelled while queued");
            bar = bar.child(
                line()
                    .px_4()
                    .py_2()
                    .child(
                        div()
                            .flex_1()
                            .max_h_24()
                            .text_color(if cancelled {
                                c.theme().foreground
                            } else {
                                c.theme().danger
                            })
                            .child(l.label(e))
                            .overflow_y_scrollbar()
                            .id("error"),
                    )
                    .child(named(
                        act("dismiss", "×", c, |s, _, _| s.error = None),
                        l.t("Dismiss message", "Закрыть сообщение"),
                    )),
            )
        }
        bar
    }
}

#[cfg(test)]
mod dialog_tests {
    use super::Workspace;
    use gpui_kit::{AppContext, TestAppContext, WindowOptions, test::TestWindowExt};
    #[gpui_kit::test]
    async fn deleting_requires_explicit_confirmation(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (handle, workspace) = cx
            .update(|c| {
                gpui_kit::open_window(WindowOptions::default(), c, |w, c| {
                    c.new(|c| Workspace::new(None, w, c))
                })
            })
            .await
            .unwrap();
        for action in ["escape", "enter", "abort", "confirm"] {
            cx.update_window(handle, |_, w, c| {
                workspace.update(c, |s, c| {
                    s.danger(
                        "Delete Atlas?",
                        "Remove history",
                        "Delete",
                        w,
                        c,
                        |s, _, _| s.desk.notice = "Deleted".into(),
                    )
                });
                w.render_frame(c);
            })
            .unwrap();
            cx.update_window(handle, |_, w, c| {
                w.render_frame(c);
                assert!(w.try_find("confirm").is_some());
                match action {
                    "escape" | "enter" => w.press(action, c),
                    _ => w.click(action, c),
                }
                w.render_frame(c);
                assert!(w.try_find("confirm").is_none(), "{action}");
                assert_eq!(
                    workspace.read(c).desk.notice == "Deleted",
                    action == "confirm"
                );
            })
            .unwrap();
        }
    }
}
