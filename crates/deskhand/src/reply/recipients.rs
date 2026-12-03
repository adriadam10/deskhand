//! Who a reply goes to, worked out like Zammad's web does (`email/reply.ts` and `email.ts` of Zammad 7.3): the
//! API takes `to` and `cc` as given, so the client has to fill them.

use super::address::emails;

/// What the recipient logic needs from the article being answered.
pub struct Answered<'a> {
    /// `email`, `web`, `phone`…
    pub kind: &'a str,
    /// `Agent`, `Customer` or `System`.
    pub sender: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    pub cc: &'a str,
    pub reply_to: &'a str,
    /// Email of the article's author (the agent or customer user behind it).
    pub author_email: &'a str,
}

/// Recipients of a new email.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Recipients {
    pub to: Vec<String>,
    pub cc: Vec<String>,
}

/// Recipients for "reply" (`all = false`) or "reply all". `is_system` tells Zammad's own addresses, which never
/// get a reply; `customer_email` is the fallback when the article names nobody.
pub fn reply(
    article: &Answered,
    all: bool,
    is_system: &dyn Fn(&str) -> bool,
    customer_email: &str,
) -> Recipients {
    let foreign = |list: &str| -> Vec<String> {
        emails(list).into_iter().filter(|e| !is_system(e)).collect()
    };
    let or = |preferred: &str, other: &str| {
        if preferred.trim().is_empty() {
            other.to_owned()
        } else {
            preferred.to_owned()
        }
    };
    let fallback = |to: Vec<String>, email: &str| {
        if to.is_empty() && email.contains('@') {
            vec![email.to_owned()]
        } else {
            to
        }
    };

    if article.kind == "phone" {
        let to = if article.sender == "Agent" {
            foreign(article.to)
        } else {
            foreign(article.from)
        };
        return Recipients {
            to: fallback(to, customer_email),
            cc: Vec::new(),
        };
    }

    let sender_is_system = emails(article.from).iter().any(|e| is_system(e));
    let recipient_is_system = emails(article.to).iter().any(|e| is_system(e));
    let author = article.author_email.to_lowercase();
    let sent_by_agent = !recipient_is_system
        && article.sender == "Agent"
        && !author.is_empty()
        && emails(article.from)
            .iter()
            .any(|e| e.to_lowercase().contains(&author));

    let to = if sender_is_system {
        foreign(&or(article.reply_to, article.to))
    } else if sent_by_agent {
        foreign(article.to)
    } else {
        fallback(
            foreign(&or(article.reply_to, article.from)),
            article.author_email,
        )
    };

    let mut seen = Vec::new();
    let mut recipients = Recipients {
        to: unseen(&mut seen, to),
        cc: Vec::new(),
    };
    if all {
        for list in [article.from, article.to] {
            let more = unseen(&mut seen, foreign(list));
            recipients.to.extend(more);
        }
        recipients.cc = unseen(&mut seen, foreign(article.cc));
    }
    recipients
}

/// Lower-cased addresses not seen yet, marking them seen.
fn unseen(seen: &mut Vec<String>, addresses: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for a in addresses {
        let a = a.to_lowercase();
        if !seen.contains(&a) {
            seen.push(a.clone());
            out.push(a);
        }
    }
    out
}

/// Whether "reply all" is offered: emails with more than one address outside Zammad among `to`, `cc` and, when a
/// customer wrote it, `from`.
pub fn can_reply_all(article: &Answered, is_system: &dyn Fn(&str) -> bool) -> bool {
    if !matches!(article.kind, "email" | "web") {
        return false;
    }
    let mut lists = vec![article.to, article.cc];
    if article.sender == "Customer" {
        lists.push(article.from);
    }
    let mut seen = Vec::new();
    for list in lists {
        unseen(
            &mut seen,
            emails(list).into_iter().filter(|e| !is_system(e)).collect(),
        );
    }
    seen.len() > 1
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYSTEM: &str = "support@example.com";

    fn is_system(e: &str) -> bool {
        e.eq_ignore_ascii_case(SYSTEM)
    }

    fn email<'a>(sender: &'a str, from: &'a str, to: &'a str, cc: &'a str) -> Answered<'a> {
        Answered {
            kind: "email",
            sender,
            from,
            to,
            cc,
            reply_to: "",
            author_email: "",
        }
    }

    #[test]
    fn reply_to_a_customer_goes_to_the_sender_only() {
        let a = email(
            "Customer",
            "Ana <ana@x.com>",
            "Soporte <support@example.com>, bob@x.com",
            "carol@x.com",
        );
        let r = reply(&a, false, &is_system, "");
        assert_eq!(
            r,
            Recipients {
                to: vec!["ana@x.com".into()],
                cc: vec![]
            }
        );
    }

    #[test]
    fn reply_all_adds_other_recipients_without_zammad_or_repeats() {
        let a = email(
            "Customer",
            "Ana <ana@x.com>",
            "support@example.com, Bob <BOB@x.com>",
            "carol@x.com, ana@x.com",
        );
        let r = reply(&a, true, &is_system, "");
        assert_eq!(r.to, ["ana@x.com", "bob@x.com"]);
        assert_eq!(r.cc, ["carol@x.com"]);
        assert!(can_reply_all(&a, &is_system));
    }

    #[test]
    fn reply_to_header_wins_over_from() {
        let mut a = email("Customer", "noreply@shop.com", "support@example.com", "");
        a.reply_to = "Orders <orders@shop.com>";
        assert_eq!(reply(&a, false, &is_system, "").to, ["orders@shop.com"]);
    }

    #[test]
    fn following_up_an_agents_email_goes_to_its_recipients() {
        let mut a = email(
            "Agent",
            "Ana Agente via Soporte <support@example.com>",
            "cliente@x.com",
            "",
        );
        a.author_email = "ana@example.com";
        // Sent through Zammad: the sender is the system address, so the reply goes to its "to".
        assert_eq!(reply(&a, false, &is_system, "").to, ["cliente@x.com"]);
    }

    #[test]
    fn single_foreign_address_offers_no_reply_all() {
        let a = email("Customer", "ana@x.com", "support@example.com", "");
        assert!(!can_reply_all(&a, &is_system));
    }

    #[test]
    fn calls_and_empty_articles_fall_back_to_the_customer() {
        let call = Answered {
            kind: "phone",
            sender: "Customer",
            from: "+34 600",
            to: "",
            cc: "",
            reply_to: "",
            author_email: "",
        };
        assert_eq!(
            reply(&call, false, &is_system, "cliente@x.com").to,
            ["cliente@x.com"]
        );
        let outgoing = Answered {
            kind: "phone",
            sender: "Agent",
            from: "",
            to: "Ana <ana@x.com>",
            cc: "",
            reply_to: "",
            author_email: "",
        };
        assert_eq!(
            reply(&outgoing, false, &is_system, "cliente@x.com").to,
            ["ana@x.com"]
        );
    }
}
