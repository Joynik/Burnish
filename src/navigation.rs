use super::*;
use gpui_kit::component::{Icon, IconName};

pub struct Visit {
    pub page: Page,
    local: String,
    snapshot: Value,
    plan_request: Option<Value>,
}

impl Page {
    pub fn run_specific(self) -> bool {
        matches!(
            self,
            Self::Timing | Self::Exclusions | Self::Output | Self::Editor | Self::Plan
        )
    }

    fn root(self, local: bool) -> Page {
        use Page::*;
        match self {
            Project | Usage => Projects,
            Levels | Variables | Profiles if local => Projects,
            Levels | Variables | Profiles | Presets | Catalog | Factory | Tools => Presets,
            Locations | Storage | Repository => Settings,
            Scope | Plan | Timing | Output | Exclusions | Editor => Check,
            page => page,
        }
    }
}

impl Workspace {
    pub fn section(&self) -> Page {
        self.desk.page.root(!self.desk.local.is_empty())
    }

    pub fn go(&mut self, page: Page, w: &mut Window, c: &mut Cx) {
        let local = if page != Page::Projects && page.root(true) == Page::Projects {
            self.desk.local.clone()
        } else {
            String::new()
        };
        self.visit(page, local, w, c)
    }

    pub fn visit(&mut self, page: Page, local: String, w: &mut Window, c: &mut Cx) {
        if self.desk.book.as_ref().is_some_and(|b| b.dirty()) {
            self.confirm_case_discard(c, move |s, w, c| s.visit(page, local, w, c));
            return;
        }
        if page == Page::Tools && self.desk.page == page && self.desk.book.is_some() {
            self.desk.book = None;
            self.finish_test_navigation(w, c);
            return;
        }
        let plan_request = if self.desk.page == Page::Plan {
            self.request(c).ok()
        } else {
            None
        };
        let d = &mut self.desk;
        if (page != d.page || local != d.local)
            && (!d.page.run_specific() || d.page == Page::Plan || !d.meta.is_null())
        {
            if d.trail.len() >= 32 {
                d.trail.remove(0);
            }
            d.trail.push(Visit {
                page: d.page,
                plan_request,
                local: d.local.clone(),
                snapshot: if matches!(d.page, Page::Plan | Page::Output) {
                    std::mem::take(&mut d.data)
                } else {
                    Value::Null
                },
            });
        }
        self.enter(page, local, w, c);
    }

    pub fn back(&mut self, w: &mut Window, c: &mut Cx) {
        if self.pending || self.desk.busy || self.desk.confirm.is_some() {
            return;
        }
        if self.desk.book.is_some() {
            self.back_tests(w, c);
            return;
        }
        if let Some(p) = self.desk.replay.as_mut() {
            if p.details {
                p.details = false;
            } else {
                self.desk.replay = None;
            }
            c.notify();
            return;
        }
        if self.desk.page == Page::Tools && self.desk.data["package"] == true {
            self.desk.data["package"] = false.into();
            c.notify();
            return;
        }
        while let Some(v) = self.desk.trail.pop() {
            if v.page == Page::Plan
                && (v.plan_request.is_none() || v.plan_request != self.request(c).ok())
            {
                continue;
            }
            if !v.local.is_empty() && self.desk.settings["projects"][&v.local].is_null() {
                continue;
            }
            if v.page == self.desk.page && v.local == self.desk.local {
                continue;
            }
            self.enter(v.page, v.local, w, c);
            if !v.snapshot.is_null() {
                self.desk.data = v.snapshot;
            }
            return;
        }
        if self.desk.page != Page::Check {
            self.enter(Page::Check, String::new(), w, c);
        }
    }

    pub fn previous(&self, c: &Cx) -> Button {
        let label = self.locale.t("Back", "Назад");
        Button::new("back")
            .ghost()
            .icon(IconName::ArrowLeft)
            .accessibility_label(label)
            .tooltip(format!("{label}   ⌘["))
            .disabled(self.pending || self.desk.busy || self.desk.confirm.is_some())
            .on_click(c.listener(|s, _, w, c| s.back(w, c)))
    }

