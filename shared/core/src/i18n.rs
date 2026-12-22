//! Minimal runtime localization for Rust-side user-facing strings.
//!
//! English source strings are the message ids (gettext style). The translated
//! catalogs are the same `.po` file Slint bundles for `@tr` strings in the UI,
//! embedded at compile time and parsed once on first use. When the current
//! language is English, or a message has no Russian translation, the message
//! id itself is shown, so untranslated strings degrade to English instead of
//! disappearing.
//!
//! The language is process-global: the GUI switches it from the language
//! selector, the CLI picks it up from the environment in [`init`].
//!
//! The catalog belongs to the application: it registers its `.po` text once
//! with [`register_catalog`] (its own `i18n` module does this before any
//! language switch), so this crate stays free of per-app files.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

const EN: usize = 0;
const RU: usize = 1;
const ZH: usize = 2;

static LANGUAGE: AtomicUsize = AtomicUsize::new(EN);

/// Catalog texts registered by the application: the same `.po` files
/// Slint bundles for `@tr` strings. The header entry and any UI-only entries
/// are harmless here: lookups are by exact msgid.
static RU_CATALOG_PO: OnceLock<&'static str> = OnceLock::new();
static ZH_CATALOG_PO: OnceLock<&'static str> = OnceLock::new();

/// Register one of the application's `.po` texts; the catalog language is
/// read from its `Language:` header (`ru` or `zh`). Only the first call
/// per language counts. A catalog without a language header is treated
/// as Russian, the only language registered before Chinese existed.
pub fn register_catalog(po: &'static str) {
    if po.contains("\"Language: zh") {
        let _ = ZH_CATALOG_PO.set(po);
    } else {
        let _ = RU_CATALOG_PO.set(po);
    }
}

static RU_CATALOG: OnceLock<HashMap<String, String>> = OnceLock::new();
static ZH_CATALOG: OnceLock<HashMap<String, String>> = OnceLock::new();

fn language_from_code(code: &str) -> usize {
    let code = code.trim().to_ascii_lowercase();
    if code.starts_with("ru") {
        RU
    } else if code.starts_with("zh") {
        ZH
    } else {
        EN
    }
}

/// Pick the initial language from the environment: `STADIA_LANG` wins when
/// set, otherwise `LC_ALL`, then `LANG` (`ru*` Russian, `zh*` Chinese); anything
/// else, including no variables at all, is English.
pub fn init() {
    for variable in ["STADIA_LANG", "LC_ALL", "LANG"] {
        if let Ok(value) = std::env::var(variable) {
            if !value.trim().is_empty() {
                LANGUAGE.store(language_from_code(&value), Ordering::Relaxed);
                return;
            }
        }
    }
    LANGUAGE.store(EN, Ordering::Relaxed);
}

/// Switch the language by code (`"ru"`, `"zh"`, `"en"`, ...). Unknown
/// codes fall back to English.
pub fn set_language(code: &str) {
    LANGUAGE.store(language_from_code(code), Ordering::Relaxed);
}

/// Current language code: `"en"`, `"ru"` or `"zh"`. This is also the name
/// Slint's bundled translations are selected by.
pub fn language() -> &'static str {
    match LANGUAGE.load(Ordering::Relaxed) {
        RU => "ru",
        ZH => "zh",
        _ => "en",
    }
}

/// Index of the current language in the UI selector
/// (0 = English, 1 = Russian, 2 = Chinese).
pub fn language_index() -> i32 {
    LANGUAGE.load(Ordering::Relaxed) as i32
}

/// Translate a message id into the current language.
pub fn t(msgid: &str) -> String {
    let catalog = match LANGUAGE.load(Ordering::Relaxed) {
        RU => RU_CATALOG
            .get_or_init(|| parse_po(RU_CATALOG_PO.get().copied().unwrap_or_default())),
        ZH => ZH_CATALOG
            .get_or_init(|| parse_po(ZH_CATALOG_PO.get().copied().unwrap_or_default())),
        _ => return msgid.to_owned(),
    };
    catalog
        .get(msgid)
        .filter(|translation| !translation.is_empty())
        .cloned()
        .unwrap_or_else(|| msgid.to_owned())
}

