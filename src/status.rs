use super::*;
use crate::report_bar::tool_name;
use burnish::outcome::StepStatus;
use gpui_kit::component::{Icon, IconName as I, spinner::Spinner};

const VISIBLE: usize = 3;
struct Finished {
    name: String,
    status: StepStatus,
    ms: Option<u64>,
}

pub(super) struct Live {
    baseline: bool,
    pub(super) current: String,
    total: usize,
    done: usize,
    recent: Vec<Finished>,
}

impl From<engine::Progress<'_>> for Live {
    fn from(p: engine::Progress<'_>) -> Self {
        let done = p.completed.len();
        let recent = p.completed[done.saturating_sub(VISIBLE - 1)..]
            .iter()
            .map(|step| Finished {
                name: step.tool.clone(),
                status: step.status,
                ms: p
                    .timings
                    .iter()
                    .find(|t| t.tool == step.tool)
                    .map(|t| t.elapsed_ms),
            })
            .collect();
        Self {
            baseline: p.baseline,
            current: p.tool.into(),
            total: p.total,
            done,
            recent,
        }
    }
}

fn finished(tool: &str, status: StepStatus, ms: Option<u64>, l: Locale, c: &Cx) -> Div {
    let (icon, color) = if status.complete() {
        (I::Check, c.theme().success)
    } else {
        (I::TriangleAlert, c.theme().warning)
    };
    let elapsed = match (status.complete(), ms) {
        (true, Some(t)) => format!("{t} {}", l.t("ms", "мс")),
        (true, None) => "—".into(),
        (false, _) => l.status(status).into(),
    };
    h_flex()
        .gap_1()
        .min_w_0()
        .child(Icon::new(icon).small().text_color(color))
        .child(
            div()
                .min_w_0()
                .truncate()
                .max_w_24()
                .child(tool_name(tool).to_owned()),
        )
        .child(hint(elapsed, c).text_xs().truncate())
}

impl Workspace {
    pub(super) fn footer(&self, c: &Cx) -> Div {
        let l = self.locale;
        let mut bar = h_flex()
            .h_9()
            .px_4()
            .gap_3()
            .border_t_1()
            .border_color(c.theme().border)
            .text_xs()
            .flex_shrink_0();
        let spacer = || div().flex_1();
        if self.pending {
            bar = bar.child(Spinner::new().small());
            let Some(progress) = &self.progress else {
                return bar.child(l.t("Preparing check…", "Подготовка проверки…"));
            };
            bar = bar.child(if progress.baseline {
                l.t("Checking baseline", "Проверка базы")
            } else {
                l.t("Checking", "Проверка")
            });
            if progress.done > progress.recent.len() {
                bar = bar
                    .child(hint(format!("+{}", progress.done - progress.recent.len()), c).text_xs())
            }
            for step in &progress.recent {
                bar = bar
                    .child(finished(&step.name, step.status, step.ms, l, c))
                    .child(
                        Icon::new(I::ChevronRight)
                            .small()
                            .text_color(c.theme().muted_foreground),
                    )
            }
            return bar
                .child(
                    div()
                        .truncate()
                        .text_color(c.theme().primary)
                        .child(tool_name(&progress.current).to_owned()),
                )
                .child(spacer())
                .child(format!(
                    "{} {} {} {}",
                    l.t("Step", "Шаг"),
                    progress.done + 1,
                    l.t("of", "из"),
                    progress.total
                ));
        }
        if self.desk.busy {
            return bar
                .child(Spinner::new().small())
                .child(l.t("Working…", "Выполняется…"));
        }
        if self.desk.page == Page::Check
            && let Some(run) = &self.table.read(c).delegate().run
        {
            let complete = !run.steps.is_empty() && run.steps.iter().all(|s| s.status.complete());
            let status = if complete {
                l.t("Completed", "Завершено")
            } else {
                l.t("Incomplete", "Проверка неполная")
            };
            let times = rows(&self.desk.meta["timings"]["steps"]);
            bar = bar
                .child(
                    Icon::new(if complete { I::Check } else { I::TriangleAlert })
                        .small()
                        .text_color(if complete {
                            c.theme().success
                        } else {
                            c.theme().warning
                        }),
                )
                .child(format!("{status}  №{}", run.id))
                .child(div().h_4().w(px(1.)).bg(c.theme().border));
            for (i, step) in run.steps.iter().take(VISIBLE).enumerate() {
                let ms = times
                    .iter()
                    .find(|v| v["tool"] == step.tool)
                    .and_then(|v| v["elapsed_ms"].as_u64());
                if i > 0 {
                    bar = bar.child(
                        Icon::new(I::ChevronRight)
                            .small()
                            .text_color(c.theme().muted_foreground),
                    );
                }
                bar = bar.child(finished(&step.tool, step.status, ms, l, c));
            }
            if run.steps.len() > VISIBLE {
                bar = bar.child(hint(format!("+{}", run.steps.len() - VISIBLE), c).text_xs())
            }
            return bar
                .child(spacer())
                .when(!self.desk.notice.is_empty(), |v| {
                    v.child(hint(self.desk.notice.clone(), c).text_xs().truncate())
                })
                .child(
                    nav(
                        "status-timings",
                        format!("{} {}", run.elapsed, l.t("ms", "мс")),
                        Page::Timing,
                        c,
                    )
                    .icon(I::ChevronUp)
                    .ghost()
                    .tooltip(l.t("All steps and timings", "Все шаги и время проверки")),
                );
        }
        let message = if self.desk.notice.is_empty() {
            l.t("Ready", "Готово").to_owned()
        } else {
            self.desk.notice.clone()
        };
        bar.text_color(c.theme().muted_foreground)
            .child(div().truncate().child(message))
            .child(spacer())
            .child(concat!("Burnish  ·  ", env!("CARGO_PKG_VERSION")))
    }
}

#[cfg(test)]
mod tests {
    use super::{Live, StepStatus, engine};
    #[test]
    fn baseline_progress_keeps_step_count_when_a_git_step_has_no_timing() {
        let reports = ["a", "b", "c"].map(|name| engine::Report {
            tool: name.into(),
            status: StepStatus::Passed,
            original: String::new(),
            stderr: String::new(),
            findings: vec![],
        });
        let times = [engine::StepTime {
            tool: "c".into(),
            elapsed_ms: 21,
            cache_directory: Default::default(),
            cache_nonempty: false,
            cache_bytes: 0,
            reused: 0,
        }];
        let live = Live::from(engine::Progress {
            baseline: true,
            tool: "d",
            completed: &reports,
            total: 5,
            timings: &times,
        });
        assert!(live.baseline);
        assert_eq!((live.done, live.total), (3, 5));
        assert_eq!(live.current, "d");
        assert_eq!(live.recent[0].name, "b");
        assert_eq!(live.recent[0].ms, None);
        assert_eq!(live.recent[1].ms, Some(21));
    }
}
