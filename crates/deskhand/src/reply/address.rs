//! Email address lists as Zammad stores them in `from`, `to` and `cc`: `Name <a@x.com>, "Last, First" <b@y.com>`.

/// The email addresses of a header value, in order, without names. Entries without an `@` (a phone number in a
/// call's `from`, a bare name) are skipped.
pub fn emails(list: &str) -> Vec<String> {
    split(list)
        .into_iter()
        .filter_map(|entry| {
            let entry = entry.trim();
            let address = match (entry.rfind('<'), entry.rfind('>')) {
                (Some(open), Some(close)) if open < close => &entry[open + 1..close],
                _ => entry,
            };
            // Zammad issue 2154: addresses wrapped in single quotes ('a@x.com').
            let address = address.trim().trim_matches('\'').trim();
            address.contains('@').then(|| address.to_owned())
        })
        .collect()
}

/// Splits on commas outside double quotes and angle brackets (`"Doe, John" <j@x.com>` is one entry).
fn split(list: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut quoted, mut angle, mut start) = (false, false, 0);
    for (i, c) in list.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '<' if !quoted => angle = true,
            '>' if !quoted => angle = false,
            ',' | ';' if !quoted && !angle => {
                parts.push(&list[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&list[start..]);
    parts.into_iter().filter(|p| !p.trim().is_empty()).collect()
}

/// Joins addresses the way the API expects them in `to` and `cc`.
pub fn join(addresses: &[String]) -> String {
    addresses.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_quotes_and_bare_addresses() {
        assert_eq!(
            emails(r#""Braun, Nicole" <nicole@example.com>, bob@example.com; 'carol@example.com'"#),
            ["nicole@example.com", "bob@example.com", "carol@example.com"]
        );
    }

    #[test]
    fn skips_what_is_not_an_address() {
        assert_eq!(emails("+34 600 000 000"), Vec::<String>::new());
        assert_eq!(emails(""), Vec::<String>::new());
        assert_eq!(emails("Ana <ana@example.com>,"), ["ana@example.com"]);
    }
}
