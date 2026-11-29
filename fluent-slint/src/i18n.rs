//! EN / VI dictionaries ported from the web version (580 keys each).
use std::collections::HashMap;

pub struct I18n {
    en: HashMap<String, String>,
    vi: HashMap<String, String>,
    pub lang: String,
}

impl I18n {
    pub fn new(lang: &str) -> I18n {
        let en = serde_json::from_str(include_str!("../i18n/en.json")).unwrap_or_default();
        let vi = serde_json::from_str(include_str!("../i18n/vi.json")).unwrap_or_default();
        I18n { en, vi, lang: lang.to_string() }
    }
    pub fn t(&self, key: &str) -> String {
        let d = if self.lang == "vi" { &self.vi } else { &self.en };
        d.get(key).or_else(|| self.en.get(key)).cloned().unwrap_or_else(|| key.to_string())
    }
    pub fn tv(&self, key: &str, vars: &[(&str, String)]) -> String {
        let mut s = self.t(key);
        for (k, v) in vars {
            s = s.replace(&format!("{{{}}}", k), v);
        }
        s
    }
}
