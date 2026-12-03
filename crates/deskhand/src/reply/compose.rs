//! The HTML body sent to Zammad: the agent's markdown, then the group signature, then the full quote, in the
//! order Zammad's web puts them (`useSignatureHandling.ts`: the signature goes before the quoted email).

use pulldown_cmark::{Options, Parser, html};

use super::tags::escape;

/// Markdown to HTML with the GitHub extensions agents expect (tables, ~~strike~~, task lists). Plain line breaks
/// are kept as `<br>`: in an email, a new line typed by the agent is a new line.
pub fn markdown_to_html(markdown: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let events = Parser::new_ext(markdown, options).map(|e| match e {
        pulldown_cmark::Event::SoftBreak => pulldown_cmark::Event::HardBreak,
        e => e,
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

/// The quoted email under a reply, with its "On …, … wrote:" line when the instance wants one.
pub struct Quote<'a> {
    /// The answered article's HTML (or escaped text for plain-text articles).
    pub html: &'a str,
    pub header: Option<String>,
}

/// Body of the article: markdown as HTML, the signature (already filled in), the full quote.
pub fn body(markdown: &str, signature: Option<&str>, quote: Option<&Quote>) -> String {
    let mut out = markdown_to_html(markdown);
    if let Some(signature) = signature.filter(|s| !s.trim().is_empty()) {
        out.push_str("<div data-signature=\"true\">");
        out.push_str(signature);
        out.push_str("</div>");
    }
    if let Some(q) = quote {
        out.push_str("<p><br></p><blockquote type=\"cite\">");
        if let Some(header) = &q.header {
            out.push_str(&escape(header));
            out.push_str("<p>\n</p>");
        }
        out.push_str(q.html);
        out.push_str("</blockquote>");
    }
    out
}

/// Text selected in the thread as markdown quote lines, put at the top of the editor when replying to a
/// selection (the web puts the selection above the reply too).
pub fn quote_selection(text: &str, header: Option<&str>) -> String {
    let mut out = String::new();
    if let Some(h) = header {
        out.push_str("> ");
        out.push_str(h);
        out.push_str("\n>\n");
    }
    for line in text.trim_end().lines() {
        out.push('>');
        if !line.is_empty() {
            out.push(' ');
            out.push_str(line);
        }
        out.push('\n');
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_keeps_line_breaks_and_tables() {
        let html = markdown_to_html("Hola **Ana**,\nya está.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n");
        assert!(
            html.contains("<p>Hola <strong>Ana</strong>,<br />\nya está.</p>"),
            "{html}"
        );
        assert!(html.contains("<table>"));
    }

    #[test]
    fn signature_goes_between_reply_and_quote() {
        let quote = Quote {
            html: "<p>no imprime</p>",
            header: Some("El 03/12/2026, Nicole <n@x.com> escribió:".into()),
        };
        let body = body("Arreglado.", Some("<p>Ana</p>"), Some(&quote));
        let (reply, sig, q) = (
            body.find("Arreglado").unwrap(),
            body.find("<p>Ana</p>").unwrap(),
            body.find("no imprime").unwrap(),
        );
        assert!(reply < sig && sig < q, "{body}");
        assert!(body.contains("Nicole &lt;n@x.com&gt; escribió:"));
    }

    #[test]
    fn no_signature_no_quote() {
        assert_eq!(body("x", Some("  "), None), "<p>x</p>\n");
    }

    #[test]
    fn selection_becomes_quote_lines() {
        assert_eq!(quote_selection("uno\n\ndos\n", None), "> uno\n>\n> dos\n\n");
        assert!(
            quote_selection("x", Some("Nicole escribió:"))
                .starts_with("> Nicole escribió:\n>\n> x")
        );
    }
}