    fn group_name(&self) -> &'static str {
        let l = self.locale;
        match self.section() {
            Page::Projects => l.t("Projects", "Проекты"),
            Page::Settings => l.t("Settings", "Настройки"),
            Page::Presets => l.t("Tools", "Инструменты"),
            Page::History => l.t("History", "История"),
            Page::Agents => l.t("Agents", "Агенты"),
            _ => l.t("Checks", "Проверки"),
        }
    }

    pub fn breadcrumbs(&self, heading: &'static str, c: &Cx) -> Div {
        let root = self.section();
        let name = self.group_name();
        let mut bar = h_flex()
            .gap_2()
            .px_4()
            .h(px(64.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(c.theme().border)
            .child(self.previous(c));
        let separator = || {
            Icon::new(IconName::ChevronRight)
                .small()
                .text_color(c.theme().muted_foreground)
        };
        if name != heading {
            bar = bar
                .child(
                    nav("group", name, root, c)
                        .ghost()
                        .text_color(c.theme().muted_foreground),
                )
                .child(separator());
        }
        if !self.desk.local.is_empty() {
            let name = self
                .desk
                .local
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_string();
            bar = bar
                .child(
                    nav("project-crumb", name, Page::Project, c)
                        .ghost()
                        .max_w_48()
                        .tooltip(self.desk.local.clone()),
                )
                .child(separator());
        }
        bar.child(title(heading))
            .child(div().flex_1())
            .when(!matches!(self.desk.page, Page::Scope | Page::Plan), |bar| {
                bar.child(self.quick_settings(c))
            })
    }

    pub fn sections(&self, c: &Cx) -> Option<Div> {
        use IconName as I;
        use Page::*;
        let l = self.locale;
        let items = match self.section() {
            Settings => vec![
                (
                    "appearance",
                    Settings,
                    I::Palette,
                    l.t("Appearance", "Внешний вид"),
                ),
                (
                    "locations",
                    Locations,
                    I::SquareTerminal,
                    l.t("Executables", "Программы"),
                ),
                (
                    "storage",
                    Storage,
                    I::HardDrive,
                    l.t("Storage", "Хранилище"),
                ),
                ("repository", Repository, I::Github, "Git"),
            ],
            Presets => vec![
                ("presets", Presets, I::FileText, l.t("Presets", "Пресеты")),
                (
                    "profiles",
                    Profiles,
                    I::CircleUser,
                    l.t("Profiles", "Профили"),
                ),
                ("levels", Levels, I::Settings2, l.t("Levels", "Уровни")),
                (
                    "vars",
                    Variables,
                    I::SquareTerminal,
                    l.t("Variables", "Переменные"),
                ),
                (
                    "tools-editor",
                    Tools,
                    I::Cpu,
                    l.t("Tool editor", "Конструктор"),
                ),
                (
                    "factory",
                    Factory,
                    I::BookOpen,
                    l.t("Factory profiles", "Заводские"),
                ),
            ],
            Projects if !self.desk.local.is_empty() => vec![
                (
                    "local-project",
                    Project,
                    I::Folder,
                    l.t("Project", "Проект"),
                ),
                (
                    "local-profiles",
                    Profiles,
                    I::CircleUser,
                    l.t("Profiles", "Профили"),
                ),
                (
                    "local-levels",
                    Levels,
                    I::Settings2,
                    l.t("Levels", "Уровни"),
                ),
                (
                    "local-vars",
                    Variables,
                    I::SquareTerminal,
                    l.t("Variables", "Переменные"),
                ),
                (
                    "usage",
                    Usage,
                    I::HardDrive,
                    l.t("Project data", "Данные проекта"),
                ),
            ],
            _ => return None,
        };
        Some(
            v_flex()
                .h_full()
                .flex_shrink_0()
                .w(px(196.))
                .px_3()
                .py_5()
                .gap_1()
                .border_r_1()
                .border_color(c.theme().border)
                .bg(c.theme().sidebar.opacity(0.5))
                .children(items.into_iter().map(|(id, page, icon, label)| {
                    let current =
                        self.desk.page == page || (self.desk.page == Catalog && page == Presets);
                    nav(id, label, page, c)
                        .ghost()
                        .icon(icon)
                        .child(div().flex_1())
                        .h_9()
                        .w_full()
                        .selected(current)
                        .when(current, |b| {
                            b.bg(c.theme().primary.opacity(0.16))
                                .text_color(c.theme().primary)
                        })
                })),
        )
    }
}
