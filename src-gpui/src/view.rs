use super::*;
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, IconName, Selectable, Sizable, Theme, ThemeMode,
    button::{Button, ButtonVariants},
    h_flex, h_resizable,
    input::Input,
    menu::{DropdownMenu, PopupMenuItem},
    resizable_panel,
    scroll::ScrollableElement,
    table::DataTable,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder;

pub(super) fn example() -> PathBuf {
    let bundled = env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.join("Resources/Example")));
    bundled.filter(|p| p.is_dir()).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/comparison/Example")
    })
}

pub(super) const LOGO_RED: usize = 1;
pub(super) fn swatch(dark: bool, index: usize) -> Hsla {
    let palette = if dark {
        [0x8588ff, 0xf43206, 0x16cfbd, 0xffa81a]
    } else {
        [0x5445e7, 0xf43206, 0x007872, 0xb65500]
    };
    rgb(palette[index]).into()
}

impl Workspace {
    pub(super) fn accent(&self) -> usize {
        self.desk.settings["color"]
            .as_u64()
            .filter(|&i| i < 4)
            .map_or(LOGO_RED, |i| i as usize)
    }
    pub(super) fn apply_theme(&self, w: &mut Window, c: &mut Cx) {
        let dark = self.desk.settings["dark"] == true;
        let i = self.accent();
        Theme::change(
            if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            Some(w),
            c,
        );
        Theme::update(c, |t| {
            let colors = &mut t.colors;
            // Use a lighter or darker shade for small text on a neutral surface.
            colors.primary = if i == LOGO_RED {
                rgb(if dark { 0xff6949 } else { 0xc12804 }).into()
            } else {
                swatch(dark, i)
            };
            colors.primary_foreground = rgb(if dark { 0x14141c } else { 0xffffff }).into();
            colors.background = rgb(if dark { 0x191921 } else { 0xfffefd }).into();
            colors.sidebar = rgb(if dark { 0x22222d } else { 0xf5f5f9 }).into();
            colors.accent = colors.primary.opacity(0.12);
            colors.ring = colors.primary;
            colors.table = colors.background;
            colors.table_head = colors.sidebar;
            colors.table_head_foreground = rgb(if dark { 0xcecedb } else { 0x535362 }).into();
            colors.table_active = colors.primary.opacity(0.13);
            colors.table_active_border = colors.primary.opacity(0.45);
            colors.table_hover = colors.primary.opacity(0.07);
            colors.table_row_border = colors.border.opacity(0.65);
        });
    }
    pub(super) fn theme(&mut self, _: &ToggleTheme, w: &mut Window, c: &mut Cx) {
        if self.desk.busy || self.pending || self.desk.confirm.is_some() {
            return;
        }
        self.desk.settings["dark"] = json!(!c.theme().is_dark());
        self.apply_theme(w, c);
        if self.desk.persistent {
            self.save(self.desk.settings.clone(), w, c)
        }
        c.notify();
    }
    fn rail(&self, c: &Cx) -> Div {
        let l = self.locale;
        v_flex()
            .h_full()
            .w_16()
            .flex_shrink_0()
            .border_r_1()
            .border_color(c.theme().border)
            .items_center()
            .py_4()
            .gap_3()
            .bg(c.theme().sidebar)
            .child(img(self.logo.clone()).size_9())
            .child(div().h_3())
            .child(self.destination(
                "checks",
                l.t("Checks", "Проверки"),
                Page::Check,
                IconName::Play,
                c,
            ))
            .child(self.destination(
                "projects",
                l.t("Projects", "Проекты"),
                Page::Projects,
                IconName::Folder,
                c,
            ))
            .child(self.destination(
                "tools",
                l.t("Tools", "Инструменты"),
                Page::Presets,
                IconName::Settings2,
                c,
            ))
            .child(self.destination(
                "history",
                l.t("History", "История"),
                Page::History,
                IconName::Calendar,
                c,
            ))
            .child(div().flex_1())
            .child(self.destination(
                "agent-links",
                l.t("Agents", "Агенты"),
                Page::Agents,
                IconName::Bot,
                c,
            ))
            .child(self.destination(
                "settings",
                l.t("Settings", "Настройки"),
                Page::Settings,
                IconName::Settings,
                c,
            ))
    }
    fn destination(
        &self,
        id: &'static str,
        label: &'static str,
        page: Page,
        icon: IconName,
        c: &Cx,
    ) -> Button {
        Button::new(id)
            .ghost()
            .icon(icon)
            .tooltip(label)
            .accessibility_label(label)
            .when(self.section() == page, |b| {
                b.custom(
                    gpui_kit::component::button::ButtonCustomVariant::new(c)
                        .color(c.theme().primary)
                        .foreground(c.theme().primary)
                        .hover(c.theme().accent),
                )
            })
            .disabled(self.pending || self.desk.busy || self.desk.confirm.is_some())
            .on_click(c.listener(move |s, _, w, c| s.go(page, w, c)))
    }
    fn toolbar(&self, cx: &Context<Self>) -> impl IntoElement {
        let l = self.locale;
        let summary = self.scope_summary(cx);
        let name = self
            .project
            .as_deref()
            .map(|p| {
                p.file_name()
                    .unwrap_or(p.as_os_str())
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_else(|| l.t("No project selected", "Проект не выбран").into());
        h_flex()
            .px_4()
            .py_3()
            .gap_2()
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(
                !self.desk.trail.is_empty() && self.desk.page == Page::Check,
                |bar| bar.child(self.previous(cx)),
            )
            .child(
                Button::new("open")
                    .outline()
                    .icon(IconName::FolderOpen)
                    .label(l.t("Open…", "Открыть…"))
                    .tooltip(
                        self.project
                            .as_ref()
                            .map(|p| format!("{}  ·  ⌘O", p.display()))
                            .unwrap_or_else(|| "⌘O".into()),
                    )
                    .disabled(self.pending || self.desk.busy || self.desk.confirm.is_some())
                    .on_click(cx.listener(|this, _, w, cx| this.pick(&PickProject, w, cx))),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .truncate()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .when(!summary.is_empty(), |v| {
                        v.child(
                            hint(summary, cx)
                                .text_xs()
                                .truncate()
                                .text_color(cx.theme().primary),
                        )
                    }),
            )
            .child(
                h_flex()
                    .gap(px(3.))
                    .p_1()
                    .rounded_xl()
                    .flex_shrink_0()
                    .bg(if cx.theme().is_dark() {
                        rgb(0x111118)
                    } else {
                        rgb(0xeeeef4)
                    })
                    .children(["light", "standard", "strict"].map(|level| {
                        Button::new(level)
                            .ghost()
                            .small()
                            .label(l.level(level))
                            .h(px(34.))
                            .px_4()
                            .rounded_lg()
                            .selected(level == self.level)
                            .when(level == self.level, |b| {
                                b.bg(swatch(cx.theme().is_dark(), self.accent()))
                                    .text_color(if self.accent() == LOGO_RED {
                                        rgb(0x0c0908).into()
                                    } else {
                                        cx.theme().primary_foreground
                                    })
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .disabled(self.pending || self.desk.busy || self.desk.confirm.is_some())
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if !this.pending && this.level != level {
                                    this.level = level;
                                    this.reset(w, cx);
                                    cx.notify();
                                }
                            }))
                    })),
            )
            .child(
                nav("scope", l.t("Scope", "Область"), Page::Scope, cx)
                    .disabled(self.project.is_none() || self.pending),
            )
            .child(if self.pending {
                Button::new("stop")
                    .outline()
                    .label(l.t("Cancel", "Отменить"))
                    .disabled(self.job.is_none())
                    .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
            } else {
                Button::new("check")
                    .custom(
                        gpui_kit::component::button::ButtonCustomVariant::new(cx)
                            .color(cx.theme().primary)
                            .foreground(cx.theme().primary)
                            .hover(cx.theme().primary)
                            .hover_foreground(cx.theme().primary_foreground),
                    )
                    .icon(IconName::Play)
                    .label(l.t("Run check", "Проверить"))
                    .tooltip("⌘↵")
                    .disabled(
                        self.project.is_none() || self.desk.busy || self.desk.confirm.is_some(),
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.check(&RunCheck, w, cx)))
            })
            .child(self.quick_settings(cx))
    }

