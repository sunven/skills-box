//! Process-wide UI locale.
//!
//! The backend translates its own user-facing copy (ADR 0045), so constructors
//! and task messages read the active locale from here instead of taking it as a
//! parameter. The value is resolved once at startup and replaced by `set_locale`;
//! copy already produced keeps the language it was written in.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Locale {
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en")]
    En,
}

impl Locale {
    pub const ALL: [Locale; 2] = [Locale::ZhCn, Locale::En];

    pub fn as_str(self) -> &'static str {
        match self {
            Locale::ZhCn => "zh-CN",
            Locale::En => "en",
        }
    }

    fn index(self) -> u8 {
        match self {
            Locale::ZhCn => 0,
            Locale::En => 1,
        }
    }

    fn from_index(index: u8) -> Self {
        match index {
            1 => Locale::En,
            _ => Locale::ZhCn,
        }
    }

    /// Maps an OS or hand-written tag (`zh`, `zh-Hans-CN`, `en-US`) onto a
    /// supported locale. Any Chinese tag resolves to Simplified Chinese, the
    /// only Chinese the app ships.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let tag = tag.trim().to_ascii_lowercase();
        if tag.starts_with("zh") {
            Some(Locale::ZhCn)
        } else if tag.starts_with("en") {
            Some(Locale::En)
        } else {
            None
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Locale {
    Locale::from_index(CURRENT.load(Ordering::SeqCst))
}

pub fn set(locale: Locale) {
    CURRENT.store(locale.index(), Ordering::SeqCst);
}

/// Saved preference first, then the OS language, then Simplified Chinese.
pub fn resolve(saved: Option<&str>) -> Locale {
    saved
        .and_then(Locale::from_tag)
        .or_else(|| sys_locale::get_locale().as_deref().and_then(Locale::from_tag))
        .unwrap_or(Locale::ZhCn)
}

/// Resolves and installs the startup locale. Called before the webview loads so
/// the renderer can read it synchronously.
pub fn init(saved: Option<&str>) -> Locale {
    let locale = resolve(saved);
    set(locale);
    locale
}

/// Joins items with the active locale's enumeration separator.
///
/// A `tr!` argument must not carry a separator: the separator lives outside the
/// translated template, so a pre-joined string would freeze it into one
/// language and leave Chinese punctuation in English copy.
pub fn join_list<S: AsRef<str>>(items: &[S]) -> String {
    join_with(items, match current() {
        Locale::ZhCn => "、",
        Locale::En => ", ",
    })
}

/// Joins clauses with the active locale's clause separator.
pub fn join_clauses<S: AsRef<str>>(items: &[S]) -> String {
    join_with(items, match current() {
        Locale::ZhCn => "；",
        Locale::En => "; ",
    })
}

fn join_with<S: AsRef<str>>(items: &[S], separator: &str) -> String {
    items
        .iter()
        .map(AsRef::as_ref)
        .collect::<Vec<_>>()
        .join(separator)
}

/// Injects the resolved locale after the global object exists but before the
/// document is parsed and before any page script runs, so the renderer reads it
/// synchronously and never paints a frame in another language.
pub struct LocalePlugin {
    locale: Locale,
}

impl LocalePlugin {
    pub fn new(locale: Locale) -> Self {
        Self { locale }
    }

    fn script(&self) -> String {
        // Tauri runs this inside its own IIFE, so the globals must be explicit.
        format!(
            "window.__SKILLS_BOX_LOCALE__ = {}; window.__SKILLS_BOX_PLATFORM__ = {};",
            serde_json::to_string(self.locale.as_str()).expect("locale tags are plain ASCII"),
            serde_json::to_string(std::env::consts::OS).expect("OS tag is plain ASCII")
        )
    }
}

impl<R: tauri::Runtime> tauri::plugin::Plugin<R> for LocalePlugin {
    fn name(&self) -> &'static str {
        "locale"
    }

    fn initialization_script(&self) -> Option<String> {
        Some(self.script())
    }
}

