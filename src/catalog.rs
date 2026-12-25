use super::*;
use regex::RegexSet;
use std::sync::LazyLock;
static TOPICS: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new([
r"(?i)bandit|unsafe|security|password|injection|secret|insecure|cryptograph|hardcoded.token|vulnerab|untrusted",
r"(?i)\b(?:import\w*|module\w*|crate|dependency|dependencies|package)\b|isort",
r"(?i)\b(?:types?|typing|typed|annotations?|generics?|protocol|subclass|cast|trait|lifetime|inference|incompatible|signature|overload|argument|parameter)\b|flake8-pyi",
r"(?i)\b(?:exceptions?|raise\w*|except|catch|panic\w*|unwrap\w*|errors?|result|try)\b",
r"(?i)async|await|concurren|thread|coroutine|blocking|mutex|deadlock|future\b",
r"(?i)\bperf\b|performance|inefficient|allocat|redundant|clone|unnecessary.copy|slow|quadratic",
r"(?i)docstring|documentation|pydocstyle|\bdocs?\b|markdown|comment",
r"(?i)pytest|unittest|\btests?\b|assert",
r"(?i)style|naming|name.case|whitespace|indent|formatting|pep8|capitaliz|line.too.long|snake.case|camel.case",
r"(?i)unused|never.used|dead.code|unreachable|never.read|never.constructed",
r"(?i)correctness|suspicious|complexity|bugbear|invalid|undefined|unresolved|missing|unbound|impossible|always|comparison|boolean|condition|overflow|infinite|out.of.bounds",
]).expect("static topics")
});
fn names(l: Locale) -> Vec<String> {
    [
        l.t("All topics", "Все темы"),
        l.t("Security", "Безопасность"),
        l.t("Imports and modules", "Импорт и модули"),
        l.t("Types and annotations", "Типы и аннотации"),
        l.t("Errors and exceptions", "Ошибки и исключения"),
        l.t("Async and concurrency", "Асинхронность и потоки"),
        l.t("Performance", "Производительность"),
        l.t("Documentation", "Документация"),
        l.t("Tests", "Тесты"),
        l.t("Naming and style", "Имена и стиль"),
        l.t("Unused code", "Неиспользуемый код"),
        l.t("Logic and reliability", "Логика и надёжность"),
        l.t("Other", "Прочее"),
    ]
    .map(String::from)
    .into()
}
fn selected(tool: &str, draft: &Value, parent: &Value, r: &Value) -> bool {
    let code = string(&r["code"]);
    let selectors = |k: &str| rows(&draft[k]).iter().chain(rows(&parent[k]));
    if tool == "ruff"
        && r["preview"] == true
        && (draft["preview"] != true || !selectors("rules").any(|v| v == &code))
    {
        return false;
    }
    let score = |k: &str| {
        selectors(k)
            .filter_map(|id| {
                let id = id.as_str()?;
                if id == code {
                    Some(usize::MAX)
                } else if id.eq_ignore_ascii_case("all") {
                    Some(0)
                } else if tool == "ruff" && !id.is_empty() && code.starts_with(id) {
                    Some(id.len())
                } else if tool == "clippy" && r["group"] == id {
                    Some(1)
                } else {
                    None
                }
            })
            .max()
    };
    score("rules") > score("ignore")
}
fn tag(pack: &mut Value) {
    if let Some(rules) = pack["rules"].as_array_mut() {
        for r in rules {
            let source = ["code", "group", "en"]
                .map(|k| string(&r[k]))
                .join(" ")
                .replace('_', " ");
            let mut tags = TOPICS
                .matches(&source)
                .iter()
                .map(|i| i + 1)
                .collect::<Vec<_>>();
            if tags.is_empty() {
                tags.push(TOPICS.len() + 1)
            }
            r["topics"] = json!(tags);
        }
    }
}
impl Workspace {
    pub fn catalog_tool(&self) -> String {
        self.desk
            .preset
            .split('-')
            .next()
            .unwrap_or_default()
            .into()
    }
    pub fn load_catalog(&mut self, w: &mut Window, c: &mut Cx) {
        self.put("query", "", w, c);
        self.area("signed", "", w, c);
        self.call(
            "catalog",
            json!(self.catalog_tool()),
            w,
            c,
            |s, mut v, _, _| {
                tag(&mut v);
                s.desk.data = json!({"pack":v,"filter":0,"page":0,"group":"","topic":0,"query":""});
            },
        )
    }
    fn mark(&mut self, codes: &[String], on: bool, w: &mut Window, c: &mut Cx) {
        for k in ["rules", "ignore"] {
            let mut a = rows(&self.desk.draft[k]).to_vec();
            a.retain(|v| !codes.contains(&string(v)));
            if (k == "rules") == on {
                a.extend(codes.iter().map(|k| json!(k)))
            }
            self.desk.draft[k] = json!(a);
            self.put(k, join(&self.desk.draft[k]), w, c)
        }
        self.desk
            .drafts
            .insert(self.desk.preset.clone(), self.desk.draft.clone());
    }
    pub fn catalog(&self, c: &Cx) -> Div {
        let l = self.locale;
        let d = &self.desk.data;
        let pack = &d["pack"];
        let tool = self.catalog_tool();
        let draft = &self.desk.draft;
        let parent = &self.desk.settings["presets"][string(&draft["parent"])];
        let filters = [
            l.t("All rules", "Все правила"),
            l.t("Selected", "Выбранные"),
            l.t("Unselected", "Остальные"),
            l.t("Preview", "Экспериментальные"),
        ];
        let topics = names(l);
        let topic = d["topic"].as_u64().unwrap_or(0) as usize;
        let all = l.t("All groups", "Все группы");
        let rules = rows(&pack["rules"]);
        let mut groups = rules
            .iter()
            .map(|r| string(&r["group"]))
            .collect::<Vec<_>>();
        groups.sort();
        groups.dedup();
        groups.insert(0, all.into());
        let query = string(&d["query"]);
        let filtered = rules
            .iter()
            .filter(|r| {
                (topic == 0 || rows(&r["topics"]).contains(&d["topic"]))
                    && (d["group"] == "" || d["group"] == r["group"])
                    && match d["filter"].as_u64() {
                        Some(1) => selected(&tool, draft, parent, r),
                        Some(2) => !selected(&tool, draft, parent, r),
                        Some(3) => r["preview"] == true,
                        _ => true,
                    }
                    && (query.is_empty()
                        || ["code", "group", "en", "ru"]
                            .iter()
                            .any(|k| string(&r[k]).to_lowercase().contains(&query)))
            })
            .collect::<Vec<_>>();
        let can_edit = |r: &Value| {
            draft["project_mode"] != true
                && !(tool == "ruff" && r["preview"] == true && draft["preview"] != true)
                && !rows(&parent["ignore"]).contains(&r["code"])
        };
        let page =
            (d["page"].as_u64().unwrap_or(0) as usize).min(filtered.len().saturating_sub(1) / 30);
        let controls = line()
            .child(nav(
                "to-draft",
                l.t("Back to draft", "К черновику"),
                Page::Presets,
                c,
            ))
            .child(title(self.desk.preset.clone()))
            .child(hint(
                format!(
                    "{}    {}   ·   {}",
                    string(&pack["upstream"]),
                    string(&pack["version"]),
                    filtered.len()
                ),
                c,
            ))
            .child(div().flex_1())
            .child(act(
                "catalog-install",
                l.t("Update catalog", "Обновить каталог"),
                c,
                |s, _, _| s.desk.data["update"] = true.into(),
            ));
        if d["update"] == true {
            return stack().child(controls).child(self.package_panel(true, c));
        }
        let pager = h_flex()
            .gap_1()
            .flex_shrink_0()
            .child(
                act("previous-rules", "←", c, move |s, _, _| {
                    s.desk.data["page"] = json!(page.saturating_sub(1))
                })
                .disabled(page == 0),
            )
            .child(format!("{}", page + 1))
            .child(
                act("next-rules", "→", c, move |s, _, _| {
                    s.desk.data["page"] = json!(page + 1)
                })
                .disabled((page + 1) * 30 >= filtered.len()),
            );
        let mut body = stack().child(controls).child(
            line()
                .items_end()
                .child(self.field(
                    "query",
                    l.t("Rule, description or group", "Правило, описание или группа"),
                    c,
                ))
                .child(act(
                    "search-rules",
                    l.t("Search", "Поиск"),
                    c,
                    |s, _, c| {
                        s.desk.data["page"] = 0.into();
                        s.desk.data["query"] = json!(s.read("query", c).to_lowercase())
                    },
                ))
                .child(select(
                    "topics",
                    topics[topic].clone(),
                    topics.clone(),
                    c,
                    move |s, v, _, _| {
                        s.desk.data["topic"] =
                            json!(topics.iter().position(|t| *t == v).unwrap_or_default());
                        s.desk.data["page"] = 0.into()
                    },
                ))
                .child(select(
                    "groups",
                    if d["group"] == "" {
                        all.into()
                    } else {
                        string(&d["group"])
                    },
                    groups,
                    c,
                    move |s, v, _, _| {
                        s.desk.data["group"] = json!(if v == all { String::new() } else { v });
                        s.desk.data["page"] = 0.into()
                    },
                )),
        );
        let mut bar = line().children(filters.into_iter().enumerate().map(|(i, name)| {
            act(format!("filter-{i}"), name, c, move |s, _, _| {
                s.desk.data["filter"] = json!(i);
                s.desk.data["page"] = 0.into()
            })
            .selected(d["filter"] == i)
        }));
        if topic > 0 || d["group"] != "" {
            for (on, label) in [
                (true, l.t("Select filtered", "Выбрать найденные")),
                (false, l.t("Ignore filtered", "Исключить найденные")),
            ] {
                let codes = filtered
                    .iter()
                    .filter(|r| can_edit(r))
                    .map(|r| string(&r["code"]))
                    .collect::<Vec<_>>();
                if !codes.is_empty() {
                    bar = bar.child(act(format!("batch-{on}"), label, c, move |s, w, c| {
                        s.mark(&codes, on, w, c);
                        s.desk.data["page"] = 0.into()
                    }))
                }
            }
        }
        body = body.child(bar.child(div().flex_1()).child(pager));
        for r in filtered.iter().skip(page * 30).take(30) {
            let id = string(&r["code"]);
            let enabled = selected(&tool, draft, parent, r);
            body = body.child(
                line()
                    .child(
                        act(format!("rule-{id}"), id.clone(), c, move |s, w, c| {
                            s.mark(std::slice::from_ref(&id), !enabled, w, c)
                        })
                        .selected(enabled)
                        .disabled(!can_edit(r))
                        .tooltip(format!(
                            "{}\n{}",
                            string(&r["en"]),
                            string(&r["url"])
                        )),
                    )
                    .child(hint(
                        format!(
                            "{} {}",
                            string(&r["group"]),
                            if r["preview"] == true { "β" } else { "" }
                        ),
                        c,
                    ))
                    .child(div().flex_1().child(string(
                        if l == Locale::Russian && r["ru"].is_string() {
                            &r["ru"]
                        } else {
                            &r["en"]
                        },
                    ))),
            )
        }
        body
    }
}
#[cfg(test)]
mod tests {
    use serde_json::json;
    #[test]
    fn inherited_rule_precedence_and_preview() {
        let p = json!({"rules":["F"],"ignore":["F4"]});
        let mut d = json!({"rules":["F401"]});
        let mut r = json!({"code":"F401"});
        assert!(super::selected("ruff", &d, &p, &r));
        r["preview"] = true.into();
        assert!(!super::selected("ruff", &d, &p, &r));
        d["preview"] = true.into();
        assert!(super::selected("ruff", &d, &p, &r));
        d["ignore"] = json!(["F401"]);
        assert!(!super::selected("ruff", &d, &p, &r));
    }
    #[test]
    fn topics_overlap() {
        let mut pack = json!({"rules":[{"code":"F401","en":"unused import"}]});
        super::tag(&mut pack);
        assert_eq!(pack["rules"][0]["topics"], json!([2, 10]));
    }

