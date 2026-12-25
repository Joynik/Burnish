use std::sync::Arc;

use burnish::{diagnostics::Finding, engine::Run, outcome::StepStatus};
use gpui_kit::component::{
    ActiveTheme, Icon, IconName, Sizable, h_flex,
    table::{Column, ColumnSort, TableDelegate, TableState},
};
use gpui_kit::{
    App, Context, Entity, IntoElement, ParentElement, Pixels, SharedString, Styled, Window, div, px,
};

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Locale {
    #[default]
    English,
    Russian,
}

impl Locale {
    pub(crate) const OPTIONS: [Self; 2] = [Self::Russian, Self::English];
    pub(crate) fn name(self) -> &'static str {
        self.t("English", "Русский")
    }
    pub(crate) fn next(self) -> Self {
        let current = Self::OPTIONS
            .iter()
            .position(|l| *l == self)
            .unwrap_or_default();
        Self::OPTIONS[(current + 1) % Self::OPTIONS.len()]
    }

    pub(crate) fn t(self, en: &'static str, ru: &'static str) -> &'static str {
        match self {
            Self::Russian => ru,
            Self::English => en,
        }
    }

    pub(crate) fn language(self) -> &'static str {
        self.t("en", "ru")
    }

    pub(crate) fn level(self, level: &str) -> &'static str {
        match level {
            "light" => self.t("Light", "Лёгкая"),
            "strict" => self.t("Strict", "Строгая"),
            _ => self.t("Standard", "Обычная"),
        }
    }

    pub(crate) fn severity(self, key: &str) -> &'static str {
        match key {
            "error" => self.t("Errors", "Ошибки"),
            "warning" => self.t("Warnings", "Предупреждения"),
            "info" => self.t("Info", "Сведения"),
            _ => self.t("All", "Все"),
        }
    }

    pub(crate) fn status(self, status: StepStatus) -> &'static str {
        match status {
            StepStatus::Passed => self.t("Passed", "Пройдено"),
            StepStatus::Findings => self.t("Findings", "Замечания"),
            StepStatus::Failed => self.t("Failed", "Сбой"),
            StepStatus::Partial => self.t("Partial", "Частично"),
            StepStatus::ParseFailed => self.t("Invalid output", "Ошибка разбора"),
            StepStatus::Skipped => self.t("Skipped", "Пропущено"),
            StepStatus::Cancelled => self.t("Cancelled", "Отменено"),
            StepStatus::TimedOut => self.t("Timed out", "Время истекло"),
        }
    }
}

pub(crate) struct Step {
    pub(crate) tool: String,
    pub(crate) status: StepStatus,
    pub(crate) count: usize,
    pub(crate) output: String,
}

pub(crate) struct Results {
    pub(crate) id: i64,
    pub(crate) elapsed: u64,
    pub(crate) warning: String,
    pub(crate) steps: Vec<Step>,
    pub(crate) findings: Vec<Finding>,
}

impl From<Run> for Results {
    fn from(run: Run) -> Self {
        let mut findings = Vec::new();
        let mut steps = Vec::new();
        for report in run.reports {
            let count = report.findings.iter().filter(|f| !f.excluded).count();
            let mut output = report.stderr;
            if !report.status.complete()
                || (report.status == StepStatus::Findings && report.findings.is_empty())
            {
                output.push('\n');
                output.push_str(&report.original);
            }
            output.truncate(output.floor_char_boundary(8192));
            steps.push(Step {
                tool: report.tool,
                status: report.status,
                count,
                output,
            });
            // The inspector numbers every finding, including excluded rows.
            findings.extend(report.findings);
        }
        findings.extend(run.resolved);
        Self {
            id: run.id,
            elapsed: run.timings.map_or(0, |t| t.total_ms),
            warning: run.warning,
            steps,
            findings,
        }
    }
}