    pub(super) fn quick_settings(&self, c: &Cx) -> Div {
        let l = self.locale;
        let (icon, theme) = if c.theme().is_dark() {
            (IconName::Moon, l.t("Dark", "Тёмная"))
        } else {
            (IconName::Sun, l.t("Light", "Светлая"))
        };
        let disabled = self.pending || self.desk.busy || self.desk.confirm.is_some();
        h_flex()
            .gap_1()
            .flex_shrink_0()
            .child(
                Button::new("language")
                    .ghost()
                    .label(l.language().to_uppercase())
                    .tooltip(format!("{}   ⇧⌘L", l.name()))
                    .disabled(disabled)
                    .on_click(c.listener(|s, _, w, c| s.language(&ToggleLocale, w, c))),
            )
            .child(
                Button::new("theme")
                    .ghost()
                    .icon(icon)
                    .accessibility_label(theme)
                    .tooltip(format!("{theme}   ⇧⌘D"))
                    .disabled(disabled)
                    .on_click(c.listener(|s, _, w, c| s.theme(&ToggleTheme, w, c))),
            )
    }

    fn welcome(&self, cx: &Context<Self>) -> impl IntoElement {
        let l = self.locale;
        let selected = self.project.is_some();
        let (heading, hint) = if self.pending {
            (
                l.t("Checking project", "Проверка проекта"),
                self.job
                    .as_ref()
                    .map(|(_, step)| step.clone())
                    .unwrap_or_default(),
            )
        } else if let Some(path) = &self.project {
            (
                l.t("Ready to check", "Можно начинать проверку"),
                path.display().to_string(),
            )
        } else {
            (l.t("Check a project","Проверка проекта"),l.t("Choose a trusted folder. Burnish reports issues without editing your code.",
                "Выберите доверенную папку. Burnish найдёт замечания и оставит код без изменений.").to_owned())
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .p_6()
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .child(img(self.logo.clone()).size_12())
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_3xl()
                            .child("Burnish"),
                    ),
            )
            .child(
                div()
                    .bg(cx.theme().primary)
                    .w_12()
                    .rounded_full()
                    .h_1()
                    .my_3(),
            )
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(heading),
            )
            .child(div().text_color(cx.theme().muted_foreground).child(hint))
            .when(selected && !self.pending, |v| {
                v.child(
                    line().children(
                        rows(&self.desk.settings["projects"][self.path()]["languages"])
                            .iter()
                            .map(|lang| {
                                div()
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .bg(cx.theme().accent)
                                    .text_color(cx.theme().primary)
                                    .child(string(lang))
                            }),
                    ),
                )
            })
            .when(selected && !self.pending, |v| {
                v.child(self.preview_buttons(cx))
            })
            .when(self.pending, |v| {
                v.child(gpui_kit::component::spinner::Spinner::new())
            })
            .when(!self.pending, |v| {
                v.child(
                    h_flex()
                        .gap_2()
                        .mt_2()
                        .child(if selected {
                            Button::new("start")
                                .label(l.t("Run check  ⌘↵", "Проверить  ⌘↵"))
                                .icon(IconName::Play)
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.check(&RunCheck, w, cx)),
                                )
                        } else {
                            Button::new("choose")
                                .icon(IconName::FolderOpen)
                                .label(l.t("Choose folder…", "Выбрать папку…"))
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.pick(&PickProject, w, cx)),
                                )
                        })
                        .when(!selected, |v| {
                            v.child(
                                Button::new("example")
                                    .outline()
                                    .label(l.t("Check example", "Проверить пример"))
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        this.choose(example(), w, cx);
                                        if this.error.is_none() {
                                            this.check(&RunCheck, w, cx);
                                        }
                                    })),
                            )
                        }),
                )
            })
    }

    fn diagnostics(&self, cx: &Context<Self>) -> impl IntoElement {
        let l = self.locale;
        let d = self.table.read(cx).delegate();
        let count = d.count();
        let mut tools = line().gap_1();
        if let Some(run) = &d.run {
            for step in &run.steps {
                let tool = step.tool.clone();
                let label = if step.status.complete() {
                    format!("{}   {}", tool, step.count)
                } else {
                    format!("{}  ·  {}", tool, l.status(step.status))
                };
                tools = tools.child(
                    Button::new(SharedString::from(format!("tool-{}", step.tool)))
                        .small()
                        .ghost()
                        .label(label)
                        .tooltip(l.status(step.status))
                        .selected(d.tool.as_ref() == Some(&tool))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.filter(
                                |d| {
                                    d.tool = (d.tool.as_ref() != Some(&tool)).then(|| tool.clone());
                                },
                                cx,
                            )
                        })),
                );
            }
        }
        v_flex()
            .size_full()
            .min_w_0()
            .child(
                h_flex()
                    .px_4()
                    .pt_4()
                    .gap_2()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(l.t("Diagnostics", "Диагностика")),
                    )
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(count.to_string()),
                    )
                    .child(div().flex_1())
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.input)
                                .cleanable(true)
                                .aria_label(l.t("Search results", "Поиск по результатам"))
                                .prefix(Icon::new(IconName::Search).small()),
                        ),
                    ),
            )
            .child(
                line()
                    .px_4()
                    .gap_1()
                    .pt_2()
                    .child(select(
                        "severity",
                        l.severity(d.severity),
                        ["", "error", "warning", "info"]
                            .map(|k| l.severity(k).to_owned())
                            .into(),
                        cx,
                        move |s, v, _, c| {
                            let key = ["", "error", "warning", "info"]
                                .into_iter()
                                .find(|k| l.severity(k) == v)
                                .unwrap_or("");
                            s.filter(|d| d.severity = key, c)
                        },
                    ))
                    .child(tools)
                    .child(div().flex_1())
                    .child(
                        act(
                            "grid",
                            if self.desk.grid {
                                l.t("List", "Список")
                            } else {
                                l.t("Table", "Таблица")
                            },
                            cx,
                            |s, _, _| s.desk.grid = !s.desk.grid,
                        )
                        .ghost()
                        .icon(IconName::LayoutDashboard),
                    ),
            )
            .child(div().h_2())
            .child(if count == 0 {
                let has_findings = d
                    .run
                    .as_ref()
                    .is_some_and(|r| r.steps.iter().any(|s| s.count > 0));
                let incomplete = d.run.as_ref().is_some_and(|r| {
                    r.steps
                        .iter()
                        .any(|s| s.status != burnish::outcome::StepStatus::Passed)
                });
                let message = if has_findings {
                    l.t(
                        "No matches. Change the filters.",
                        "Совпадений нет. Измените фильтры.",
                    )
                } else if incomplete {
                    l.t(
                        "No active rows. Review tool output.",
                        "Нет активных строк. Проверьте вывод инструментов.",
                    )
                } else {
                    l.t("No findings", "Замечаний нет")
                };
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(message)
                    .into_any_element()
            } else if !self.desk.grid {
                self.feed(cx)
            } else {
                let table = self.table.clone();
                div()
                    .flex_1()
                    .min_h_0()
                    .on_children_prepainted(move |bounds, w, c| {
                        if let Some(area) = bounds.first() {
                            Diagnostics::resize(&table, area.size.width, w, c);
                        }
                    })
                    .child(
                        DataTable::new(&self.table)
                            .bordered(false)
                            .accessibility_label(l.t("Diagnostics", "Диагностика")),
                    )
                    .into_any_element()
            })
    }

    fn inspector(&self, cx: &Context<Self>) -> impl IntoElement {
        let l = self.locale;
        let mut body = v_flex().p_5().gap_3().min_w_0();
        if let Some((id, number, f)) = self.selected(cx) {
            body = body
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .text_color(cx.theme().muted_foreground)
                                .child(f.tool.clone()),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("copy")
                                .small()
                                .ghost()
                                .icon(IconName::Copy)
                                .label(if self.copied {
                                    l.t("Copied", "Скопировано")
                                } else {
                                    l.t("Copy", "Копировать")
                                })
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
                        .text_2xl()
                        .text_color(cx.theme().primary)
                        .font_weight(FontWeight::BOLD)
                        .child(f.code.clone()),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .child(f.message.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{}:{}:{}", f.file, f.line, f.column)),
                );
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
                            code = code.child(
                                h_flex()
                                    .gap_3()
                                    .px_3()
                                    .py_1()
                                    .when(current, |r| {
                                        r.bg(cx.theme().accent).font_weight(FontWeight::BOLD)
                                    })
                                    .child(div().text_color(cx.theme().muted_foreground).child(
                                        format!(
                                            "{}{:>3}",
                                            if current { "›" } else { " " },
                                            line[0]
                                        ),
                                    ))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(line[1].as_str().unwrap_or("").to_owned()),
                                    ),
                            );
                        }
                        let preferred = string(&self.desk.editor["name"]);
                        let owner = cx.weak_entity();
                        body = body.child(code.rounded_lg()).child(
                            h_flex().child(
                                Button::new("editor")
                                    .small()
                                    .outline()
                                    .label(l.t("Open in editor…", "Открыть в редакторе…"))
                                    .dropdown_menu(move |mut menu, _, _| {
                                        for (name, label) in [
                                            ("code", "VS Code"),
                                            ("zed", "Zed"),
                                            ("cursor", "Cursor"),
                                            ("idea", "IntelliJ IDEA"),
                                        ] {
                                            let owner = owner.clone();
                                            menu = menu.item(
                                                PopupMenuItem::new(if name == preferred {
                                                    format!("✓ {label}")
                                                } else {
                                                    label.to_owned()
                                                })
                                                .on_click(move |_, _, cx| {
                                                    owner
                                                        .update(cx, |this, cx| {
                                                            this.open_editor(id, number, name, cx)
                                                        })
                                                        .ok();
                                                }),
                                            );
                                        }
                                        let owner = owner.clone();
                                        menu.item(
                                            PopupMenuItem::new(l.t("Custom…", "Своя команда…"))
                                                .on_click(move |_, w, c| {
                                                    owner
                                                        .update(c, |s, c| s.go(Page::Editor, w, c))
                                                        .ok();
                                                }),
                                        )
                                    }),
                            ),
                        );
                    } else {
                        body =
                            body.child(div().text_color(cx.theme().muted_foreground).child(l.t(
                                "Source changed or unavailable.",
                                "Файл изменён или недоступен.",
                            )));
                    }
                    body = body.child(self.exclude_buttons(cx));
                    if let Some(text) = detail["rule"]["description"]
                        .as_str()
                        .filter(|text| !text.contains('{') && *text != f.message)
                    {
                        body = body
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(l.t("Rule", "Правило")),
                            )
                            .child(text.to_owned());
                    }
                    if let Some(text) = detail["example"].as_str() {
                        body = body.child(text.to_owned());
                    }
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

    fn footer(&self, cx: &Context<Self>) -> impl IntoElement {
        let l = self.locale;
        let d = self.table.read(cx).delegate();
        let status = if let Some(r) = &d.run {
            let state = if r.steps.is_empty() || r.steps.iter().any(|s| !s.status.complete()) {
                l.t("Incomplete", "Проверка неполная")
            } else {
                l.t("Completed", "Завершено")
            };
            format!(
                "{}  #{}    ·    {} {}",
                state,
                r.id,
                r.elapsed,
                l.t("ms", "мс")
            )
        } else if self.pending {
            l.t("Checking…", "Проверка…").into()
        } else {
            l.t("Ready", "Готово").into()
        };
        h_flex()
            .px_4()
            .py_2()
            .gap_4()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .flex_shrink_0()
            .child(if self.desk.busy {
                l.t("Working…", "Выполняется…").to_owned()
            } else if self.desk.notice.is_empty() {
                status
            } else {
                self.desk.notice.clone()
            })
            .child(div().flex_1())
            .when(self.desk.page == Page::Check && d.run.is_some(), |v| {
                v.child(l.t(
                    "⌘F  Search     ⌘J  Results     ↑↓  Navigate",
                    "⌘F  Поиск     ⌘J  Результаты     ↑↓  Выбор",
                ))
            })
            .child(l.t("GPUI  ·  Separate history", "GPUI  ·  Отдельная история"))
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rem = cx.theme().font_size;
        v_flex()
            .size_full()
            .text_sm()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::move_selection))
            .on_action(cx.listener(|s, _: &Back, w, c| s.back(w, c)))
            .on_action(cx.listener(Self::pick))
            .on_action(cx.listener(Self::check))
            .on_action(cx.listener(Self::language))
            .on_action(cx.listener(Self::theme))
            .on_action(
                cx.listener(|this, _: &FocusResults, w, cx| {
                    this.focus_results(&FocusResults, w, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &Search, w, cx| {
                if this.desk.page == Page::Check && this.table.read(cx).delegate().run.is_some() {
                    this.input.update(cx, |input, cx| input.focus(w, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &Quit, _, cx| {
                if this.can_close(cx) {
                    cx.quit()
                }
            }))
            .child(
                h_flex().size_full().child(self.rail(cx)).child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .when(
                            matches!(self.desk.page, Page::Check | Page::Scope | Page::Plan),
                            |v| v.child(self.toolbar(cx)),
                        )
                        .child(self.messages(cx))
                        .child(if self.desk.page != Page::Check {
                            self.panel(cx)
                        } else if self.table.read(cx).delegate().run.is_some() {
                            v_flex()
                                .flex_1()
                                .min_h_0()
                                .child(self.review_bar(cx))
                                .child(div().flex_1().min_h_0().child(if self.desk.inline {
                                    v_flex()
                                        .size_full()
                                        .child(div().flex_1().min_h_0().child(self.diagnostics(cx)))
                                        .child(div().h(relative(0.45)).child(self.inspector(cx)))
                                        .into_any_element()
                                } else {
                                    h_resizable(if self.desk.grid {
                                        "grid-review"
                                    } else {
                                        "review"
                                    })
                                    .child(
                                        resizable_panel()
                                            .size_range(
                                                rem * if self.desk.grid { 38. } else { 30. }
                                                    ..rem * 400.0,
                                            )
                                            .child(self.diagnostics(cx)),
                                    )
                                    .child(
                                        resizable_panel()
                                            .size(rem * if self.desk.grid { 20. } else { 27. })
                                            .size_range(rem * 17.0..rem * 55.0)
                                            .child(
                                                div()
                                                    .size_full()
                                                    .pr_3()
                                                    .py_3()
                                                    .child(self.inspector(cx)),
                                            ),
                                    )
                                    .into_any_element()
                                }))
                                .into_any_element()
                        } else {
                            self.welcome(cx).into_any_element()
                        })
                        .child(self.footer(cx)),
                ),
            )
    }
}
