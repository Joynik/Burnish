mod accent;
mod catalog;
mod checks;
mod desk;
mod feed;
mod history_view;
mod home;
mod inspector;
mod integrations;
mod navigation;
mod picker;
mod preferences;
mod presentation;
mod presets;
mod profiles;
mod project_list;
mod projects;
mod replay_view;
mod report_bar;
mod results;
mod review;
mod status;
mod tool_tests;
mod tools;
mod view;

use burnish::{desktop_api::dispatch, quality::Policy};
use desk::*;
use gpui_kit::component::{
    ActiveTheme, Disableable, Selectable, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    scroll::ScrollableElement,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use presentation::{display, facts, impact, quality};
use projects::{join, select};

use std::{env, fs, path::PathBuf, sync::Arc};

use anyhow::{Context as _, Result, ensure};
use burnish::{engine, history, inspection, jobs, outcome::Source, plan::Request};
use gpui_kit::{
    component::{
        input::{InputEvent as TextInputEvent, InputState},
        table::{TableEvent, TableState},
    },
    *,
};
use results::{Diagnostics, Locale, Results};
use serde_json::{Value, json};

gpui_kit::actions!(
    burnish_ui,
    [
        Back,
        PickProject,
        RunCheck,
        Search,
        FocusResults,
        Quit,
        ToggleTheme,
        ToggleLocale
    ]
);

gpui_kit::assets::icon_assets!(
    BurnishIcons,
    [
        RotateCcw,
        GitBranch,
        X,
        Pencil,
        Copy,
        Link,
        Unlink,
        Terminal,
        Sparkles,
        Square,
        CircleCheck,
        CircleMinus,
        ArrowRight
    ]
);
struct BurnishAssets;

impl AssetSource for BurnishAssets {
    fn load(&self, path: &str) -> Result<Option<std::borrow::Cow<'static, [u8]>>> {
        match BurnishIcons.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }
    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(BurnishIcons.list(path)?);
        Ok(paths)
    }
}
fn main() -> Result<()> {
    let root = engine::home()?;
    fs::create_dir_all(&root)?;
    let lock = fs::File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(root.join("desktop.lock"))?;
    lock.try_lock()
        .context("Burnish is already using this location")?;
    let project = env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|p| p.is_dir())
        .map(fs::canonicalize)
        .transpose()?;
    let editor = fs::read(root.join("editor.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({"args":["{file}:{line}:{column}"]}));
    let settings = dispatch("load", Value::Null)?;
    let legacy = accent::Accents::legacy(settings["color"].as_u64());
    let accents = accent::Accents::load(&root, legacy);
    gpui_kit::application()
        .with_assets(BurnishAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.bind_keys([
                KeyBinding::new("cmd-[", Back, None),
                KeyBinding::new("cmd-o", PickProject, None),
                KeyBinding::new("cmd-enter", RunCheck, None),
                KeyBinding::new("cmd-f", Search, None),
                KeyBinding::new("cmd-j", FocusResults, None),
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-w", Quit, None),
                KeyBinding::new("cmd-shift-l", ToggleLocale, None),
                KeyBinding::new("cmd-shift-d", ToggleTheme, None),
            ]);
            menus(Locale::default(), cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1220.), px(790.)),
                    cx,
                ))),
                window_min_size: Some(size(px(960.), px(580.))),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                window.set_window_title("Burnish");
                let workspace = cx.new(|cx| {
                    let mut s = Workspace::new(None, window, cx);
                    s.desk.settings = settings;
                    s.accents = accents.as_ref().copied().unwrap_or(legacy);
                    s.put("editor-path", string(&editor["program"]), window, cx);
                    s.put("editor-args", editor["args"].to_string(), window, cx);
                    s.desk.editor = editor;
                    s.apply_theme(window, cx);
                    if let Some(l) = Locale::OPTIONS
                        .into_iter()
                        .find(|l| s.desk.settings["language"] == l.language())
                    {
                        s.set_language(l, window, cx)
                    }
                    s.desk.persistent = true;
                    if let Some(path) = project.or_else(|| {
                        keys(&s.desk.settings["projects"])
                            .first()
                            .map(PathBuf::from)
                    }) {
                        s.choose(path, window, cx)
                    }
                    if let Err(err) = accents.as_ref() {
                        s.error = Some(format!(
                            "{} · {err}",
                            s.locale
                                .t("Cannot load accents", "Не удалось загрузить цвета")
                        ));
                    }
                    s
                });
                let owner = workspace.downgrade();
                window.on_window_should_close(cx, move |_, cx| {
                    owner
                        .update(cx, |this, cx| this.can_close(cx))
                        .unwrap_or(true)
                });
                workspace
            })
            .detach_and_log_err(cx);
        });
    Ok(())
}