#[derive(Default)]
pub(crate) struct Diagnostics {
    pub(crate) locale: Locale,
    pub(crate) run: Option<Arc<Results>>,
    pub(crate) mode: &'static str,
    pub(crate) severity: &'static str,
    pub(crate) tool: Option<String>,
    pub(crate) query: String,
    visible: Vec<usize>,
    pub(crate) mode_total: usize,
    pub(crate) counts: [usize; 3],
    sort: Option<(usize, bool)>,
    grid: Option<Grid>,
    pub(crate) extra: [bool; 2],
}

// Match the order used by the core when it serves a sorted desktop page.
fn priority(f: &Finding) -> u8 {
    use burnish::outcome::Severity;
    match f.severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Info => 2,
        Severity::Custom(_) => 3,
    }
}

impl Diagnostics {
    pub(crate) fn reset(&mut self) {
        *self = Self {
            extra: self.extra,
            ..Self::default()
        };
    }
    fn logical(&self, col: usize) -> usize {
        if col == 4 && self.extra == [false, true] {
            5
        } else {
            col
        }
    }
    pub(crate) fn toggle_extra(&mut self, index: usize) {
        self.extra[index] = !self.extra[index];
        if !self.extra[index] && self.sort.is_some_and(|(key, _)| key == index + 4) {
            self.sort = None;
        }
        self.invalidate_grid();
    }

    pub(crate) fn count(&self) -> usize {
        self.visible.len()
    }

    pub(crate) fn row(&self, ix: usize) -> Option<(usize, &Finding)> {
        let source = *self.visible.get(ix)?;
        Some((source + 1, self.run.as_ref()?.findings.get(source)?))
    }

    pub(crate) fn filter(&mut self, selected: Option<usize>) -> Option<usize> {
        self.visible.clear();
        self.counts = [0; 3];
        self.mode_total = 0;
        let run = self.run.as_ref()?;
        for (ix, f) in run.findings.iter().enumerate() {
            let visible = match self.mode {
                "excluded" => f.excluded,
                "" => !f.excluded && f.change.as_str() != "resolved",
                mode => !f.excluded && f.change.as_str() == mode,
            };
            if !visible {
                continue;
            }
            self.mode_total += 1;
            if self.tool.as_ref().is_some_and(|tool| *tool != f.tool) {
                continue;
            }
            if let Some(n) = self.counts.get_mut(priority(f) as usize) {
                *n += 1;
            }
            if !self.severity.is_empty() && f.severity.as_str() != self.severity {
                continue;
            }
            if self.query.is_empty() || f.compact().to_lowercase().contains(&self.query) {
                self.visible.push(ix);
            }
        }
        if let Some((col, descending)) = self.sort {
            self.visible.sort_by(|&a, &b| {
                let (x, y) = (&run.findings[a], &run.findings[b]);
                let order = match col {
                    0 => x.code.cmp(&y.code),
                    1 => (&x.file, x.line, x.column).cmp(&(&y.file, y.line, y.column)),
                    2 => x.message.cmp(&y.message),
                    4 => priority(x).cmp(&priority(y)),
                    5 => x.change.as_str().cmp(y.change.as_str()),
                    _ => x.tool.cmp(&y.tool),
                };
                if descending { order.reverse() } else { order }
            });
        }
        self.visible
            .iter()
            .position(|i| Some(i + 1) == selected)
            .or_else(|| (!self.visible.is_empty()).then_some(0))
    }

    pub(crate) fn invalidate_grid(&mut self) {
        self.grid = None;
    }

    fn text(&self, row: usize, col: usize) -> Option<SharedString> {
        let (_, f) = self.row(row)?;
        Some(match col {
            0 => f.code.clone().into(),
            1 => format!("{}:{}:{}", f.file, f.line, f.column).into(),
            2 => f.message.replace(['\n', '\r'], " ").into(),
            4 => self.locale.label(f.severity.as_str()).into(),
            5 => self.locale.label(f.change.as_str()).into(),
            _ => f.tool.clone().into(),
        })
    }
}

