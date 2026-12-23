use crate::settings::Language;
use std::sync::atomic::{AtomicBool, Ordering};

static VIETNAMESE: AtomicBool = AtomicBool::new(false);

pub fn set_language(lang: Language) {
    let vi = match lang {
        Language::English => false,
        Language::Vietnamese => true,
        Language::System => crate::platform::system_is_vietnamese(),
    };
    VIETNAMESE.store(vi, Ordering::Relaxed);
}

/// Pick the English or Vietnamese string for the active UI language.
pub fn t(en: &'static str, vi: &'static str) -> &'static str {
    if VIETNAMESE.load(Ordering::Relaxed) { vi } else { en }
}