/// Translates into the process locale.
///
/// `t!` returns `Cow<str>` and would otherwise read rust-i18n's own global, so
/// every call passes the locale explicitly. The process global stays the single
/// source of truth, and nothing mutates rust-i18n's global — which parallel
/// tests would race on.
#[macro_export]
macro_rules! tr {
    ($key:literal) => {
        ::rust_i18n::t!($key, locale = $crate::i18n::current().as_str()).into_owned()
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        ::rust_i18n::t!(
            $key,
            locale = $crate::i18n::current().as_str(),
            $($name = $value),+
        )
        .into_owned()
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_map_onto_supported_locales() {
        assert_eq!(Locale::from_tag("zh-CN"), Some(Locale::ZhCn));
        assert_eq!(Locale::from_tag("zh-Hans-CN"), Some(Locale::ZhCn));
        assert_eq!(Locale::from_tag("zh-TW"), Some(Locale::ZhCn));
        assert_eq!(Locale::from_tag(" EN-us "), Some(Locale::En));
        assert_eq!(Locale::from_tag("ja-JP"), None);
        assert_eq!(Locale::from_tag(""), None);
    }

    #[test]
    fn a_saved_preference_wins_over_the_system_language() {
        assert_eq!(resolve(Some("en")), Locale::En);
        assert_eq!(resolve(Some("zh-CN")), Locale::ZhCn);
    }

    #[test]
    fn an_unsupported_saved_preference_falls_through() {
        // Not a supported tag, so the OS language decides; the assertion only
        // pins that an unknown value is never treated as a locale of its own.
        assert!(Locale::ALL.contains(&resolve(Some("ja-JP"))));
    }

    #[test]
    fn the_startup_plugin_assigns_the_global_explicitly() {
        // The script is wrapped in an IIFE by Tauri, so an implicit global
        // would not reach the page.
        assert_eq!(
            LocalePlugin::new(Locale::En).script(),
            format!(
                "window.__SKILLS_BOX_LOCALE__ = \"en\"; window.__SKILLS_BOX_PLATFORM__ = \"{}\";",
                std::env::consts::OS
            )
        );
    }

    #[test]
    fn serde_uses_the_tags_the_renderer_sends() {
        assert_eq!(serde_json::to_string(&Locale::ZhCn).unwrap(), "\"zh-CN\"");
        assert_eq!(serde_json::to_string(&Locale::En).unwrap(), "\"en\"");
        assert_eq!(
            serde_json::from_str::<Locale>("\"zh-CN\"").unwrap(),
            Locale::ZhCn
        );
        assert!(serde_json::from_str::<Locale>("\"ja-JP\"").is_err());
    }

    #[test]
    fn index_round_trips() {
        for locale in Locale::ALL {
            assert_eq!(Locale::from_index(locale.index()), locale);
        }
    }
}

#[cfg(test)]
mod catalog_tests {
    use std::collections::BTreeSet;

    fn placeholders(value: &str) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut rest = value;
        while let Some(start) = rest.find("%{") {
            rest = &rest[start + 2..];
            let Some(end) = rest.find('}') else { break };
            found.insert(rest[..end].to_string());
            rest = &rest[end + 1..];
        }
        found
    }

    /// A key or placeholder missing from `en` would silently fall back to
    /// Chinese, so the catalogs are compared rather than trusted.
    #[test]
    fn locales_carry_the_same_keys_and_placeholders() {
        let zh: serde_json::Value =
            serde_json::from_str(include_str!("../locales/zh-CN.json")).unwrap();
        let en: serde_json::Value =
            serde_json::from_str(include_str!("../locales/en.json")).unwrap();
        let zh = zh.as_object().unwrap();
        let en = en.as_object().unwrap();

        let missing: Vec<&String> = zh.keys().filter(|key| !en.contains_key(*key)).collect();
        let extra: Vec<&String> = en.keys().filter(|key| !zh.contains_key(*key)).collect();
        assert!(missing.is_empty(), "en is missing: {missing:?}");
        assert!(extra.is_empty(), "en has keys zh does not: {extra:?}");

        for (key, zh_value) in zh {
            let zh_value = zh_value.as_str().unwrap();
            let en_value = en[key].as_str().unwrap();
            assert_eq!(
                placeholders(zh_value),
                placeholders(en_value),
                "placeholders differ for {key}"
            );
        }
    }

    /// Guards against a catalog that parses as JSON but is not what `t!` loads.
    #[test]
    fn both_catalogs_resolve_through_the_macro() {
        assert_eq!(
            crate::tr!("error.agent_invalid.message"),
            "agent 标识无效。"
        );
        assert_eq!(
            ::rust_i18n::t!("error.agent_invalid.message", locale = "en").into_owned(),
            "Invalid Agent identifier."
        );
        assert_eq!(
            ::rust_i18n::t!(
                "error.skill_read_timeout.message",
                locale = "en",
                what = "skill detail",
                seconds = 30
            )
            .into_owned(),
            "Reading skill detail timed out after 30 seconds."
        );
    }

    /// A `tr!` key missing from the catalog silently falls back to the key
    /// text, so every literal used in the crate is checked against zh-CN.
    /// This is the regression net for the batch that renamed
    /// `native.claude.manifest_read_failed` to `native.manifest_read_failed`
    /// while one args-bearing call site kept the old name.
    #[test]
    fn every_key_used_in_the_crate_exists_in_the_catalog() {
        fn collect(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("src is readable").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    collect(&path, out);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    out.push(path);
                }
            }
        }

        let zh: serde_json::Value =
            serde_json::from_str(include_str!("../locales/zh-CN.json")).unwrap();
        let zh = zh.as_object().unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        collect(&root, &mut files);
        assert!(!files.is_empty(), "no sources found under {root:?}");
        let mut missing = Vec::new();
        for file in files {
            let source = std::fs::read_to_string(&file).unwrap();
            let mut rest = source.as_str();
            while let Some(start) = rest.find("tr!(\"") {
                // `include_str!(` ends in `tr!(` too; a real call is preceded
                // by a boundary (`(`, `:`, `!`, whitespace), not an identifier.
                if let Some(prev) = rest[..start].chars().next_back()
                    && (prev.is_alphanumeric() || prev == '_')
                {
                    rest = &rest[start + 5..];
                    continue;
                }
                let after = &rest[start + 4..];
                let body = &after[1..];
                let Some(end) = body.find('"') else { break };
                let key = &body[..end];
                if !zh.contains_key(key) {
                    missing.push(format!("{}: {key}", file.display()));
                }
                rest = &body[end..];
            }
        }
        assert!(
            missing.is_empty(),
            "tr! keys missing from the catalog: {missing:?}"
        );
    }
}