const COLUMNS: usize = 6;
type Widths = [f32; COLUMNS];
struct Grid {
    locale: Locale,
    rem: Pixels,
    available: Pixels,
    minimum: Widths,
    preferred: Widths,
    widths: Widths,
}

fn fit(min: Widths, preferred: Widths, available: f32) -> Widths {
    let mut widths = preferred;
    let mut excess = preferred.iter().sum::<f32>() - available.floor();
    // Keep short identifiers intact while the two prose columns can absorb the difference.
    for group in [&[1, 2][..], &[0, 3, 4, 5]] {
        let room: f32 = group.iter().map(|&i| widths[i] - min[i]).sum();
        if excess <= 0. || room == 0. {
            continue;
        }
        let ratio = (excess / room).min(1.);
        for &i in group {
            widths[i] = (widths[i] - (widths[i] - min[i]) * ratio)
                .floor()
                .max(min[i]);
        }
        excess -= room;
    }
    widths
}

impl Diagnostics {
    fn heading(&self, col: usize) -> (&'static str, &'static str) {
        let l = self.locale;
        [
            ("rule", l.t("Rule", "Правило")),
            ("file", l.t("File", "Файл")),
            ("message", l.t("Message", "Сообщение")),
            ("tool", l.t("Source", "Источник")),
            ("severity", l.t("Severity", "Важность")),
            ("change", l.t("Change", "Статус")),
        ][col]
    }
    fn limit(col: usize, rem: Pixels) -> f32 {
        (f32::from(rem) * [14., 22., 36., 12., 11., 12.][col]).min(640.)
    }
    fn measure(&self, w: &Window) -> Grid {
        let rem = w.rem_size();
        let style = w.text_style();
        let width = |text: SharedString| {
            let run = style.to_run(text.len());
            f32::from(
                w.text_system()
                    .layout_line(text, rem * 0.875, &[run], None)
                    .width,
            )
            .ceil()
        };
        let minimum = std::array::from_fn(|i| {
            if i >= 4 && !self.extra[i - 4] {
                0.
            } else {
                width(self.heading(i).1.into()) + 38.
            }
        });
        let mut preferred = minimum;
        // Bound shaping work for large reports. Sample across the filtered result, not just its start.
        let samples = self.count().min(256);
        for index in 0..samples {
            let row = index * (self.count() - 1) / (samples - 1).max(1);
            for (col, value) in preferred.iter_mut().enumerate() {
                if minimum[col] == 0. {
                    continue;
                }
                let limit = Self::limit(col, rem).max(*value);
                if *value >= limit {
                    continue;
                }
                let text = self.text(row, col).unwrap_or_default();
                let measured = if text.len() > 512 { limit } else { width(text) };
                let padding = if col == 0 { 42. } else { 18. };
                *value = value.max(measured + padding).min(limit);
            }
        }
        Grid {
            locale: self.locale,
            rem,
            minimum,
            preferred,
            widths: preferred,
            available: px(0.),
        }
    }
    pub(crate) fn resize(
        table: &Entity<TableState<Self>>,
        available: Pixels,
        w: &mut Window,
        c: &mut App,
    ) {
        let d = table.read(c).delegate();
        if available <= px(0.)
            || d.grid.as_ref().is_some_and(|g| {
                g.locale == d.locale && g.rem == w.rem_size() && g.available == available
            })
        {
            return;
        }
        let table = table.clone();
        w.defer(c, move |w, c| {
            table.update(c, |state, c| {
                let d = state.delegate_mut();
                if d.grid
                    .as_ref()
                    .is_none_or(|g| g.locale != d.locale || g.rem != w.rem_size())
                {
                    d.grid = Some(d.measure(w));
                }
                if let Some(grid) = &mut d.grid {
                    grid.available = available;
                    let space = f32::from(available) - 6.;
                    let mut preferred = grid.preferred;
                    // Give the message column spare room up to its readability limit.
                    let extra = (space - preferred.iter().sum::<f32>()).max(0.);
                    preferred[2] =
                        (preferred[2] + extra).min(Self::limit(2, grid.rem).max(grid.minimum[2]));
                    // Preserve a short filename and its location before shortening a long rule.
                    let mut floor = grid.minimum;
                    floor[1] = floor[1].max(preferred[1].min(f32::from(grid.rem) * 9.));
                    if floor.iter().sum::<f32>() > space {
                        floor = grid.minimum;
                    }
                    grid.widths = fit(floor, preferred, space);
                }
                state.refresh(c);
                c.notify();
            })
        });
    }
}

