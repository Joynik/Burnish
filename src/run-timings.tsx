import * as React from "react";

import type { Timings, Translate } from "./model";

export function RunTimings({
    data,
    t,
    previous,
}: {
    previous?: number | null;
    data: Timings;
    t: Translate;
}) {
    const duration = (ms: number) =>
        ms < 1000 ? ms + t(" ms", " мс") : (ms / 1000).toFixed(2) + t(" s", " с");
    const rows = [
        { tool: t("Setup", "Подготовка"), elapsed_ms: data.setup_ms },
        { tool: t("Queue", "Ожидание"), elapsed_ms: data.queue_ms },
        ...(data.doctor_ms === null ? [] : [{ tool: "Doctor", elapsed_ms: data.doctor_ms }]),
        { tool: "Git", elapsed_ms: data.git_ms },
        { tool: t("Baseline", "Базовая проверка"), elapsed_ms: data.reference_ms },
        ...data.steps,
        { tool: t("History", "История"), elapsed_ms: data.history_ms },
        { tool: t("Cleanup", "Очистка"), elapsed_ms: data.cleanup_ms },
    ];
    return (
        <details className="timings">
            <summary>
                {t("Check duration", "Время проверки")} · {duration(data.total_ms)}
            </summary>
            {typeof previous === "number" && (
                <small>
                    {t("Previous comparable check", "Предыдущая совместимая проверка")} ·{" "}
                    {duration(previous)} · {data.total_ms >= previous ? "+" : "−"}
                    {duration(Math.abs(data.total_ms - previous))}
                </small>
            )}
            {typeof data.process_peak_bytes === "number" && (
                <small>
                    {t("Burnish process peak", "Пик памяти процесса Burnish")} ·{" "}
                    {(data.process_peak_bytes / 1048576).toFixed(1)} MiB
                </small>
            )}
            {rows.map((row, i) => (
                <div className="timing-line" key={row.tool + "-" + String(i)}>
                    <span>{row.tool}</span>
                    <progress
                        value={row.elapsed_ms}
                        max={Math.max(data.total_ms, 1)}
                        aria-label={row.tool}
                    />
                    <span>{duration(row.elapsed_ms)}</span>
                    {"cache_directory" in row && (
                        <small title={String(row.cache_directory)}>
                            {"cache_nonempty" in row && row.cache_nonempty
                                ? t("Existing cache data", "В кеше были данные")
                                : t("Empty cache", "Пустой кеш")}
                            {" · "}
                            {(row.cache_bytes / 1048576).toFixed(1)} MiB ·{" "}
                            {t("Reused files", "Пропущено файлов")} {row.reused}
                        </small>
                    )}
                </div>
            ))}
            <small>
                {t(
                    "Cache sizes are measured after each step. Peak memory covers the process lifetime.",
                    "Размер кеша измеряется после шага. Пик памяти относится ко всему времени работы процесса.",
                )}
            </small>
        </details>
    );
}
