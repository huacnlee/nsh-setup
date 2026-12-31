// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The choice of the language that an installer starts in.

use crate::model::{Language, LanguageDetection};

/// How a language was found.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Match {
    /// None matches, so it is the first.
    None,
    /// It is that of the user.
    User,
    /// The command line names it.
    CommandLine,
}

/// What Windows says about the user's language.
pub trait UserLanguage {
    /// The language of the user interface.
    fn ui_language(&self) -> u16;

    /// The language of the user's locale.
    fn locale(&self) -> u16;

    /// The code page of a language, or `None` when it is unknown.
    fn code_page(&self, language: u16) -> Option<u32>;
}

/// Finds the language for the user, and returns its index.
#[must_use]
pub fn choose(
    languages: &[Language],
    detection: LanguageDetection,
    parameter: &str,
    user: &dyn UserLanguage,
) -> (usize, Match) {
    const PRIMARY: u16 = 0x3ff;
    const CHINESE: u16 = 4;
    let find = |matches: &dyn Fn(&Language) -> bool| languages.iter().position(matches);
    if !parameter.is_empty()
        && let Some(index) = find(&|language| language.name.eq_ignore_ascii_case(parameter))
    {
        return (index, Match::CommandLine);
    }
    let id = match detection {
        LanguageDetection::UiLanguage => user.ui_language(),
        LanguageDetection::Locale => user.locale(),
        LanguageDetection::None => return (0, Match::None),
    };
    let index = find(&|language| language.language_id == id).or_else(|| {
        find(&|language| {
            // Simplified and traditional Chinese are one primary language, and have different code pages.
            language.language_id & PRIMARY == id & PRIMARY
                && (id & PRIMARY != CHINESE
                    || user.code_page(language.language_id) == user.code_page(id))
        })
    });
    match index {
        Some(index) if id != 0 => (index, Match::User),
        _ => (0, Match::None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct User(u16);

    impl UserLanguage for User {
        fn ui_language(&self) -> u16 {
            self.0
        }

        fn locale(&self) -> u16 {
            0x407
        }

        fn code_page(&self, language: u16) -> Option<u32> {
            Some(if matches!(language, 0x804 | 0x1004) {
                936
            } else {
                950
            })
        }
    }

    #[test]
    fn chooses_languages() {
        let language = |name: &str, language_id| Language {
            name: name.into(),
            language_id,
            ..Language::default()
        };
        let languages = [
            language("en", 0x409),
            language("hans", 0x804),
            language("hant", 0x404),
            language("de", 0x407),
        ];
        let ui = |id| choose(&languages, LanguageDetection::UiLanguage, "", &User(id));
        assert_eq!(ui(0x809), (0, Match::User));
        assert_eq!(ui(0x1004), (1, Match::User));
        assert_eq!(ui(0xc04), (2, Match::User));
        assert_eq!(ui(0x411), (0, Match::None));
        assert_eq!(
            choose(&languages, LanguageDetection::Locale, "", &User(0x409)),
            (3, Match::User)
        );
        assert_eq!(
            choose(&languages, LanguageDetection::None, "HANT", &User(0x409)),
            (2, Match::CommandLine)
        );
    }
}