impl TableDelegate for Diagnostics {
    fn columns_count(&self, _: &App) -> usize {
        4 + self.extra.iter().filter(|&&visible| visible).count()
    }
    fn rows_count(&self, _: &App) -> usize {
        self.count()
    }
    fn column(&self, col: usize, cx: &App) -> Column {
        let col = self.logical(col);
        let (key, name) = self.heading(col);
        let rem = cx.theme().font_size;
        let grid = self.grid.as_ref().filter(|g| g.locale == self.locale);
        let minimum = grid.map_or_else(
            || name.chars().count() as f32 * 8. + 38.,
            |g| g.minimum[col],
        );
        let sort = match self.sort {
            Some((i, true)) if i == col => ColumnSort::Descending,
            Some((i, false)) if i == col => ColumnSort::Ascending,
            _ => ColumnSort::Default,
        };
        Column::new(key, name)
            .min_width(px(minimum))
            .max_width(px(Self::limit(col, rem).max(minimum)))
            .width(px(grid.map_or(minimum, |g| g.widths[col])))
            .sort(sort)
            .movable(false)
    }

    fn fit_column(
        &mut self,
        col: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> Option<Pixels> {
        Some(px(self.grid.as_ref()?.preferred[self.logical(col)]))
    }

    fn perform_sort(
        &mut self,
        col: usize,
        sort: ColumnSort,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let col = self.logical(col);
        self.sort = match sort {
            ColumnSort::Default => None,
            ColumnSort::Ascending => Some((col, false)),
            ColumnSort::Descending => Some((col, true)),
        };
        // The table borrows the delegate during sorting. Reconcile selection after it returns.
        cx.defer_in(window, |table, _, cx| refresh(table, cx));
    }

    fn cell_label(&self, row: usize, col: usize, _: &App) -> Option<SharedString> {
        if col == 0 {
            let (_, f) = self.row(row)?;
            return Some(
                format!("{} {}", self.locale.severity(f.severity.as_str()), f.code).into(),
            );
        }
        self.text(row, self.logical(col))
    }

    fn render_td(
        &mut self,
        row: usize,
        col: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let col = self.logical(col);
        let mut cell = h_flex().gap_2().min_w_0().text_sm();
        if col == 0
            && let Some((_, f)) = self.row(row)
        {
            let (icon, color) = match f.severity.as_str() {
                "error" => (IconName::CircleAlert, cx.theme().danger),
                "warning" => (IconName::TriangleAlert, cx.theme().warning),
                _ => (IconName::FileText, cx.theme().info),
            };
            cell = cell.child(Icon::new(icon).small().text_color(color));
        }
        cell.child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .child(self.text(row, col).unwrap_or_default()),
        )
    }
}

pub(crate) fn refresh(
    table: &mut TableState<Diagnostics>,
    cx: &mut Context<TableState<Diagnostics>>,
) {
    let number = table
        .selected_row()
        .and_then(|ix| table.delegate().row(ix))
        .map(|(n, _)| n);
    if let Some(ix) = table.delegate_mut().filter(number) {
        table.set_selected_row(ix, cx);
        table.scroll_to_row(ix, cx);
    } else {
        table.clear_selection(cx);
    }
    cx.notify();
}