fn menus(l: Locale, cx: &App) {
    cx.set_menus([Menu::new("Burnish").items([
        MenuItem::action(l.t("Open folder…", "Открыть папку…"), PickProject),
        MenuItem::action(l.t("Run check", "Запустить проверку"), RunCheck),
        MenuItem::action(l.t("Find", "Найти"), Search),
        MenuItem::action(l.t("Focus results", "К результатам"), FocusResults),
        MenuItem::separator(),
        MenuItem::action(l.t("Switch theme", "Сменить тему"), ToggleTheme),
        MenuItem::action(l.t("Русский", "English"), ToggleLocale),
        MenuItem::separator(),
        MenuItem::action(l.t("Quit Burnish", "Завершить Burnish"), Quit),
    ])]);
}

enum CheckEvent {
    Queued(i64),
    Step(status::Live),
}

struct Workspace {
    desk: Desk,
    accents: accent::Accents,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    logo: Arc<Image>,
    project: Option<PathBuf>,
    level: &'static str,
    locale: Locale,
    input: Entity<InputState>,
    table: Entity<TableState<Diagnostics>>,
    _subscriptions: Vec<Subscription>,
    pending: bool,
    generation: u64,
    job: Option<i64>,
    progress: Option<status::Live>,
    error: Option<String>,
    detail: Option<Result<Value, String>>,
    inspection: Option<Task<()>>,
    copied: bool,
}

