import type { Translate } from "./model";

const labels: Record<string, string> = {
    error: "Ошибка",
    warning: "Предупреждение",
    info: "Информация",
    new: "Новое",
    existing: "Прежнее",
    resolved: "Устранено",
    ambiguous: "Неоднозначное сравнение",
    threshold: "Порог превышен",
    excluded: "Есть исключённые замечания",
    baseline: "Нет совместимой базы",
    missing: "Отсутствуют инструменты",
    incomplete: "Неполная проверка",
    passed: "Проверка пройдена",
    findings: "Есть замечания",
    failed: "Ошибка запуска",
    partial: "Частичный результат",
    "parse failed": "Ошибка разбора",
    cancelled: "Отменено",
    "timed out": "Время проверки истекло",
    skipped: "Пропущено",
    active: "Действует",
    orphaned: "Путь не найден",
    unused: "Не используется",
    disabled: "Отключено",
    expired: "Срок истёк",
    queued: "В очереди",
    global: "Общие настройки",
    project: "Проект",
    discovery: "Автоопределение",
    explicit: "Выбран вручную",
    Agent: "Агент",
    User: "Пользователь",
    Desktop: "Приложение",
    database: "База данных",
    cache: "Кеш",
    temporary: "Временные файлы",
    logs: "Журналы",
    backups: "Резервные копии",
    preview: "Пробный запуск",
};
export function label(key: string, t: Translate) {
    return Object.hasOwn(labels, key) ? t(key, labels[key]) : key;
}
const warnings: Record<string, string> = {
    "External cache unavailable. Using local cache.":
        "Внешний кеш недоступен. Используется локальный кеш.",
    "Bun and Cargo may use project settings.": "Bun и Cargo могут учитывать настройки проекта.",
    "Cargo scans the project and filters diagnostics by path.":
        "Cargo проверяет весь проект и фильтрует сообщения по пути.",
    "Pinned run has different coverage": "Закреплённая проверка охватывает другую область",
    "Comparison unavailable for external project settings.":
        "Сравнение недоступно при использовании внешних настроек проекта.",
    "Incomplete run": "Проверка не завершена",
    " requires Ruff preview": " требует экспериментального режима Ruff",
    " missing from catalog ": " отсутствует в каталоге ",
    "Catalog targets ": "Версия в каталоге ",
    ". Installed version: ": ". Установленная версия ",
};
export function warning(text: string, t: Translate) {
    let message = text;
    for (const [en, ru] of Object.entries(warnings)) {
        message = message.replaceAll(en, t(en, ru));
    }
    return message.trim();
}