#[cfg(test)]
mod tests {
    use super::*;
    use burnish::outcome::{Change, Severity};

    #[test]
    fn raw_findings_remain_distinct_from_successful_empty_reports() {
        let result = |status: &str| {
            let run: Run = serde_json::from_value(serde_json::json!({
                "id":1,"project":"/demo","plan":[],"reports":[{"tool":"lint","status":status,
                "original":"unparsed diagnostic","stderr":"","findings":[]}]
            }))
            .unwrap();
            Results::from(run)
        };
        assert!(
            result("findings").steps[0]
                .output
                .contains("unparsed diagnostic")
        );
        assert!(result("passed").steps[0].output.is_empty());
    }

    fn finding(code: &str, line: u64, severity: Severity, excluded: bool) -> Finding {
        Finding {
            tool: "ruff".into(),
            code: code.into(),
            severity,
            line,
            excluded,
            message: "Missing variable".into(),
            file: "Demo.py".into(),
            column: 1,
            fingerprint: None,
            change: Change::Unknown,
        }
    }

    #[test]
    fn short_rules_stay_compact_and_only_unavoidable_overflow_scrolls() {
        let min = [70., 88., 96., 68., 80., 86.];
        let ideal = [78., 256., 560., 68., 80., 115.];
        assert_eq!(fit(min, ideal, 1400.), ideal);
        for width in 488..1154 {
            let sizes = fit(min, ideal, width as f32);
            assert!(sizes.iter().sum::<f32>() <= width as f32);
            for i in 0..6 {
                assert!((min[i]..=ideal[i]).contains(&sizes[i]));
            }
        }
        assert_eq!(fit(min, ideal, 300.), min);
        assert_eq!(fit(min, ideal, 650.)[0], 78.);
    }

    #[test]
    fn counts_follow_the_mode_and_tool_before_severity_filtering() {
        let mut d = sample();
        d.mode = "excluded";
        d.filter(None);
        assert_eq!(d.mode_total, 1);
        assert_eq!(d.counts, [1, 0, 0]);
        d.severity = "warning";
        d.filter(None);
        assert_eq!(d.count(), 0);
        assert_eq!(d.counts, [1, 0, 0]);
        d.tool = Some("ty".into());
        d.filter(None);
        assert_eq!(d.counts, [0, 0, 0]);
    }

    #[test]
    fn hidden_columns_keep_their_own_sort_and_cell_identity() {
        let mut d = sample();
        d.filter(None);
        d.toggle_extra(1);
        assert_eq!(d.logical(4), 5);
        d.sort = Some((5, true));
        d.toggle_extra(0);
        assert_eq!(d.logical(4), 4);
        assert_eq!(d.sort, Some((5, true)));
        d.toggle_extra(1);
        assert!(d.sort.is_none());
        d.reset();
        assert_eq!(d.extra, [true, false]);
    }

    #[test]
    fn optional_columns_use_the_selected_language() {
        let mut d = sample();
        d.locale = Locale::Russian;
        let results = Arc::get_mut(d.run.as_mut().unwrap()).unwrap();
        results.findings[1].change = Change::Existing;
        d.filter(None);
        assert_eq!(d.text(0, 4).unwrap().as_ref(), "Предупреждение");
        assert_eq!(d.text(0, 5).unwrap().as_ref(), "Прежнее");
    }
    fn sample() -> Diagnostics {
        let findings = vec![
            finding("F821", 26, Severity::Error, true),
            finding("F401", 12, Severity::Warning, false),
            finding("F821", 2, Severity::Error, false),
        ];
        Diagnostics {
            run: Some(Arc::new(Results {
                id: 7,
                elapsed: 2,
                warning: String::new(),
                steps: vec![],
                findings,
            })),
            ..Default::default()
        }
    }

