import * as React from "react";

import { Button } from "./components/ui/button";
import { Input } from "./components/ui/input";
import { Switch } from "./components/ui/switch";
import { type GitOptions, type Policy, type Summary } from "./contracts";
import { useEvent } from "./event";
import { Row, Seg } from "./fields";
import { label } from "./labels";
import { api, type Translate } from "./model";

export const defaults = {
    scope: 0,
    rev: "HEAD",
    lines: false,
    review: false,
    incremental: false,
    gate: 0,
    errors: 0,
    warnings: 0,
    required: "",
    deny: false,
};
type Options = typeof defaults;
export function selectionFor(o: Options) {
    const git: GitOptions = {
        changed: o.scope === 1,
        staged: o.scope === 2,
        since: o.scope === 3 ? o.rev.trim() : null,
        lines: o.scope > 0 && o.lines,
        review: o.scope > 0 && (o.review || o.gate > 0),
    };
    const policy: Policy = o.gate
        ? {
              gate: o.gate === 1 ? "standard" : "strict",
              max_new_errors: o.errors,
              max_new_warnings: o.warnings,
              require_tool: o.required
                  .split(",")
                  .map((x) => x.trim())
                  .filter(Boolean),
              deny_excluded: o.deny,
          }
        : {};
    return { git, policy, incremental: o.incremental };
}
export function ReviewOptions({
    o,
    set,
    project,
    t,
}: {
    o: Options;
    set: (o: Options) => void;
    project: string;
    t: Translate;
}) {
    const [list, show] = React.useState<{ key: string; text: string }>();
    const key = JSON.stringify({ project, git: selectionFor(o).git });
    const [busy, pending] = React.useState(false);
    const scopes = React.useMemo(
        () => [
            t("Project", "Проект"),
            t("Changed", "Изменения"),
            t("Staged", "Индекс"),
            t("Since commit", "От коммита"),
        ],
        [t],
    );
    const gates = React.useMemo(
        () => [t("Off", "Выкл."), t("Standard", "Обычный"), t("Strict", "Строгий")],
        [t],
    );
    const chooseScope = useEvent((scope: number) => {
        show(undefined);
        set({ ...o, scope });
    });
    const chooseGate = useEvent((gate: number) =>
        set({ ...o, gate, errors: 0, warnings: gate === 1 ? 5 : 0 }),
    );
    const preview = useEvent(async () => {
        pending(true);
        try {
            const files = await api<string[]>("git_files", JSON.parse(key));
            show({ key, text: files.length + "\n" + files.join("\n") });
        } catch (e) {
            show({ key, text: String(e) });
        } finally {
            pending(false);
        }
    });
    function toggle(k: "review" | "lines" | "incremental" | "deny", title: string) {
        return (
            <Row title={title}>
                <Switch aria-label={title} checked={o[k]} onCheckedChange={change(k)} />
            </Row>
        );
    }
    function change(k: keyof Options) {
        return (value: boolean) => set({ ...o, [k]: value });
    }
    function input(k: "rev" | "required" | "errors" | "warnings", title: string) {
        const numeric = typeof o[k] === "number";
        return (
            <label className="field">
                {title}
                <Input
                    value={o[k]}
                    type={numeric ? "number" : "text"}
                    min={numeric ? 0 : undefined}
                    onChange={edit(k, numeric)}
                />
            </label>
        );
    }
    function edit(k: keyof Options, numeric: boolean) {
        return (e: React.ChangeEvent<HTMLInputElement>) =>
            set({
                ...o,
                [k]: numeric ? Math.trunc(Math.max(0, Number(e.target.value))) : e.target.value,
            });
    }
    return (
        <div className="review-options">
            <Row title={t("File selection", "Выбор файлов")}>
                <Seg items={scopes} value={o.scope} set={chooseScope} />
            </Row>
            {o.scope === 3 && input("rev", t("Base commit or branch", "Базовый коммит или ветка"))}
            {o.scope > 0 && (
                <>
                    {toggle("lines", t("Changed lines only", "Только изменённые строки"))}
                    {!o.gate &&
                        toggle(
                            "review",
                            t("Compare with base commit", "Сравнить с базовым коммитом"),
                        )}
                    <Button variant="outline" disabled={busy} onClick={preview}>
                        {t("Preview files", "Показать файлы")}
                    </Button>
                    {list?.key === key && <pre>{list.text}</pre>}
                </>
            )}
            {toggle(
                "incremental",
                t(
                    "Reuse unchanged clean Ruff files",
                    "Пропускать неизменённые файлы без замечаний Ruff",
                ),
            )}
            <Row title={t("Quality gate", "Порог качества")}>
                <Seg items={gates} value={o.gate} set={chooseGate} />
            </Row>
            {!!o.gate && (
                <>
                    <small>
                        {o.scope
                            ? t(
                                  "Compares with the base commit. Requires isolated settings.",
                                  "Сравнение с базовым коммитом. Нужны изолированные настройки.",
                              )
                            : t(
                                  "Requires a comparable saved check.",
                                  "Нужна совместимая сохранённая проверка.",
                              )}
                    </small>
                    <div className="target-fields">
                        {input("errors", t("Allowed new errors", "Допустимо новых ошибок"))}
                        {input(
                            "warnings",
                            t("Allowed new warnings", "Допустимо новых предупреждений"),
                        )}
                    </div>
                    {input(
                        "required",
                        t(
                            "Required tools, comma-separated",
                            "Обязательные инструменты через запятую",
                        ),
                    )}
                    {toggle(
                        "deny",
                        t("Fail on excluded findings", "Блокировать при исключённых замечаниях"),
                    )}
                </>
            )}
        </div>
    );
}
export function ReviewSummary({
    q,
    t,
    compared,
}: {
    q: Summary;
    t: Translate;
    compared?: number | null;
}) {
    if (!compared && q.code === null) {
        return null;
    }
    return (
        <div className="change-summary">
            {q.code !== null && (
                <strong data-severity={q.code ? "error" : "info"}>
                    {t("Quality gate", "Порог качества")} · {label(q.reason, t)}{" "}
                    {q.missing.join(", ")}
                </strong>
            )}
            {compared && (
                <>
                    <span>#{compared}</span>
                    {!!q.files && (
                        <span>
                            {t("Files", "Файлы")} {q.files}
                        </span>
                    )}
                    <span>
                        {t("New errors", "Новые ошибки")} {q.new_errors}
                    </span>
                    <span>
                        {t("New warnings", "Новые предупреждения")} {q.new_warnings}
                    </span>
                    {!!q.new_other && (
                        <span>
                            {t("Other new", "Другие новые")} {q.new_other}
                        </span>
                    )}
                    <span>
                        {t("Existing", "Прежние")} {q.existing}
                    </span>
                    <span>
                        {t("Resolved", "Устранены")} {q.resolved}
                    </span>
                    <span>
                        {t("Ambiguous", "Неоднозначные")} {q.ambiguous}
                    </span>
                    <span>
                        {t("Excluded", "Исключены")} {q.excluded}
                    </span>
                </>
            )}
        </div>
    );
}
