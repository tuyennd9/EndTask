//! One language shared by the UI, native menus and worker diagnostics.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "vi")]
    Vietnamese,
    #[serde(rename = "en")]
    English,
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

impl Language {
    pub fn apply(self) {
        ENGLISH.store(self == Self::English, Ordering::Relaxed);
    }
}

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

macro_rules! tr {
    ($vi:literal,$en:literal $(,)?) => {
        if $crate::i18n::is_english() {
            $en
        } else {
            $vi
        }
    };
}

// Both format strings are checked at compile time. Only the chosen one is rendered.
macro_rules! tr_format {
    ($vi:literal,$en:literal $(,$arg:expr)* $(,)?) => {
        if $crate::i18n::is_english() { format!($en $(,$arg)*) } else { format!($vi $(,$arg)*) }
    };
}