impl Workspace {
    fn new(project: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Rule, message, file…"));
        let table = cx.new(|cx| {
            TableState::new(Diagnostics::default(), window, cx)
                .row_selectable(true)
                .col_selectable(false)
                .sortable(true)
        });
        let search = cx.subscribe_in(&input, window, |this: &mut Self, input, event, _, cx| {
            if matches!(event, TextInputEvent::Change) {
                let query = input.read(cx).value().trim().to_lowercase();
                this.filter(|d| d.query = query, cx);
            }
        });
        let selection = cx.subscribe(&table, |this: &mut Self, _, event, cx| {
            if let TableEvent::SelectRow(i) = event {
                this.scroll.scroll_to_item(*i, ScrollStrategy::Nearest);
                this.inspect(cx);
            }
        });
        let mut s = Self {
            desk: Desk::new(),
            accents: accent::Accents::default(),
            scroll: UniformListScrollHandle::new(),
            focus,
            project,
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../assets/icons/icon.png").to_vec(),
            )),
            level: "standard",
            locale: Locale::default(),
            input,
            table,
            _subscriptions: vec![search, selection],
            pending: false,
            generation: 0,
            job: None,
            progress: None,
            error: None,
            detail: None,
            inspection: None,
            copied: false,
        };
        s.init_options(window, cx);
        s
    }

    fn can_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.pending || self.desk.busy {
            self.error = Some(
                self.locale
                    .t(
                        "Cancel the check or wait for it to finish.",
                        "Отмените проверку или дождитесь завершения.",
                    )
                    .into(),
            );
            cx.notify();
            return false;
        }
        if self.desk.book.as_ref().is_some_and(|b| b.dirty()) {
            if self.desk.confirm.is_none() {
                self.confirm_case_discard(cx, |_, _, c| c.quit());
            }
            return false;
        }
        true
    }

    fn pick(&mut self, _: &PickProject, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.desk.busy || self.desk.confirm.is_some() {
            return;
        }
        self.browse(None, window, cx)
    }
    fn browse(&mut self, kind: Option<&'static str>, window: &mut Window, cx: &mut Cx) {
        let targets = kind == Some("targets");
        let project = self.project.clone();
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: targets,
            directories: true,
            multiple: targets,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let picked = picker.await.map_err(anyhow::Error::from).and_then(|r| r);
            this.update_in(cx, |this, window, cx| {
                if this.pending || this.desk.busy || this.desk.confirm.is_some() {
                    return;
                }
                match picked {
                    Ok(Some(paths)) if targets => {
                        if this.desk.page == Page::Scope
                            && this.project == project
                            && this.desk.options["scope"] == "files"
                        {
                            this.add_paths(paths);
                            cx.notify();
                        }
                    }
                    Ok(Some(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            match kind {
                                None => this.choose(path, window, cx),
                                Some(k) => this.folder(k, path.display().to_string(), window, cx),
                            }
                        }
                    }
                    Err(e) => {
                        this.error = Some(e.to_string());
                        cx.notify();
                    }
                    Ok(None) => {}
                }
            })
            .ok();
        })
        .detach();
    }

    fn choose(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.desk.busy || self.desk.confirm.is_some() {
            return;
        }
        match path.canonicalize() {
            Ok(path) if path.is_dir() => {
                if self.desk.book.as_ref().is_some_and(|b| b.dirty()) {
                    self.confirm_case_discard(cx, move |s, w, c| s.choose(path, w, c));
                    return;
                }
                self.project = Some(path);
                self.reset(window, cx);
                self.init_options(window, cx);
                self.go(Page::Check, window, cx);
                let path = self.path();
                if self.desk.settings["projects"][&path].is_null()
                    && self.desk.persistent
                    && self.project.as_ref() != Some(&view::example())
                {
                    self.call("languages",json!(path),window,cx,move|s,langs,w,c|{
                        let mut next=s.desk.settings.clone();
                        next["projects"][&path]=json!({"languages":langs,"paths":{},"runners":{},"variables":{},"levels":{},"profiles":{}});
                        s.save(next,w,c);
                    })
                }
            }
            _ => {
                self.error = Some(
                    self.locale
                        .t("Folder unavailable.", "Папка недоступна.")
                        .into(),
                )
            }
        }
        cx.notify();
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.page == Page::Plan {
            self.desk.page = Page::Check;
        }
        self.desk.trail.retain(|v| !v.page.run_specific());
        self.generation += 1;
        if self.desk.page == Page::Check {
            self.desk.watch = None;
            self.desk.data = Value::Null;
        }
        self.copied = false;
        self.desk.meta = Value::Null;
        self.desk.notice.clear();
        self.inspection = None;
        self.detail = None;
        self.error = None;
        self.job = None;
        self.progress = None;
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.table.update(cx, |table, cx| {
            table.delegate_mut().reset();
            table.delegate_mut().locale = self.locale;
            table.clear_selection(cx);
            table.refresh(cx);
            cx.notify();
        });
    }

    fn check(&mut self, _: &RunCheck, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.book.is_some() {
            self.test_shortcut(window, cx);
            return;
        }
        if self.pending || self.desk.busy || self.desk.confirm.is_some() {
            return;
        }
        if self.desk.replay.is_some() {
            self.start_replay(window, cx);
            return;
        }
        if self.project.is_none() {
            return;
        }
        let data = match self.request(cx) {
            Ok(v) => v,
            Err(e) => {
                self.error = Some(e.to_string());
                cx.notify();
                return;
            }
        };
        self.launch(data, None, window, cx)
    }

    fn launch(
        &mut self,
        data: Value,
        replay: Option<(burnish::replay::Preview, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.go(Page::Check, window, cx);
        self.reset(window, cx);
        self.pending = true;
        let (send, receive) = std::sync::mpsc::channel();
        self.poll(receive, cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let registered = |id| {
                        let _ = send.send(CheckEvent::Queued(id));
                    };
                    let progress = |snapshot: engine::Progress<'_>| {
                        let _ = send.send(CheckEvent::Step(status::Live::from(snapshot)));
                    };
                    if let Some((preview, confirmed)) = replay {
                        let run =
                            preview.execute(confirmed, Source::Desktop, registered, &progress)?;
                        review::collect(run, preview.request().policy.clone())
                    } else {
                        let mut request: Request = serde_json::from_value(data)?;
                        let policy = request.policy.clone();
                        policy.prepare(&mut request)?;
                        let run = engine::execute_tracked(
                            &request,
                            Source::Desktop,
                            registered,
                            &progress,
                        )?;
                        review::collect(run, policy)
                    }
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.pending = false;
                this.job = None;
                this.progress = None;
                this.error = None;
                match result {
                    Ok((results, meta)) => {
                        this.desk.meta = meta;
                        this.filter(|d| d.run = Some(Arc::new(results)), cx);
                        this.focus_results(&FocusResults, window, cx);
                    }
                    Err(e) => this.error = Some(format!("{e:#}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn poll(&self, events: std::sync::mpsc::Receiver<CheckEvent>, cx: &mut Context<Self>) {
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
                if !this
                    .update(cx, |s, c| {
                        if !s.pending || s.generation != generation {
                            return false;
                        }
                        for event in events.try_iter() {
                            match event {
                                CheckEvent::Queued(id) => s.job = Some(id),
                                CheckEvent::Step(step) => s.progress = Some(step),
                            }
                            c.notify()
                        }
                        true
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.job.take() else {
            return;
        };
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            if let Err(err) = cx.background_spawn(async move { jobs::cancel(id) }).await {
                this.update(cx, |this, cx| {
                    if this.pending && this.generation == generation {
                        this.job = Some(id);
                        this.error = Some(err.to_string());
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn filter(&mut self, update: impl FnOnce(&mut Diagnostics), cx: &mut Context<Self>) {
        self.inspection = None;
        self.detail = None;
        self.table.update(cx, |table, cx| {
            update(table.delegate_mut());
            table.delegate_mut().invalidate_grid();
            results::refresh(table, cx);
        });
        cx.notify();
    }

    fn selected<'a>(&self, cx: &'a App) -> Option<(i64, usize, &'a burnish::diagnostics::Finding)> {
        let table = self.table.read(cx);
        let d = table.delegate();
        let (number, f) = d.row(table.selected_row()?)?;
        Some((d.run.as_ref()?.id, number, f))
    }

    fn open_editor(&mut self, id: i64, number: usize, name: &'static str, cx: &mut Context<Self>) {
        let mut config = json!({"name":name,"args":[],"program":""});
        if name == "custom" {
            config["program"] = json!(self.read("editor-path", cx));
            match serde_json::from_str::<Vec<String>>(&self.read("editor-args", cx)) {
                Ok(args) => config["args"] = json!(args),
                Err(e) => {
                    self.error = Some(e.to_string());
                    cx.notify();
                    return;
                }
            }
            self.ask(
                format!(
                    "{} {} {}?",
                    self.locale.t("Run", "Запустить"),
                    config["program"],
                    config["args"]
                ),
                move |s, _, c| s.launch_editor(id, number, name, config, c),
            );
            return;
        }
        self.launch_editor(id, number, name, config, cx)
    }
    fn launch_editor(
        &mut self,
        id: i64,
        number: usize,
        name: &'static str,
        config: Value,
        cx: &mut Context<Self>,
    ) {
        let mut prefs = self.desk.editor.clone();
        if name == "custom" {
            prefs = config.clone()
        } else {
            prefs["name"] = name.into()
        }
        self.desk.busy = true;
        cx.spawn(async move |this, c| {
            let result = c
                .background_spawn(async move {
                    dispatch(
                        "open_editor",
                        json!({"id":id,"number":number,"editor":config}),
                    )?;
                    fs::write(
                        engine::home()?.join("editor.json"),
                        serde_json::to_vec(&prefs)?,
                    )?;
                    Ok::<Value, anyhow::Error>(prefs)
                })
                .await;
            this.update(c, |s, c| {
                s.desk.busy = false;
                match result {
                    Ok(v) => {
                        s.desk.editor = v;
                        if s.desk.page == Page::Editor {
                            s.desk.trail.pop();
                        }
                        s.desk.page = Page::Check
                    }
                    Err(e) => s.error = Some(format!("{e:#}")),
                }
                c.notify()
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
    fn inspect(&mut self, cx: &mut Context<Self>) {
        self.detail = None;
        self.copied = false;
        self.inspection = None;
        cx.notify();
        let Some((id, number, _)) = self.selected(cx) else {
            return;
        };
        let lang = self.locale.language();
        self.inspection = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    inspection::inspect(&*history::connection()?, id, number, lang)
                })
                .await;
            this.update(cx, |this, cx| {
                if this.selected(cx).map(|(i, n, _)| (i, n)) == Some((id, number))
                    && this.locale.language() == lang
                {
                    this.detail = Some(result.map_err(|e| format!("{e:#}")));
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn focus_results(&self, _: &FocusResults, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.page != Page::Check || self.desk.confirm.is_some() {
            return;
        }
        if self.desk.grid && self.table.read(cx).delegate().count() > 0 {
            self.table.read(cx).focus_handle(cx).focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
    }

    fn language(&mut self, _: &ToggleLocale, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.busy || self.pending || self.desk.confirm.is_some() {
            return;
        }
        self.set_language(self.locale.next(), window, cx)
    }

    fn set_language(&mut self, l: Locale, window: &mut Window, cx: &mut Cx) {
        if l == self.locale {
            return;
        }
        self.locale = l;
        self.localize_project_search(window, cx);
        gpui_kit::component::set_locale(l.language());
        menus(l, cx);
        self.input.update(cx, |input, cx| {
            input.set_placeholder(
                l.t("Rule, message, file…", "Правило, сообщение, файл…"),
                window,
                cx,
            )
        });
        self.table.update(cx, |table, cx| {
            table.delegate_mut().locale = l;
            table.refresh(cx);
            cx.notify();
        });
        self.inspect(cx);
        if self.desk.persistent {
            let mut next = self.desk.settings.clone();
            next["language"] = l.language().into();
            self.save(next, window, cx)
        }
    }
}

#[cfg(test)]
mod ui_tests {
    use super::Workspace;
    use gpui_kit::{
        AppContext, Bounds, TestAppContext, WindowBounds, WindowOptions, px, size,
        test::TestWindowExt,
    };

    #[gpui_kit::test]
    async fn welcome_requires_a_project_and_switches_language(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (handle, workspace) = cx
            .update(|cx| {
                gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            Default::default(),
                            size(px(960.), px(580.)),
                        ))),
                        ..Default::default()
                    },
                    cx,
                    |window, cx| cx.new(|cx| Workspace::new(None, window, cx)),
                )
            })
            .await
            .expect("open test window");
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("check").label(), Some("Run check"));
            window.click("check", cx);
            assert!(!workspace.read(cx).pending);
            window.click("language", cx);
            assert_eq!(window.find("check").label(), Some("Проверить"));
            assert_eq!(window.find("example").label(), Some("Проверить пример"));
            assert!(window.find("open").bounds().right() <= window.find("light").bounds().left());
            window.click("language", cx);
            assert_eq!(window.find("example").label(), Some("Check example"));
        })
        .unwrap();
    }
}

#[cfg(test)]
async fn with_test_workspace(
    cx: &mut gpui_kit::TestAppContext,
    test: impl FnOnce(Entity<Workspace>, &mut Window, &mut App),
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
    cx.update_window(handle, |_, w, c| test(workspace, w, c))
        .unwrap();
}

#[cfg(test)]
mod request_tests {
    use super::{Policy, Request, Value, Workspace, json};
    use gpui_kit::{AppContext, TestAppContext, WindowOptions};
    #[gpui_kit::test]
    async fn check_request_matches_scope_and_policy(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (handle, s) = cx
            .update(|cx| {
                gpui_kit::open_window(WindowOptions::default(), cx, |w, c| {
                    c.new(|c| Workspace::new(None, w, c))
                })
            })
            .await
            .unwrap();
        cx.update_window(handle, |_, w, c| {
            s.update(c, |s, c| {
                s.put("target", " a.rs, b.rs ,", w, c);
                s.desk.options["lang"] = json!(["python", "rust"]);
                let r = s.request(c).unwrap();
                assert_eq!(r["lang"], "python,rust");
                assert_eq!(r["path"], json!(["a.rs", "b.rs"]));
                s.desk.options["scope"] = json!("since");
                s.desk.options["profile"] = json!("rust-light");
                s.desk.options["gate"] = json!("strict");
                let r = s.request(c).unwrap();
                assert_eq!(r["path"], json!([]));
                assert_eq!(r["lang"], Value::Null);
                assert_eq!(r["git"]["since"], "HEAD");
                assert_eq!(r["git"]["review"], true);
                let mut req: Request = serde_json::from_value(r.clone()).unwrap();
                let policy: Policy = serde_json::from_value(r["policy"].clone()).unwrap();
                policy.prepare(&mut req).unwrap();
                s.put("errors", "-1", w, c);
                assert!(s.request(c).is_err());
            })
        })
        .unwrap();
    }
}

#[cfg(test)]
mod navigation_tests {
    use super::{AppContext, Page, WindowOptions, Workspace};
    use gpui_kit::{TestAppContext, test::TestWindowExt};
    #[gpui_kit::test]
    async fn back_only_restores_a_matching_plan(cx: &mut TestAppContext) {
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
                s.go(Page::Plan, w, c);
                s.desk.data = serde_json::json!({"op":"doctor"});
                s.go(Page::Scope, w, c);
                s.back(w, c);
                assert_eq!(s.desk.page, Page::Plan);
                s.go(Page::Scope, w, c);
                s.put("target", "src/main.rs", w, c);
                s.back(w, c);
                assert_eq!(s.desk.page, Page::Check);
                assert!(s.desk.data["op"].is_null());
            })
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn changing_project_discards_the_previous_doctor_plan(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (handle, workspace) = cx
            .update(|c| {
                gpui_kit::open_window(WindowOptions::default(), c, |w, c| {
                    c.new(|c| Workspace::new(None, w, c))
                })
            })
            .await
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        cx.update_window(handle, |_, w, c| {
            workspace.update(c, |s, c| {
                s.go(Page::Plan, w, c);
                s.desk.data = serde_json::json!({"op":"doctor","project":"previous"});
                s.choose(dir.path().into(), w, c);
                s.back(w, c);
                assert_eq!(s.desk.page, Page::Check);
                assert!(s.desk.data["op"].is_null());
            })
        })
        .unwrap();
    }
    #[gpui_kit::test]
    async fn project_navigation_cannot_leak_local_overrides_into_tools(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (handle, workspace) = cx
            .update(|c| {
                gpui_kit::open_window(WindowOptions::default(), c, |w, c| {
                    c.new(|c| Workspace::new(None, w, c))
                })
            })
            .await
            .unwrap();
        cx.update_window(handle,|_,w,c|workspace.update(c,|s,c|{
            s.desk.settings=serde_json::json!({"projects":{"/test":{"variables":{"key":"project"}}},"variables":{"key":"global"}});
            s.visit(Page::Project,"/test".into(),w,c);
            s.go(Page::Variables,w,c);
            assert_eq!(s.section(),Page::Projects);
            assert_eq!(s.scoped()["variables"]["key"],"project");
            s.go(Page::Presets,w,c);
            s.go(Page::Variables,w,c);
            assert_eq!(s.section(),Page::Presets);
            assert_eq!(s.scoped()["variables"]["key"],"global");
            s.back(w,c);
            s.back(w,c);
            assert_eq!(s.scoped()["variables"]["key"],"project");
            s.go(Page::Settings,w,c);
            s.desk.settings["projects"]=serde_json::json!({});
            s.back(w,c);
            assert_eq!(s.desk.page,Page::Check);
        })).unwrap();
    }

    #[gpui_kit::test]
    async fn appearance_selects_current_values_and_uses_brand_accent_by_default(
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
            w.render_frame(c);
            assert_eq!(workspace.read(c).accents, super::accent::Accents::default());
            w.click("settings", c);
            w.click("pref-dark", c);
            assert_eq!(w.find("theme").label(), Some("Dark"));
            w.click("accent-dark", c);
            w.click("input-state", c);
            w.press("cmd-a", c);
            w.input("#16CFBD", c);
            w.click("accent-apply", c);
            assert_eq!(workspace.read(c).accents.dark, 0x16cfbd);
            w.click("pref-light", c);
            assert_eq!(w.find("theme").label(), Some("Light"));
            assert_eq!(workspace.read(c).accents.dark, 0x16cfbd);
            assert_eq!(
                workspace.read(c).accents.light,
                super::accent::DEFAULT_ACCENT
            );
            w.click("accent-dark", c);
            w.click("accent-reset", c);
            w.click("accent-cancel", c);
            assert_eq!(workspace.read(c).accents.dark, 0x16cfbd);
            w.click("accent-dark", c);
            w.click("input-state", c);
            w.press("cmd-a", c);
            w.input("#NOTHEX", c);
            w.click("accent-apply", c);
            assert_eq!(workspace.read(c).accents.dark, 0x16cfbd);
            w.click("accent-reset", c);
            w.click("accent-apply", c);
            assert_eq!(workspace.read(c).accents, super::accent::Accents::default());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    async fn sidebar_back_restores_the_previous_section_and_language(cx: &mut TestAppContext) {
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
            w.render_frame(c);
            assert_eq!(w.find("language").label(), Some("EN"));
            w.click("settings", c);
            w.click("language", c);
            assert_eq!(w.find("language").label(), Some("RU"));
            assert_eq!(w.find("pref-language").label(), Some("Русский"));
            w.click("tools", c);
            w.click("profiles", c);
            w.click("back", c);
            assert_eq!(workspace.read(c).desk.page, Page::Presets);
            w.click("back", c);
            assert_eq!(workspace.read(c).desk.page, Page::Settings);
            w.click("back", c);
            assert_eq!(workspace.read(c).desk.page, Page::Check);
        })
        .unwrap();
    }
}