/// Translate a message id and substitute `{}` placeholders with `args` in
/// order. Placeholders without a matching argument are left as-is, and
/// substituted values are never rescanned, so an argument containing `{}`
/// stays literal.
pub fn tf(msgid: &str, args: &[&dyn Display]) -> String {
    let template = t(msgid);
    let mut out = String::with_capacity(template.len());
    let mut rest = template.as_str();
    let mut args = args.iter();
    while let Some(position) = rest.find("{}") {
        out.push_str(&rest[..position]);
        match args.next() {
            Some(arg) => out.push_str(&arg.to_string()),
            None => out.push_str("{}"),
        }
        rest = &rest[position + 2..];
    }
    out.push_str(rest);
    out
}

/// Parse the subset of PO format this project ships: `msgid`/`msgstr` pairs
/// with multi-line string continuations and C-style escapes. Comments,
/// `msgctxt`, plural forms and obsolete (`#~`) entries are skipped; the
/// header entry (empty msgid) is dropped. Later entries win on duplicates.
fn parse_po(po: &str) -> HashMap<String, String> {
    let mut catalog = HashMap::new();
    let mut msgid: Option<String> = None;
    let mut msgstr: Option<String> = None;
    // Which of the two strings a bare "..." continuation line extends.
    let mut continuing: Option<bool> = None; // true = msgid, false = msgstr

    let mut flush = |msgid: &mut Option<String>, msgstr: &mut Option<String>| {
        if let (Some(id), Some(text)) = (msgid.take(), msgstr.take()) {
            if !id.is_empty() && !text.is_empty() {
                catalog.insert(id, text);
            }
        } else {
            *msgid = None;
            *msgstr = None;
        }
    };

    for line in po.lines() {
        let line = line.trim();
        if line.is_empty() {
            flush(&mut msgid, &mut msgstr);
            continuing = None;
        } else if line.starts_with('#') {
            // Comments (including obsolete #~ entries) end any continuation.
            continuing = None;
        } else if let Some(rest) = strip_keyword(line, "msgid") {
            flush(&mut msgid, &mut msgstr);
            msgid = Some(parse_po_string(rest));
            continuing = Some(true);
        } else if let Some(rest) = strip_keyword(line, "msgstr") {
            msgstr = Some(parse_po_string(rest));
            continuing = Some(false);
        } else if line.starts_with('"') {
            let chunk = parse_po_string(line);
            match continuing {
                Some(true) => {
                    if let Some(id) = &mut msgid {
                        id.push_str(&chunk);
                    }
                }
                Some(false) => {
                    if let Some(text) = &mut msgstr {
                        text.push_str(&chunk);
                    }
                }
                None => {}
            }
        } else {
            // msgctxt, msgid_plural, msgstr[n], ...: not used by this catalog.
            continuing = None;
        }
    }
    flush(&mut msgid, &mut msgstr);
    catalog
}

/// `msgid "..."` -> `Some("\"...\"")`; `msgid_plural` must not match `msgid`.
fn strip_keyword<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(keyword)?;
    // The keyword must be followed by whitespace (or end of line), so that
    // msgid_plural / msgstr[0] are not mistaken for msgid / msgstr.
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        Some(rest.trim())
    } else {
        None
    }
}

/// Decode one PO string literal (`"..."` with backslash escapes). Anything
/// outside the quotes is ignored; unterminated literals decode what is there.
fn parse_po_string(literal: &str) -> String {
    let mut out = String::new();
    let mut chars = literal.chars();
    // Skip up to the opening quote.
    for ch in chars.by_ref() {
        if ch == '"' {
            break;
        }
    }
    while let Some(ch) = chars.next() {
        match ch {
            '"' => break,
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('a') => out.push('\u{7}'),
                Some('b') => out.push('\u{8}'),
                Some('f') => out.push('\u{c}'),
                Some('v') => out.push('\u{b}'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            },
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
#[path = "../tests/unit/i18n.rs"]
mod tests;
