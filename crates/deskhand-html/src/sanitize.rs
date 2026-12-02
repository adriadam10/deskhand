//! Cleaning article bodies before Blitz sees them.

/// Zammad rewrites inline images (`cid:`) to relative URLs under this path.
pub const ATTACHMENT_PREFIX: &str = "/api/v1/ticket_attachment/";

/// Sanitizes like a mail client: keeps presentational attributes and inline styles, drops scripts, forms and event
/// handlers. Returns a whole document.
pub fn sanitize(body: &str) -> String {
    let mut builder = ammonia::Builder::default();
    builder
        .add_generic_attributes([
            "style",
            "align",
            "valign",
            "width",
            "height",
            "bgcolor",
            "border",
            "cellpadding",
            "cellspacing",
            "color",
            "face",
            "size",
            "dir",
            "background",
        ])
        .add_tags(["font", "center"])
        .add_url_schemes(["data", "cid"]);
    format!("<html><body>{}</body></html>", builder.clean(body))
}

/// A `text/plain` article as HTML: escaped, line breaks and spacing kept, long lines wrapped.
pub fn plain_to_html(text: &str) -> String {
    let escaped = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<pre style=\"white-space: pre-wrap; font-family: sans-serif; margin: 0\">{escaped}</pre>"
    )
}

/// Paths of the inline images in a body (`/api/v1/ticket_attachment/T/A/ID`), each once, in order of appearance.
/// The caller fetches them with the agent's token and hands the bytes to [`crate::ArticleView::new`].
pub fn inline_image_paths(html: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find(ATTACHMENT_PREFIX) {
        let tail = &rest[start..];
        let end =
            tail.find(|c: char| c == '"' || c == '\'' || c == '?' || c.is_whitespace() || c == '>');
        let path = &tail[..end.unwrap_or(tail.len())];
        if !paths.iter().any(|p| p == path) {
            paths.push(path.to_owned());
        }
        rest = &tail[path.len()..];
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_and_handlers_are_removed_styles_kept() {
        let clean =
            sanitize(r#"<p style="color: red" onclick="x()">Hi</p><script>alert(1)</script>"#);
        assert!(clean.contains(r#"style="color: red""#));
        assert!(!clean.contains("onclick"));
        assert!(!clean.contains("script"));
    }

    #[test]
    fn plain_text_is_escaped() {
        assert_eq!(
            plain_to_html("a < b & c"),
            "<pre style=\"white-space: pre-wrap; font-family: sans-serif; margin: 0\">a &lt; b &amp; c</pre>"
        );
    }

    #[test]
    fn inline_images_found_once_each() {
        let html = r#"<img src="/api/v1/ticket_attachment/1/2/3?view=inline"><img src='/api/v1/ticket_attachment/1/2/4'>
            <img src="/api/v1/ticket_attachment/1/2/3"><img src="https://example.com/remote.png">"#;
        assert_eq!(
            inline_image_paths(html),
            [
                "/api/v1/ticket_attachment/1/2/3",
                "/api/v1/ticket_attachment/1/2/4"
            ]
        );
    }
}
