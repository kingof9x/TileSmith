//! Languages, like today's app: TileSmith is written in English and data/tr.json (copied from today's app by
//! tools/extract.js) maps each English text to Spanish, Portuguese (Brazil), German, French, Simplified Chinese,
//! Japanese, Korean, Italian and Dutch. {0}, {1}… in a text stand for numbers and names filled in at run time.
//! The window translates what it shows as it draws it (L.t in app.slint), so the rest of the code works in English.
//! Text not in the table stays English. Product names, NDI®, Spout and Syphon are never translated.
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::OnceLock;

/// the languages: code, name in its own language. The table's columns are in this order, from the second on.
pub const LANGS: [(&str, &str); 10] = [
    ("en", "English"),
    ("es", "Español"),
    ("pt-BR", "Português (Brasil)"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("zh-CN", "简体中文"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("it", "Italiano"),
    ("nl", "Nederlands"),
];

enum Seg {
    Lit(String),
    Var(usize),
}

struct Table {
    exact: HashMap<String, Vec<String>>,
    /// the texts with {0}…, longest first (so the most specific wins)
    pats: Vec<(Vec<Seg>, String)>,
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let v: Value = serde_json::from_str(include_str!("../../data/tr.json")).unwrap_or(Value::Null);
        let mut exact = HashMap::new();
        let mut pats = vec![];
        if let Some(o) = v.as_object() {
            for (k, t) in o {
                let t: Vec<String> = t.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
                if k.contains("{0}") {
                    pats.push((segs(k), k.clone()));
                }
                exact.insert(k.clone(), t);
            }
        }
        pats.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
        Table { exact, pats }
    })
}

/// "Saved {0} of {1}" as its literal parts and placeholders
fn segs(k: &str) -> Vec<Seg> {
    let mut out = vec![];
    let mut lit = String::new();
    let mut rest = k;
    while let Some(i) = rest.find('{') {
        let after = &rest[i + 1..];
        let n: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !n.is_empty() && after[n.len()..].starts_with('}') {
            lit.push_str(&rest[..i]);
            if !lit.is_empty() {
                out.push(Seg::Lit(std::mem::take(&mut lit)));
            }
            out.push(Seg::Var(n.parse().unwrap_or(0)));
            rest = &after[n.len() + 1..];
        } else {
            lit.push_str(&rest[..=i]);
            rest = after;
        }
    }
    lit.push_str(rest);
    if !lit.is_empty() {
        out.push(Seg::Lit(lit));
    }
    out
}

/// matches text against the parts like the regular expression ^lit(.*?)lit(.*?)…$ would; the values filled in
fn fit<'a>(s: &'a str, segs: &[Seg], got: &mut Vec<(usize, &'a str)>) -> bool {
    match segs.first() {
        None => s.is_empty(),
        Some(Seg::Lit(l)) => s.strip_prefix(l.as_str()).is_some_and(|r| fit(r, &segs[1..], got)),
        Some(Seg::Var(n)) => {
            // the shortest value that lets the rest match
            let mut ends: Vec<usize> = s.char_indices().map(|(i, _)| i).collect();
            ends.push(s.len());
            for e in ends {
                got.push((*n, &s[..e]));
                if fit(&s[e..], &segs[1..], got) {
                    return true;
                }
                got.pop();
            }
            false
        }
    }
}

thread_local! {
    /// the chosen language (index into LANGS; 0 = English)
    static LG: Cell<usize> = const { Cell::new(0) };
    static CACHE: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
}

pub fn lang() -> &'static str {
    LANGS[LG.with(|l| l.get())].0
}

pub fn set_lang(code: &str) {
    let i = LANGS.iter().position(|l| l.0 == code).unwrap_or(0);
    LG.with(|l| l.set(i));
    CACHE.with(|c| c.borrow_mut().clear());
}

/// the language TileSmith starts in the first time: the system's, if TileSmith has it (Chinese of any region gets
/// Simplified Chinese, better than English for now)
pub fn system_lang() -> &'static str {
    let n = sys_locale::get_locale().unwrap_or_default().to_lowercase().replace('_', "-");
    let p = n.split('-').next().unwrap_or("");
    match p {
        "pt" => "pt-BR",
        "zh" => "zh-CN",
        _ => LANGS.iter().find(|l| l.0 == p && p != "en").map(|l| l.0).unwrap_or("en"),
    }
}

fn key_tr(k: &str, ix: usize) -> Option<String> {
    let t = table();
    if let Some(e) = t.exact.get(k) {
        return e.get(ix).filter(|x| !x.is_empty()).cloned();
    }
    for (sg, key) in &t.pats {
        let mut got = vec![];
        if !fit(k, sg, &mut got) {
            continue;
        }
        let tt = t.exact.get(key)?.get(ix).filter(|x| !x.is_empty())?;
        let mut out = tt.clone();
        for (n, g) in got {
            let gt = g.trim();
            let v = match t.exact.get(gt).and_then(|x| x.get(ix)).filter(|x| !x.is_empty() && !gt.is_empty()) {
                Some(x) => g.replacen(gt, x, 1),
                None => g.to_string(),
            };
            out = out.replace(&format!("{{{n}}}"), &v);
        }
        return Some(out);
    }
    None
}

/// the text in the chosen language, or the English when there is no translation
pub fn tr(s: &str) -> String {
    let lg = LG.with(|l| l.get());
    if lg == 0 || s.is_empty() || !s.bytes().any(|b| b.is_ascii_alphabetic()) {
        return s.to_string();
    }
    let core = s.trim();
    let (lead, trail) = (&s[..s.len() - s.trim_start().len()], &s[s.trim_end().len()..]);
    let k = core.split_whitespace().collect::<Vec<_>>().join(" ");
    let r = CACHE.with(|c| {
        if let Some(r) = c.borrow().get(&k) {
            return r.clone();
        }
        let r = key_tr(&k, lg - 1);
        let mut c = c.borrow_mut();
        if c.len() > 4000 {
            c.clear();
        }
        c.insert(k.clone(), r.clone());
        r
    });
    match r {
        Some(t) => format!("{lead}{t}{trail}"),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translates() {
        set_lang("de");
        assert_eq!(tr("Check for updates"), table().exact["Check for updates"][2]);
        assert_eq!(tr("3840 × 2160"), "3840 × 2160");
        assert_eq!(tr("no such text here"), "no such text here");
        // a text with a number filled in
        let k = table().pats.iter().find(|p| p.1.ends_with("{0}") && matches!(p.0.first(), Some(Seg::Lit(_)))).map(|p| p.1.clone()).unwrap();
        let s = k.replace("{0}", "42");
        assert!(tr(&s).contains("42"), "{k}: {}", tr(&s));
        set_lang("en");
        assert_eq!(tr("Check for updates"), "Check for updates");
    }
}
