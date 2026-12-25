//! The list and the sortable grid share a filtered index and a single selection.
use super::*;
use gpui_kit::component::{Icon, IconName};

impl Workspace {
    pub fn move_selection(&mut self, event: &KeyDownEvent, w: &mut Window, c: &mut Cx) {
        if self.desk.grid
            || self.desk.page != Page::Check
            || !self.focus.is_focused(w)
            || self.desk.confirm.is_some()
        {
            return;
        }
        let table = self.table.read(c);
        let Some(last) = table.delegate().count().checked_sub(1) else {
            return;
        };
        let row = table.selected_row().unwrap_or_default();
        let next = match event.keystroke.key.as_str() {
            "up" => row.saturating_sub(1),
            "down" => (row + 1).min(last),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        self.choose_finding(next, w, c);
    }
    pub(super) fn choose_finding(&mut self, row: usize, w: &mut Window, c: &mut Cx) {
        self.table.update(c, |t, c| t.set_selected_row(row, c));
        self.focus_results(&FocusResults, w, c);
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        c.notify()
    }
    pub fn feed(&self, c: &Cx) -> AnyElement {
        let table = self.table.clone();
        let n = table.read(c).delegate().count();
        let owner = c.weak_entity();
        let list = uniform_list("findings-feed", n, move |range, _, c| {
            let t = table.read(c);
            let d = t.delegate();
            let selected = t.selected_row();
            let theme = c.theme();
            let muted = theme.muted_foreground;
            range
                .filter_map(|i| {
                    let (_, f) = d.row(i)?;
                    let current = selected == Some(i);
                    let owner = owner.clone();
                    let (icon, color) = match f.severity.as_str() {
                        "error" => (IconName::CircleAlert, theme.danger),
                        "warning" => (IconName::TriangleAlert, theme.warning),
                        _ => (IconName::FileText, theme.info),
                    };
                    let shade = if current {
                        theme.primary.opacity(0.12)
                    } else {
                        theme.transparent
                    };
                    let hover = if current { shade } else { theme.sidebar };
                    let marker = if current {
                        theme.primary
                    } else {
                        theme.transparent
                    };
                    Some(
                        div().px_3().py_0p5().child(
                            h_flex()
                                .id(("finding", i))
                                .h_16()
                                .gap_3()
                                .pl_2()
                                .pr_3()
                                .rounded_lg()
                                .bg(shade)
                                .cursor_pointer()
                                .hover(move |el| el.bg(hover))
                                .on_click(move |_, w, c| {
                                    owner.update(c, |s, c| s.choose_finding(i, w, c)).ok();
                                })
                                .child(div().w_1().h_7().rounded_full().bg(marker))
                                .child(Icon::new(icon).small().text_color(color))
                                .child(
                                    v_flex()
                                        .gap_1()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .truncate()
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(f.message.replace(['\n', '\r'], " ")),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_2()
                                                .text_xs()
                                                .text_color(muted)
                                                .child(
                                                    code(f.code.clone(), c)
                                                        .text_color(color)
                                                        .font_weight(FontWeight::SEMIBOLD),
                                                )
                                                .child("·")
                                                .child(div().min_w_0().truncate().child(format!(
                                                    "{}:{}:{}",
                                                    f.file, f.line, f.column
                                                )))
                                                .when(!f.change.as_str().is_empty(), |r| {
                                                    r.child(d.locale.label(f.change.as_str()))
                                                }),
                                        ),
                                )
                                .child(div().text_xs().text_color(muted).child(f.tool.clone())),
                        ),
                    )
                })
                .collect()
        })
        .track_scroll(&self.scroll)
        .size_full();
        div().flex_1().min_h_0().child(list).into_any_element()
    }
}
