use chrono::{TimeZone, Utc};
use mail_parser::MessageParser;
use vericode_core::{NormalizedEmail, VericodeError, VericodeResult};

const MAX_BODY_CHARS: usize = 32_768;

/// Parses raw RFC 822 / MIME bytes into a normalized transient email representation.
pub fn parse_and_normalize_email(
    uid: u32,
    uidvalidity: Option<u32>,
    folder: &str,
    raw_rfc822: &[u8],
) -> VericodeResult<NormalizedEmail> {
    let message = MessageParser::default().parse(raw_rfc822).ok_or_else(|| {
        VericodeError::Email("Failed to parse incoming RFC 822 MIME message".to_string())
    })?;

    let (sender_name, sender_address) = message
        .from()
        .and_then(|addr| addr.first())
        .map(|first| {
            let name = first
                .name()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            let address = first
                .address()
                .map(|s| s.trim().to_lowercase())
                .unwrap_or_default();
            (name, address)
        })
        .unwrap_or((None, String::new()));

    let sender_display = match (&sender_name, sender_address.is_empty()) {
        (Some(name), false) => format!("{name} <{sender_address}>"),
        (Some(name), true) => name.clone(),
        (None, false) => sender_address.clone(),
        (None, true) => "unknown".to_string(),
    };

    let subject = normalize_whitespace(message.subject().unwrap_or_default());

    let raw_body = if let Some(text) = message.body_text(0) {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            trimmed.to_string()
        } else if let Some(html) = message.body_html(0) {
            html_to_plain_text(&html)
        } else {
            String::new()
        }
    } else if let Some(html) = message.body_html(0) {
        html_to_plain_text(&html)
    } else {
        String::new()
    };

    let text_body = normalize_body(&raw_body);

    let received_at = message
        .date()
        .and_then(|d| Utc.timestamp_opt(d.to_timestamp(), 0).single())
        .unwrap_or_else(Utc::now);

    Ok(NormalizedEmail {
        uid,
        uidvalidity,
        folder: folder.to_string(),
        sender_name,
        sender_address,
        sender_display,
        subject,
        text_body,
        received_at,
    })
}

/// Converts HTML email content into clean readable plain text without executing scripts or keeping tags.
pub fn html_to_plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len().min(MAX_BODY_CHARS));
    let bytes = html.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'<' {
            let rest = &html[i..];
            let rest_lower = rest.get(..16).unwrap_or(rest).to_ascii_lowercase();

            if rest_lower.starts_with("<script") {
                if let Some(end) = find_case_insensitive(rest, "</script>") {
                    i += end + "</script>".len();
                    continue;
                }
            } else if rest_lower.starts_with("<style") {
                if let Some(end) = find_case_insensitive(rest, "</style>") {
                    i += end + "</style>".len();
                    continue;
                }
            } else if rest_lower.starts_with("<head") {
                if let Some(end) = find_case_insensitive(rest, "</head>") {
                    i += end + "</head>".len();
                    continue;
                }
            } else if rest_lower.starts_with("<!--") {
                if let Some(end) = rest.find("-->") {
                    i += end + 3;
                    continue;
                }
            }

            if let Some(close_rel) = rest.find('>') {
                let tag = rest[1..close_rel].trim().to_ascii_lowercase();
                let tag_name = tag
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("");
                if matches!(
                    tag_name,
                    "br" | "p" | "div" | "tr" | "li" | "h1" | "h2" | "h3" | "h4" | "section" | "table"
                ) {
                    out.push('\n');
                } else if matches!(tag_name, "td" | "th" | "span") {
                    out.push(' ');
                }
                i += close_rel + 1;
                continue;
            }
        }

        if let Some(ch) = html[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    decode_html_entities(&out)
}

fn find_case_insensitive(haystack: &str, needle_lower: &str) -> Option<usize> {
    haystack.to_ascii_lowercase().find(needle_lower)
}

