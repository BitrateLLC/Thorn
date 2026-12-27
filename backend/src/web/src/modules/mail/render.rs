//! Fills `{{variables}}` and turns HTML mails into the plain text that goes along with them.

use super::contracts::MailFormat;
use crate::modules::notify::mailer::Body;

pub type Vars<'a> = [(&'a str, String)];

/// Splits at `{{name}}`: calls `text` for what is between and `var` for the names.
fn walk<'a>(template: &'a str, mut text: impl FnMut(&'a str), mut var: impl FnMut(&'a str)) {
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start + 2..].find("}}") else {
            break;
        };
        text(&rest[..start]);
        var(rest[start + 2..start + 2 + len].trim());
        rest = &rest[start + 4 + len..];
    }
    text(rest);
}

pub fn variables(template: &str) -> Vec<&str> {
    let mut names = Vec::new();
    walk(template, |_| (), |name| names.push(name));
    names
}

fn fill(template: &str, vars: &Vars, value: impl Fn(&str) -> String) -> String {
    let out = std::cell::RefCell::new(String::with_capacity(template.len()));
    walk(
        template,
        |text| out.borrow_mut().push_str(text),
        |name| {
            if let Some((_, v)) = vars.iter().find(|(key, _)| *key == name) {
                out.borrow_mut().push_str(&value(v));
            }
        },
    );
    out.into_inner()
}

/// A subject is one line whatever the variables hold.
pub fn subject(template: &str, vars: &Vars) -> String {
    fill(template, vars, str::to_string)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn body(template: &str, format: MailFormat, vars: &Vars) -> Body {
    match format {
        MailFormat::Text => Body::Text(fill(template, vars, str::to_string)),
        MailFormat::Html => {
            let html = fill(template, vars, |v| escape(v).replace('\n', "<br>"));
            Body::Html {
                text: to_text(&html),
                html,
            }
        }
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Readable text of an HTML mail, for programs that do not show HTML. Links keep their
/// address.
fn to_text(html: &str) -> String {
    let mut out = String::new();
    let mut links: Vec<Option<String>> = Vec::new();
    let mut hidden: Option<String> = None;
    let mut rest = html;
    while !rest.is_empty() {
        let Some(open) = rest.find('<') else {
            if hidden.is_none() {
                push_words(&mut out, rest);
            }
            break;
        };
        if hidden.is_none() {
            push_words(&mut out, &rest[..open]);
        }
        rest = &rest[open..];
        let (end, skip) = if rest.starts_with("<!--") {
            (rest.find("-->"), 3)
        } else {
            (rest.find('>'), 1)
        };
        let Some(end) = end else { break };
        let tag = &rest[1..end];
        rest = &rest[end + skip..];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase();
        if let Some(h) = &hidden {
            if closing && *h == name {
                hidden = None;
            }
            continue;
        }
        match name.as_str() {
            "style" | "script" | "head" | "title" if !closing => hidden = Some(name),
            "br" => out.push('\n'),
            "p" | "div" | "tr" | "li" | "table" | "ul" | "ol" | "h1" | "h2" | "h3" | "h4"
                if !out.is_empty() && !out.ends_with('\n') =>
            {
                out.push('\n')
            }
            "a" if !closing => links.push(href(tag)),
            "a" => {
                if let Some(Some(url)) = links.pop()
                    && !out.ends_with(&url)
                {
                    out.push_str(&format!(" ({url})"));
                }
            }
            _ => {}
        }
    }
    let lines: Vec<&str> = out.lines().map(str::trim).collect();
    let mut text = lines.join("\n");
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    format!("{}\n", text.trim())
}

/// Adds text the way a browser shows it: white space collapses.
fn push_words(out: &mut String, raw: &str) {
    let text = unescape(raw);
    if text.starts_with(char::is_whitespace) && !out.is_empty() && !out.ends_with(['\n', ' ']) {
        out.push(' ');
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    out.push_str(&words.join(" "));
    if !words.is_empty() && text.ends_with(char::is_whitespace) {
        out.push(' ');
    }
}

fn href(tag: &str) -> Option<String> {
    let at = tag.to_ascii_lowercase().find("href=")? + 5;
    let value = &tag[at..];
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
    let url = match quote {
        Some(q) => value[1..].split(q).next()?,
        None => value.split_whitespace().next()?,
    };
    (!url.is_empty()).then(|| unescape(url))
}

fn unescape(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_filled_in_and_cannot_bring_markup_or_lines() {
        let vars = [("name", "<b>Al\nice</b>".to_string())];
        assert_eq!(subject("Hi {{ name }}{{gone}}", &vars), "Hi <b>Al ice</b>");
        let Body::Html { html, text } = body("<p>{{name}}</p>", MailFormat::Html, &vars) else {
            panic!()
        };
        assert_eq!(html, "<p>&lt;b&gt;Al<br>ice&lt;/b&gt;</p>");
        assert_eq!(text, "<b>Al\nice</b>\n");
        assert_eq!(variables("{{a}} {{ b }} {{c"), ["a", "b"]);
    }

    #[test]
    fn html_becomes_readable_text() {
        let html = "<html><head><title>x</title><style>p{}</style></head><body><!-- a > b -->
            <h1>新年  特惠</h1><p>全场 <b>8 折</b>，<a href=\"https://a.b/?x=1&amp;y=2\">去看看</a></p>
            <ul><li>一</li><li>二</li></ul></body></html>";
        assert_eq!(
            to_text(html),
            "新年 特惠\n全场 8 折，去看看 (https://a.b/?x=1&y=2)\n\n一\n二\n".replace("\n\n", "\n")
        );
    }
}