    #[test]
    fn inherited_groups_and_ignores_apply_to_clippy_and_ty() {
        let rule = json!({"code":"F401","group":"pedantic"});
        assert!(super::selected(
            "clippy",
            &json!({}),
            &json!({"rules":["pedantic"]}),
            &rule
        ));
        assert!(!super::selected(
            "ty",
            &json!({"rules":["all"]}),
            &json!({"ignore":["F401"]}),
            &rule
        ));
    }

    #[test]
    fn ty_preview_is_independent_of_ruff_preview() {
        let rule = json!({"code":"F401","preview":true});
        let draft = json!({"rules":["F401"],"preview":false});
        assert!(super::selected("ty", &draft, &json!({}), &rule));
        assert!(!super::selected("ruff", &draft, &json!({}), &rule));
    }

    #[test]
    fn every_bundled_rule_has_a_localized_topic() {
        let mut unknown = json!({"rules":[{"code":"ZZ99"}]});
        super::tag(&mut unknown);
        for locale in super::Locale::OPTIONS {
            let names = super::names(locale);
            assert_eq!(unknown["rules"][0]["topics"], json!([names.len() - 1]));
            for data in [
                include_str!("../crates/core/packs/ruff.json"),
                include_str!("../crates/core/packs/clippy.json"),
                include_str!("../crates/core/packs/ty.json"),
            ] {
                let mut pack = serde_json::from_str(data).unwrap();
                super::tag(&mut pack);
                let rules = pack["rules"].as_array().unwrap();
                assert!(!rules.is_empty());
                for rule in rules {
                    let topics = rule["topics"].as_array().unwrap();
                    assert!(!topics.is_empty());
                    for topic in topics {
                        let i = topic.as_u64().unwrap() as usize;
                        assert!(i > 0 && !names[i].is_empty());
                    }
                }
            }
        }
    }
}