fn decode_html_entities(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(amp_idx) = rest.find('&') {
        result.push_str(&rest[..amp_idx]);
        let after_amp = &rest[amp_idx + 1..];
        if let Some(semi_idx) = after_amp.find(';').filter(|&idx| idx > 0 && idx <= 10) {
            let entity = &after_amp[..semi_idx];
            let decoded = match entity {
                "nbsp" => Some(" ".to_string()),
                "amp" => Some("&".to_string()),
                "lt" => Some("<".to_string()),
                "gt" => Some(">".to_string()),
                "quot" => Some("\"".to_string()),
                "apos" | "#39" => Some("'".to_string()),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                }
                _ if entity.starts_with('#') => entity[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                _ => None,
            };

            if let Some(ch) = decoded {
                result.push_str(&ch);
                rest = &after_amp[semi_idx + 1..];
                continue;
            }
        }

        result.push('&');
        rest = after_amp;
    }

    result.push_str(rest);
    result
}

/// Normalizes single-line fields like email subjects.
pub fn normalize_whitespace(input: &str) -> String {
    strip_zero_width(input)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Normalizes multi-line email body text: removes zero-width chars, normalizes CRLF,
/// collapses redundant spaces and blank lines, and caps total size.
pub fn normalize_body(input: &str) -> String {
    let cleaned = strip_zero_width(input).replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = Vec::new();
    let mut prev_blank = false;

    for raw_line in cleaned.lines() {
        let collapsed = raw_line.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.is_empty() {
            if !prev_blank && !lines.is_empty() {
                lines.push(String::new());
                prev_blank = true;
            }
        } else {
            lines.push(collapsed);
            prev_blank = false;
        }
    }

    let mut joined = lines.join("\n").trim().to_string();
    if joined.len() > MAX_BODY_CHARS {
        let mut end = MAX_BODY_CHARS;
        while end > 0 && !joined.is_char_boundary(end) {
            end -= 1;
        }
        joined.truncate(end);
    }
    joined
}

fn strip_zero_width(input: &str) -> String {
    input
        .chars()
        .filter(|&c| !matches!(c, '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}' | '\u{00AD}'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_html_only_mime_email_into_clean_normalized_text() {
        let raw = concat!(
            "From: Example Security <security@example.com>\r\n",
            "Subject: =?UTF-8?B?55m75b2V6aqM6K+B56CB?=\r\n",
            "Date: Fri, 25 Dec 2026 08:30:00 +0000\r\n",
            "Content-Type: text/html; charset=utf-8\r\n",
            "\r\n",
            "<html><head><style>body{color:#5983F4}</style><script>alert(1)</script></head>",
            "<body><p>您的登录验证码为：<strong>849201</strong></p>",
            "<p>请在&nbsp;5&nbsp;分钟内使用&amp;勿泄露。</p></body></html>"
        );

        let email = parse_and_normalize_email(42, Some(1001), "INBOX", raw.as_bytes())
            .expect("parse html email");

        assert_eq!(email.uid, 42);
        assert_eq!(email.uidvalidity, Some(1001));
        assert_eq!(email.sender_address, "security@example.com");
        assert_eq!(email.subject, "登录验证码");
        assert!(!email.text_body.contains("alert(1)"));
        assert!(!email.text_body.contains("color:#5983F4"));
        assert!(email.text_body.contains("您的登录验证码为： 849201") || email.text_body.contains("您的登录验证码为：849201"));
        assert!(email.text_body.contains("5 分钟内使用&勿泄露"));
    }

    #[test]
    fn prefers_plain_text_and_strips_zero_width_characters() {
        let raw = concat!(
            "From: noreply@acme.test\r\n",
            "Subject: Verification   Code\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "\r\n",
            "Your code is:\r\n\r\n\r\n49\u{200B}2018\r\n"
        );

        let email = parse_and_normalize_email(7, Some(99), "INBOX", raw.as_bytes())
            .expect("parse plain email");
        assert_eq!(email.subject, "Verification Code");
        assert_eq!(email.text_body, "Your code is:\n\n492018");
    }
}
