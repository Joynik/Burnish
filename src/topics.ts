import type { Translate } from "./model";

export function topicNames(t: Translate) {
    return [
        t("All topics", "Все темы"),
        t("Security", "Безопасность"),
        t("Imports and modules", "Импорт и модули"),
        t("Types and annotations", "Типы и аннотации"),
        t("Errors and exceptions", "Ошибки и исключения"),
        t("Async and concurrency", "Асинхронность и потоки"),
        t("Performance", "Производительность"),
        t("Documentation", "Документация"),
        t("Tests", "Тесты"),
        t("Naming and style", "Имена и стиль"),
        t("Unused code", "Неиспользуемый код"),
        t("Logic and reliability", "Логика и надёжность"),
        t("Other", "Прочее"),
    ];
}

// Topics can overlap. Use upstream text so switching UI language never changes membership.
const patterns = [
    /bandit|unsafe|security|password|injection|secret|insecure|cryptograph|hardcoded.token|vulnerab|untrusted/i,
    /\b(?:import\w*|module\w*|crate|dependency|dependencies|package)\b|isort/i,
    /\b(?:types?|typing|typed|annotations?|generics?|protocol|subclass|cast|trait|lifetime|inference|incompatible|signature|overload|argument|parameter)\b|flake8-pyi/i,
    /\b(?:exceptions?|raise\w*|except|catch|panic\w*|unwrap\w*|errors?|result|try)\b/i,
    /async|await|concurren|thread|coroutine|blocking|mutex|deadlock|future\b/i,
    /\bperf\b|performance|inefficient|allocat|redundant|clone|unnecessary.copy|slow|quadratic/i,
    /docstring|documentation|pydocstyle|\bdocs?\b|markdown|comment/i,
    /pytest|unittest|\btests?\b|assert/i,
    /style|naming|name.case|whitespace|indent|formatting|pep8|capitaliz|line.too.long|snake.case|camel.case/i,
    /unused|never.used|dead.code|unreachable|never.read|never.constructed/i,
    /correctness|suspicious|complexity|bugbear|invalid|undefined|unresolved|missing|unbound|impossible|always|comparison|boolean|condition|overflow|infinite|out.of.bounds/i,
];
export function topics(rule: { code: string; group: string; en: string }) {
    const source = [rule.code, rule.group, rule.en].join(" ").replaceAll("_", " ");
    const hits = patterns.flatMap((pattern, i) => (pattern.test(source) ? [i + 1] : []));
    return hits.length ? hits : [patterns.length + 1];
}
