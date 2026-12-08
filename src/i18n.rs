//! Runtime HTML and messages follow the host locale, independently of output language.
use openidea_plugin::host;
use std::collections::BTreeMap;

pub fn catalog() -> BTreeMap<String, String> {
    let locale = host::locale();
    if locale.eq_ignore_ascii_case("zh-CN") || locale == "zh" {
        return BTreeMap::new();
    }
    let mut map: BTreeMap<String, String> =
        serde_json::from_str(include_str!("../locales/en.json")).unwrap_or_default();
    let extra = match locale.as_str() {
        "zh-TW" | "zh-HK" => Some(include_str!("../locales/zh-TW.json")),
        s if s.starts_with("fr") => Some(include_str!("../locales/fr.json")),
        s if s.starts_with("ko") => Some(include_str!("../locales/ko.json")),
        s if s.starts_with("pl") => Some(include_str!("../locales/pl.json")),
        s if s.starts_with("pt") => Some(include_str!("../locales/pt.json")),
        s if s.starts_with("es") => Some(include_str!("../locales/es.json")),
        s if s.starts_with("tr") => Some(include_str!("../locales/tr.json")),
        _ => None,
    };
    if let Some(extra) = extra {
        map.extend(serde_json::from_str::<BTreeMap<String, String>>(extra).unwrap_or_default());
    }
    map
}

pub fn text(source: &str) -> String {
    let mut result = source.to_owned();
    let catalog = catalog();
    let mut entries: Vec<_> = catalog.iter().collect();
    entries.sort_by_key(|(key, _)| std::cmp::Reverse(key.len()));
    for (key, value) in entries {
        result = result.replace(key, value);
    }
    result
}
