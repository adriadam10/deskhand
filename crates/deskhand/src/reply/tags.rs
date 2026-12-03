//! `#{user.firstname}`-style placeholders of signatures and text modules, filled in like Zammad's web
//! (`replaceTags` in `shared/utils/formatter.ts`): a dotted path into the context; a missing or empty value is `-`.

use serde_json::Value;

/// Replaces every `#{path}` of an HTML template with the value at `path` in `context` (an object such as
/// `{"user": {...}, "ticket": {..., "customer": {...}}, "config": {...}}`). Values are HTML-escaped: unlike the
/// web, a name with `<` cannot inject markup.
pub fn replace(template: &str, context: &Value) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("#{") {
        let Some(len) = rest[start + 2..].find('}') else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push_str(&escape(&lookup(context, &rest[start + 2..start + 2 + len])));
        rest = &rest[start + 2 + len + 1..];
    }
    out.push_str(rest);
    out
}

fn lookup(context: &Value, path: &str) -> String {
    // The web drops markup inside the braces (`#{<b>user</b>.firstname}` from a rich editor).
    let path = strip_tags(path);
    let mut value = context;
    for key in path.trim().split('.') {
        match value.get(key) {
            Some(v) => value = v,
            None => return "-".into(),
        }
    }
    let text = match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    };
    if text.is_empty() { "-".into() } else { text }
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fills_paths_and_marks_missing_values() {
        let context = json!({
            "user": {"firstname": "Ana", "lastname": ""},
            "ticket": {"number": 10003, "customer": {"firstname": "Nicole"}},
        });
        assert_eq!(
            replace(
                "<p>Hola #{ticket.customer.firstname}, #{user.firstname} #{user.lastname} (#{ticket.number}) #{x.y}</p>",
                &context
            ),
            "<p>Hola Nicole, Ana - (10003) -</p>"
        );
    }

    #[test]
    fn escapes_values_and_ignores_markup_in_the_path() {
        let context = json!({"user": {"firstname": "<b>Ana</b>"}});
        assert_eq!(
            replace("#{<span>user</span>.firstname}", &context),
            "&lt;b&gt;Ana&lt;/b&gt;"
        );
        assert_eq!(replace("sin cierre #{user", &context), "sin cierre #{user");
    }
}
