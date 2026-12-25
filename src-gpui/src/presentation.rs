use super::*;
impl Locale {
    pub fn label(self, key: &str) -> String {
        if self != Self::Russian {
            return key.into();
        }
        match key {
            "error" => "Ошибка",
            "warning" => "Предупреждение",
            "info" => "Информация",
            "new" => "Новое",
            "existing" => "Прежнее",
            "resolved" => "Устранено",
            "ambiguous" => "Неоднозначное сравнение",
            "threshold" => "Порог превышен",
            "excluded" => "Есть исключённые замечания",
            "baseline" => "Нет совместимой базы",
            "missing" => "Отсутствуют инструменты",
            "incomplete" => "Неполная проверка",
            "passed" => "Проверка пройдена",
            "findings" => "Есть замечания",
            "failed" => "Ошибка запуска",
            "partial" => "Частичный результат",
            "parse failed" => "Ошибка разбора",
            "cancelled" => "Отменено",
            "timed out" => "Время проверки истекло",
            "skipped" => "Пропущено",
            "active" => "Действует",
            "orphaned" => "Путь не найден",
            "unused" => "Не используется",
            "disabled" => "Отключено",
            "expired" => "Срок истёк",
            "queued" => "В очереди",
            "global" => "Общие настройки",
            "project" => "Проект",
            "discovery" => "Автоопределение",
            "explicit" => "Выбран вручную",
            "Agent" => "Агент",
            "User" => "Пользователь",
            "Desktop" => "Приложение",
            "database" => "База данных",
            "cache" => "Кеш",
            "temporary" => "Временные файлы",
            "logs" => "Журналы",
            "backups" => "Резервные копии",
            "preview" => "Пробный запуск",
            _ => key,
        }
        .into()
    }
    pub fn warning(self, message: &str) -> String {
        let mut text = message.to_owned();
        if self == Self::Russian {
            for (en, ru) in [
                (
                    "External cache unavailable. Using local cache.",
                    "Внешний кеш недоступен. Используется локальный кеш.",
                ),
                (
                    "Bun and Cargo may use project settings.",
                    "Bun и Cargo могут учитывать настройки проекта.",
                ),
                (
                    "Cargo scans the project and filters diagnostics by path.",
                    "Cargo проверяет весь проект и фильтрует сообщения по пути.",
                ),
                (
                    "Pinned run has different coverage",
                    "Закреплённая проверка охватывает другую область",
                ),
                (
                    "Comparison unavailable for external project settings.",
                    "Сравнение недоступно при использовании внешних настроек проекта.",
                ),
                ("Incomplete run", "Проверка не завершена"),
                (
                    " requires Ruff preview",
                    " требует экспериментального режима Ruff",
                ),
                (" missing from catalog ", " отсутствует в каталоге "),
                ("Catalog targets ", "Версия в каталоге "),
                (". Installed version: ", ". Установленная версия "),
            ] {
                text = text.replace(en, ru)
            }
        }
        text
    }
}
pub fn display(v: &Value) -> String {
    match v {
        Value::Null => "—".into(),
        Value::Array(a) => a.iter().map(display).collect::<Vec<_>>().join(", "),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}
pub fn facts(l: Locale, v: &Value, fields: &[(&str, &'static str, &'static str)], c: &App) -> Div {
    let mut section = stack().gap_2();
    for &(k, en, ru) in fields {
        let value = &v[k];
        if value.is_null() || value == "" || value.as_array().is_some_and(Vec::is_empty) {
            continue;
        }
        let text = match k {
            "reason" | "state" | "author" | "profile_source" | "definition_source" => {
                l.label(&string(value))
            }
            _ => display(value),
        };
        section = section.child(
            h_flex()
                .gap_3()
                .items_start()
                .child(hint(l.t(en, ru), c).w_48())
                .child(div().flex_1().min_w_0().child(text)),
        )
    }
    section
}
pub fn quality(l: Locale, q: &Value, c: &App) -> Div {
    facts(
        l,
        q,
        &[
            ("reason", "Gate", "Порог качества"),
            ("code", "Exit code", "Код выхода"),
            ("missing", "Missing tools", "Нет инструментов"),
            ("files", "Files", "Файлы"),
            ("new_errors", "New errors", "Новые ошибки"),
            ("new_warnings", "New warnings", "Новые предупреждения"),
            ("new_other", "Other new", "Прочие новые"),
            ("existing", "Existing", "Прежние"),
            ("resolved", "Resolved", "Устранены"),
            ("ambiguous", "Ambiguous", "Неоднозначные"),
            ("excluded", "Excluded", "Исключены"),
        ],
        c,
    )
}
pub fn impact(l: Locale, v: &Value, c: &App) -> Div {
    stack()
        .child(facts(
            l,
            v,
            &[
                ("profiles", "Profiles", "Профили"),
                ("projects", "Projects", "Проекты"),
                ("added", "Added", "Добавлены"),
                ("removed", "Removed", "Удалены"),
                ("missing", "Missing", "Не найдены"),
                ("before", "Before", "До"),
                ("after", "After", "После"),
                ("sample", "Sample", "Пример"),
            ],
            c,
        ))
        .child(quality(l, &v["quality"], c))
}