    #[test]
    fn search_matches_the_desktop_location_and_severity_string() {
        let mut d = sample();
        d.query = "demo.py:12:1 warning ruff f401".into();
        assert_eq!(d.filter(None), Some(0));
        assert_eq!(d.count(), 1);
        assert_eq!(d.row(0).unwrap().0, 2);
    }

    #[test]
    fn severity_sort_uses_diagnostic_priority_instead_of_alphabetical_order() {
        let mut d = sample();
        let rows = &mut Arc::get_mut(d.run.as_mut().unwrap()).unwrap().findings;
        rows.push(finding("I", 4, Severity::Info, false));
        rows.push(finding(
            "Other",
            5,
            Severity::Custom("advice".into()),
            false,
        ));
        d.sort = Some((4, false));
        d.filter(None);
        assert_eq!(d.visible, vec![2, 1, 3, 4]);
    }

    #[test]
    fn filters_intersect_and_preserve_the_stored_finding_number() {
        let mut d = sample();
        d.query = "demo".into();
        d.severity = "error";
        d.tool = Some("ruff".into());
        assert_eq!(d.filter(None), Some(0));
        assert_eq!(d.count(), 1);
        assert_eq!(d.row(0).unwrap().0, 3);
        d.tool = Some("ty".into());
        assert_eq!(d.filter(Some(3)), None);
        assert!(d.row(0).is_none());
    }

    #[test]
    fn numeric_location_sort_keeps_selection_and_handles_filter_changes() {
        let mut d = sample();
        d.sort = Some((1, false));
        assert_eq!(d.filter(Some(2)), Some(1));
        assert_eq!(d.row(0).unwrap().1.line, 2);
        d.query = "f82".into();
        assert_eq!(d.filter(Some(2)), Some(0));
        assert_eq!(d.row(0).unwrap().0, 3);
        d.query = "missing".into();
        d.sort = Some((1, true));
        assert_eq!(d.filter(Some(3)), Some(1));
        assert_eq!(d.row(0).unwrap().1.line, 12);
    }

    #[test]
    fn review_modes_keep_inspector_numbers() {
        let mut d = sample();
        let f = &mut Arc::get_mut(d.run.as_mut().unwrap()).unwrap().findings;
        f[1].change = Change::Resolved;
        f[2].change = Change::Ambiguous;
        for (mode, number) in [("", 3), ("excluded", 1), ("resolved", 2), ("ambiguous", 3)] {
            d.mode = mode;
            d.filter(None);
            assert_eq!(d.count(), 1);
            assert_eq!(d.row(0).unwrap().0, number)
        }
    }
    #[test]
    fn language_changes_labels_without_changing_filter_keys() {
        for (key, en, ru) in [
            ("error", "Errors", "Ошибки"),
            ("warning", "Warnings", "Предупреждения"),
            ("info", "Info", "Сведения"),
        ] {
            assert_eq!(Locale::English.severity(key), en);
            assert_eq!(Locale::Russian.severity(key), ru);
        }
        assert_eq!(
            Locale::Russian.status(StepStatus::TimedOut),
            "Время истекло"
        );
        assert_eq!(Locale::English.status(StepStatus::Cancelled), "Cancelled");
    }
}

#[cfg(test)]
mod grid_tests {
    use super::{Diagnostics, Locale, TableDelegate};
    use gpui_kit::{TestAppContext, px};
    #[gpui_kit::test]
    async fn columns_have_header_and_sort_space_and_a_finite_content_limit(
        cx: &mut TestAppContext,
    ) {
        cx.update(gpui_kit::init);
        cx.update(|c| {
            for locale in [Locale::English, Locale::Russian] {
                let d = Diagnostics {
                    locale,
                    ..Default::default()
                };
                for i in 0..6 {
                    let col = d.column(i, c);
                    assert!(col.min_width > px(40.), "header {} can collapse", col.name);
                    assert!(col.max_width <= px(640.), "unbounded {}", col.name);
                }
            }
        })
    }
}
