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
            "cancelled while queued" => "Проверка отменена в очереди",
            "settings changed on disk; reload before saving" => {
                "Настройки изменились на диске. Перезапустите Burnish перед сохранением."
            }
            "check settings changed while queued; review and retry" => {
                "Настройки изменились в очереди. Проверьте параметры и запустите проверку снова."
            }
            "test cases changed on disk; reopen tests" => {
                "Тесты изменились на диске. Откройте их заново."
            }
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
                ("Incomplete baseline.", "Неполная база сравнения."),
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
            ("files", "Target paths", "Выбранные пути"),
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

#[cfg(test)]
mod tests {
    use super::Locale::{English, Russian};

    #[test]
    fn literal_translations_pair_english_and_russian() {
        let calls = regex::Regex::new(r#"\.t\(\s*""#).unwrap();
        let pairs = regex::Regex::new(r#"\.t\(\s*"([^"]+)"\s*,\s*"([^"]+)""#).unwrap();
        let mut count = 0;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for entry in std::fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let translations = pairs.captures_iter(&source).collect::<Vec<_>>();
            assert_eq!(
                translations.len(),
                calls.find_iter(&source).count(),
                "{path:?}"
            );
            for pair in translations {
                let (en, ru) = (&pair[1], &pair[2]);
                // Locale identifiers and the menu action that switches languages.
                if matches!((en, ru), ("en", "ru") | ("Русский", "English")) {
                    continue;
                }
                assert!(en.contains(|c: char| c.is_ascii_alphabetic()), "{en}");
                assert!(
                    ru.contains(|c: char| matches!(c, 'А'..='я' | 'Ё' | 'ё')),
                    "{ru}"
                );
                count += 1;
            }
        }
        assert!(count > 80);
    }

    #[test]
    fn queue_cancellation_is_localized_without_rewriting_external_messages() {
        let reason = "cancelled while queued";
        assert_eq!(Russian.label(reason), "Проверка отменена в очереди");
        assert_eq!(English.label(reason), reason);
        let raw = "ruff: cancelled while queued in demo.py";
        assert_eq!(Russian.label(raw), raw);
    }

    #[test]
    fn runtime_labels_and_warnings_keep_identifiers() {
        for key in [
            "passed",
            "failed",
            "partial",
            "parse failed",
            "cancelled",
            "skipped",
            "queued",
            "findings",
            "discovery",
            "explicit",
            "cache",
            "database",
            "logs",
            "backups",
        ] {
            assert!(
                Russian
                    .label(key)
                    .contains(['а', 'е', 'и', 'о', 'у', 'я', 'ё', 'ы', 'ю', 'э'])
            );
            assert_eq!(English.label(key), key);
        }
        assert_eq!(Russian.label("ruff"), "ruff");
        let issue = "F401 missing from catalog 1.2.3 Bun and Cargo may use project settings.";
        assert_eq!(English.warning(issue), issue);
        assert_eq!(
            Russian.warning(issue),
            "F401 отсутствует в каталоге 1.2.3 Bun и Cargo могут учитывать настройки проекта."
        );
    }
}
