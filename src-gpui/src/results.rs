use std::sync::Arc;

use burnish::{diagnostics::Finding, engine::Run, outcome::StepStatus};
use gpui_kit::component::{
    ActiveTheme, Icon, IconName, Sizable, h_flex,
    table::{Column, ColumnSort, TableDelegate, TableState},
};
use gpui_kit::{App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div};

#[derive(Clone, Copy, Default)]
pub(crate) struct Locale(pub(crate) bool);

impl Locale {
    pub(crate) fn t(self, en: &'static str, ru: &'static str) -> &'static str {
        if self.0 { ru } else { en }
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
    sort: Option<(usize, bool)>,
}

impl Diagnostics {
    pub(crate) fn count(&self) -> usize {
        self.visible.len()
    }

    pub(crate) fn row(&self, ix: usize) -> Option<(usize, &Finding)> {
        let source = *self.visible.get(ix)?;
        Some((source + 1, self.run.as_ref()?.findings.get(source)?))
    }

    pub(crate) fn filter(&mut self, selected: Option<usize>) -> Option<usize> {
        self.visible.clear();
        let run = self.run.as_ref()?;
        for (ix, f) in run.findings.iter().enumerate() {
            let visible = match self.mode {
                "excluded" => f.excluded,
                "" => !f.excluded && f.change.as_str() != "resolved",
                mode => !f.excluded && f.change.as_str() == mode,
            };
            if !visible
                || (!self.severity.is_empty() && self.severity != f.severity.as_str())
                || self.tool.as_ref().is_some_and(|tool| *tool != f.tool)
            {
                continue;
            }
            if self.query.is_empty()
                || [&f.code, &f.message, &f.file, &f.tool]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&self.query))
            {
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
                    4 => x.severity.as_str().cmp(y.severity.as_str()),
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

    fn text(&self, row: usize, col: usize) -> Option<SharedString> {
        let (_, f) = self.row(row)?;
        Some(match col {
            0 => f.code.clone().into(),
            1 => format!("{}:{}:{}", f.file, f.line, f.column).into(),
            2 => f.message.replace(['\n', '\r'], " ").into(),
            4 => f.severity.as_str().to_owned().into(),
            5 => f.change.as_str().into(),
            _ => f.tool.clone().into(),
        })
    }
}

impl TableDelegate for Diagnostics {
    fn columns_count(&self, _: &App) -> usize {
        6
    }
    fn rows_count(&self, _: &App) -> usize {
        self.count()
    }
    fn column(&self, col: usize, cx: &App) -> Column {
        let l = self.locale;
        let (key, name, width) = [
            ("rule", l.t("Rule", "Правило"), 12.0),
            ("file", l.t("Location", "Позиция"), 11.0),
            ("message", l.t("Message", "Сообщение"), 20.0),
            ("tool", l.t("Tool", "Инструмент"), 8.0),
            ("severity", l.t("Severity", "Важность"), 8.0),
            ("change", l.t("Change", "Изменение"), 9.0),
        ][col];
        Column::new(key, name)
            .width(cx.theme().font_size * width)
            .sortable()
            .movable(false)
    }

    fn perform_sort(
        &mut self,
        col: usize,
        sort: ColumnSort,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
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
        self.text(row, col)
    }

    fn render_td(
        &mut self,
        row: usize,
        col: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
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
            assert_eq!(Locale(false).severity(key), en);
            assert_eq!(Locale(true).severity(key), ru);
        }
        assert_eq!(Locale(true).status(StepStatus::TimedOut), "Время истекло");
        assert_eq!(Locale(false).status(StepStatus::Cancelled), "Cancelled");
    }
}
