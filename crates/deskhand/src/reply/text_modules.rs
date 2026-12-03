//! `::` text modules in the markdown editor: find what the agent is typing after `::`, list the matching modules
//! and put one in place of the `::query`, as text (the editor holds markdown, Zammad's modules are HTML).

use deskhand_api::model::TextModule;

/// The `::query` right before the cursor: byte range of the whole `::query` and the query itself. `None` when the
/// cursor is not inside one (a space or line break ends it, like in the web).
pub fn trigger(text: &str, cursor: usize) -> Option<(std::ops::Range<usize>, &str)> {
    let before = text.get(..cursor)?;
    let start = before.rfind("::")?;
    let query = &before[start + 2..];
    if query.chars().any(char::is_whitespace) {
        return None;
    }
    Some((start..cursor, query))
}

/// Modules whose keywords or name contain the query (case-insensitive), keywords first, at most `limit`.
pub fn matching<'a>(
    modules: impl Iterator<Item = &'a TextModule>,
    query: &str,
    limit: usize,
) -> Vec<&'a TextModule> {
    let q = query.to_lowercase();
    let mut by_keyword = Vec::new();
    let mut by_name = Vec::new();
    for m in modules {
        if m.keywords
            .as_deref()
            .is_some_and(|k| k.to_lowercase().contains(&q))
        {
            by_keyword.push(m);
        } else if m.name.to_lowercase().contains(&q) {
            by_name.push(m);
        }
    }
    by_keyword.extend(by_name);
    by_keyword.truncate(limit);
    by_keyword
}

/// The text with `range` replaced by `insert`, and the cursor position right after it.
pub fn apply(text: &str, range: std::ops::Range<usize>, insert: &str) -> (String, usize) {
    let mut out = String::with_capacity(text.len() + insert.len());
    out.push_str(&text[..range.start]);
    out.push_str(insert);
    let cursor = out.len();
    out.push_str(&text[range.end..]);
    (out, cursor)
}

/// HTML of a module as editor text: paragraphs and `<br>` become line breaks, other tags go, entities are decoded.
pub fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut tag = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => {
                inside = true;
                tag.clear();
            }
            '>' if inside => {
                inside = false;
                let name = tag
                    .trim_start_matches('/')
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_lowercase();
                let closing = tag.starts_with('/');
                match name.trim_end_matches('/') {
                    "br" => out.push('\n'),
                    "p" | "div" | "li" | "tr" if closing => out.push('\n'),
                    _ => {}
                }
            }
            c if inside => tag.push(c),
            c => out.push(c),
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    out.trim_end_matches('\n').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(id: u64, name: &str, keywords: &str) -> TextModule {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": name, "keywords": keywords, "content": "", "active": true, "group_ids": [],
        }))
        .unwrap()
    }

    #[test]
    fn finds_the_query_before_the_cursor() {
        let text = "Hola ::gra y más";
        assert_eq!(trigger(text, 10), Some((5..10, "gra")));
        assert_eq!(trigger(text, 12), None, "a space ends it");
        assert_eq!(trigger("::", 2), Some((0..2, "")));
        assert_eq!(trigger("sin", 3), None);
    }

    #[test]
    fn keywords_before_names() {
        let modules = [
            module(1, "Gracias final", "cierre"),
            module(2, "Saludo", "hola, gracias"),
        ];
        let found: Vec<u64> = matching(modules.iter(), "GRAC", 5)
            .iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(found, [2, 1]);
    }

    #[test]
    fn replaces_and_moves_the_cursor() {
        assert_eq!(
            apply("Hola ::gra fin", 5..10, "Gracias."),
            ("Hola Gracias. fin".into(), 13)
        );
    }

    #[test]
    fn module_html_as_text() {
        assert_eq!(
            html_to_text("<p>Hola Ana,</p><p>uno<br>dos &amp; tres</p>"),
            "Hola Ana,\nuno\ndos & tres"
        );
    }
}
