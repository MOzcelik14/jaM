//! UI text lookup over the optional shared `craft-i18n` catalogs.
//! Missing translations and builds without catalogs use the English source text.

use std::cell::Cell;
use std::fmt::Display;
use std::sync::{LazyLock, OnceLock};

include!(concat!(env!("OUT_DIR"), "/craft_i18n.rs"));

static I18N: LazyLock<craft_i18n::I18n> = LazyLock::new(|| {
    let offered: Vec<_> = LANGUAGES.iter().map(|l| l.code).collect();
    let (i18n, problems) = craft_i18n::I18n::new(CRAFT_I18N, &offered);
    let _ = problems;
    i18n
});

static SHARED_LANGUAGES: OnceLock<[craft_i18n::Lang; COUNT]> = OnceLock::new();

/// Resolve the fixed picker codes once; hot text lookups only load the cached language handle.
fn shared_languages() -> &'static [craft_i18n::Lang; COUNT] {
    SHARED_LANGUAGES.get_or_init(|| LANGUAGES.each_ref().map(|l| I18N.from_code(l.code).unwrap_or(craft_i18n::Lang::EN)))
}

/// Whether this build embeds a catalog for a supported language.
pub fn available(code: &str) -> bool {
    I18N.from_code(code).is_some()
}

pub struct Language {
    /// BCP 47 code (`"en"`, `"tr"`).
    pub code: &'static str,
    /// The language's own name, for the picker.
    pub name: &'static str,
}

const COUNT: usize = 2;

pub static LANGUAGES: [Language; COUNT] = [Language { code: "en", name: "English" }, Language { code: "tr", name: "Türkçe" }];

/// Saved language value that follows the operating system's language.
pub const SYSTEM_LANGUAGE: &str = "";

// Rendering and preferences use the UI thread, including independent test harnesses.
thread_local! {
    static CURRENT: Cell<usize> = const { Cell::new(0) };
}

/// Switch the calling UI thread's language. [`SYSTEM_LANGUAGE`] follows the system.
pub fn set_language(code: &str) {
    let target = if code == SYSTEM_LANGUAGE { I18N.code(I18N.system_lang()) } else { code };
    CURRENT.set(LANGUAGES.iter().position(|l| l.code.eq_ignore_ascii_case(target) && available(l.code)).unwrap_or(0));
}

/// The current UI language.
#[cfg(test)]
pub fn current() -> &'static Language {
    LANGUAGES.get(CURRENT.get()).unwrap_or(&LANGUAGES[0])
}

/// `text` in the current language (unchanged when it has no translation).
pub fn tr(text: &str) -> &str {
    let lang = shared_languages().get(CURRENT.get()).copied().unwrap_or(craft_i18n::Lang::EN);
    I18N.t(lang, text)
}

/// `text` in the current language with a disambiguating `context`.
pub fn tc<'a>(context: &str, text: &'a str) -> &'a str {
    let lang = shared_languages().get(CURRENT.get()).copied().unwrap_or(craft_i18n::Lang::EN);
    I18N.tc(lang, context, text)
}

/// A command's label by its `id` (`@id` rows, then plain English `label`).
pub fn tid<'a>(id: &str, label: &'a str) -> &'a str {
    let lang = shared_languages().get(CURRENT.get()).copied().unwrap_or(craft_i18n::Lang::EN);
    I18N.tid(lang, id, label)
}

/// `template` translated, with each `{name}` replaced by its value in `args`.
pub fn trf(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let values: Vec<_> = args.iter().map(|(name, value)| (*name, value.to_string())).collect();
    let args: Vec<_> = values.iter().map(|(name, value)| (*name, value.as_str())).collect();
    craft_i18n::fmt(tr(template), &args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parallel_ui_language_context_keeps_its_own_language() {
        set_language("en");
        let turkish = LANGUAGES.iter().position(|language| language.code == "tr").unwrap();
        let barrier = std::sync::Barrier::new(2);
        let (first, second) = std::thread::scope(|scope| {
            let other = scope.spawn(|| {
                CURRENT.set(turkish);
                barrier.wait();
                barrier.wait();
                current().code
            });
            barrier.wait();
            let first = current().code;
            barrier.wait();
            (first, other.join().unwrap())
        });
        assert_eq!((first, second), ("en", "tr"));
    }

    #[test]
    fn turkish_catalog_translates_menus_when_embedded() {
        if option_env!("CRAFT_I18N_DIR").is_some() {
            assert!(available("tr"), "CRAFT_I18N_DIR is set, expected Turkish catalog");
        }
        if available("tr") {
            set_language("tr");
            assert_eq!(tc("menu", "File"), "Dosya");
            assert_eq!(tr("Channel rack"), "Kanal rafı");
            assert_eq!(tr("Settings"), "Ayarlar");
            assert_eq!(tr("Step drums, a bass, chords, a lead and an arpeggio"), "Adım davullar, bas, akorlar, solo ve arpej");
            set_language("en");
        }
    }
}
