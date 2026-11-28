//! The interface language: Russian or English. `auto` follows Windows' display language (Russian,
//! Ukrainian, Belarusian and Kazakh get Russian, everything else English). The pages get the resolved
//! code and translate themselves (`src/common/i18n.ts`); here are only the shell's own words: the tray,
//! errors and file names.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
        }
    }

    /// The setting (`auto` | `ru` | `en`) to a language.
    pub fn resolve(setting: &str) -> Lang {
        match setting {
            "ru" => Lang::Ru,
            "en" => Lang::En,
            _ => system(),
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(1);

/// The language every `t()` answers in from now on.
pub fn set(lang: Lang) {
    CURRENT.store(if lang == Lang::Ru { 0 } else { 1 }, Ordering::SeqCst);
}

pub fn current() -> Lang {
    if CURRENT.load(Ordering::SeqCst) == 0 { Lang::Ru } else { Lang::En }
}

/// The Russian or the English text, whichever the interface speaks now.
pub fn t(ru: &'static str, en: &'static str) -> &'static str {
    if current() == Lang::Ru { ru } else { en }
}

/// A Windows primary language id (`LANGID & 0x3FF`) that reads Russian comfortably.
pub fn is_russian_reader(primary: u16) -> bool {
    // LANG_RUSSIAN, LANG_UKRAINIAN, LANG_BELARUSIAN, LANG_KAZAKH
    matches!(primary, 0x19 | 0x22 | 0x23 | 0x3F)
}

#[cfg(windows)]
fn system() -> Lang {
    // SAFETY: a plain query without arguments.
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    if is_russian_reader(id & 0x3FF) { Lang::Ru } else { Lang::En }
}

#[cfg(not(windows))]
fn system() -> Lang {
    Lang::En
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_resolve() {
        assert_eq!(Lang::resolve("ru"), Lang::Ru);
        assert_eq!(Lang::resolve("en"), Lang::En);
        assert_eq!(Lang::resolve("ru").code(), "ru");
        // `auto` is whatever Windows says, but always one of the two
        assert!(matches!(Lang::resolve("auto"), Lang::Ru | Lang::En));
    }

    #[test]
    fn russian_readers() {
        assert!(is_russian_reader(0x19));
        assert!(is_russian_reader(0x22));
        assert!(!is_russian_reader(0x09)); // English
        assert!(!is_russian_reader(0x07)); // German
    }

    #[test]
    fn words_follow_the_language() {
        let _turn = crate::testing::serial();
        set(Lang::Ru);
        assert_eq!(t("Выход", "Quit"), "Выход");
        set(Lang::En);
        assert_eq!(t("Выход", "Quit"), "Quit");
    }
}
