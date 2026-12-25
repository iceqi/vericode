use crate::safety::{is_calendar_year, is_plausible_code, truncate_safe_input};
use crate::{ExtractionStrategy, RuleExtractionResult};
use regex::Regex;
use std::ops::Range;
use std::sync::OnceLock;
use vericode_core::{CodeType, NormalizedEmail};

const MIN_TTL_MINUTES: u32 = 1;
const MAX_TTL_MINUTES: u32 = 60;

const STRONG_KEYWORDS: &[&str] = &[
    "验证码",
    "校验码",
    "动态码",
    "安全码",
    "登录码",
    "确认码",
    "一次性密码",
    "口令",
    "verification code",
    "verify code",
    "security code",
    "login code",
    "sign-in code",
    "sign in code",
    "confirmation code",
    "confirm code",
    "one-time password",
    "one-time code",
    "one time code",
    "passcode",
    "auth code",
    "authentication code",
    "otp",
    "2fa",
    "mfa",
];

const NOISE_CONTEXT_WORDS: &[&str] = &[
    "订单号",
    "订单编号",
    "运单号",
    "快递单号",
    "流水号",
    "交易号",
    "发票号",
    "手机号",
    "联系电话",
    "客服电话",
    "金额",
    "应付",
    "实付",
    "总计",
    "邮编",
    "order #",
    "order no",
    "order id",
    "invoice #",
    "invoice no",
    "tracking #",
    "tracking no",
    "phone",
    "tel:",
    "amount",
    "total",
    "usd",
    "cny",
    "rmb",
    "zip code",
    "postal code",
];

fn direct_anchor_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:验证码|校验码|动态码|安全码|登录码|确认码|verification\s+code|security\s+code|login\s+code|one[- ]time\s+(?:password|code)|passcode|otp|code)(?:\s*(?:为|是|为：|是：|:|：|is|=))?\s*$",
        )
        .expect("valid direct anchor regex")
    })
}

fn interference_regexes() -> &'static [Regex] {
    static RES: OnceLock<Vec<Regex>> = OnceLock::new();
    RES.get_or_init(|| {
        vec![
            // URLs and emails
            Regex::new(r"(?i)https?://\S+").unwrap(),
            Regex::new(r"(?i)[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}").unwrap(),
            // Dates and times (ISO, slash, CJK, HH:MM(:SS))
            Regex::new(r"\b\d{4}[-/.]\d{1,2}[-/.]\d{1,2}\b").unwrap(),
            Regex::new(r"\d{4}年\d{1,2}月\d{1,2}日").unwrap(),
            Regex::new(r"\b\d{1,2}:\d{2}(?::\d{2})?\b").unwrap(),
            // Currency and monetary amounts
            Regex::new(r"(?i)(?:￥|¥|\$|€|£|USD|CNY|RMB)\s*\d[\d,]*(?:\.\d{1,2})?").unwrap(),
            Regex::new(r"\d[\d,]*(?:\.\d{1,2})?\s*(?:元|美元|人民币|USD|CNY|RMB)").unwrap(),
            // Phone numbers (CN 11-digit, international formatted)
            Regex::new(r"(?:\+?\d{1,3}[-\s]?)?\(?\d{3}\)?[-\s]\d{3,4}[-\s]\d{4}").unwrap(),
            Regex::new(r"\b1[3-9]\d{9}\b").unwrap(),
            // IPv4 addresses
            Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}\b").unwrap(),
            // Order / invoice / tracking numbers explicitly labeled
            Regex::new(r"(?i)(?:订单号|订单编号|运单号|流水号|交易号|order\s*(?:id|no\.?|#)|invoice\s*(?:id|no\.?|#)|tracking\s*(?:id|no\.?|#))\s*[:：#]?\s*[A-Za-z0-9-]{4,}").unwrap(),
            // Hex colors like #5983F4
            Regex::new(r"#[0-9A-Fa-f]{6}\b").unwrap(),
            // Long numeric sequences (>= 9 digits: IDs, cards, accounts)
            Regex::new(r"\b\d{9,}\b").unwrap(),
        ]
    })
}

fn candidate_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?:^|[^A-Za-z0-9-])([A-Za-z0-9]{3,4}-[A-Za-z0-9]{3,4}|[A-Za-z0-9]{4,12})(?:$|[^A-Za-z0-9-])",
        )
        .expect("valid candidate regex")
    })
}

fn ttl_minutes_regexes() -> &'static [(Regex, u32)] {
    static RES: OnceLock<Vec<(Regex, u32)>> = OnceLock::new();
    RES.get_or_init(|| {
        vec![
            (
                Regex::new(r"(?:有效[期时间]*[为是：:\s]*|在\s*|within\s+|for\s+|in\s+)(\d{1,2})\s*(?:分钟|分\b|minutes?|mins?)").unwrap(),
                1,
            ),
            (
                Regex::new(r"(\d{1,2})\s*(?:分钟|minutes?|mins?)\s*(?:内有效|内输入|内使用|有效|后失效|后过期)").unwrap(),
                1,
            ),
            (
                Regex::new(r"(?i)(?:valid\s+for|expires?\s+in|within)\s+(\d{1,2})\s*(?:hours?|hrs?)").unwrap(),
                60,
            ),
            (
                Regex::new(r"(\d{1,2})\s*小时\s*(?:内有效|有效)").unwrap(),
                60,
            ),
        ]
    })
}

/// Extracts an explicit verification code validity window from normalized email text,
/// falling back to `default_minutes` and clamping to safe upper/lower bounds.
pub fn extract_validity_minutes(text: &str, default_minutes: u32) -> u32 {
    let safe_text = truncate_safe_input(text);
    for (re, multiplier) in ttl_minutes_regexes() {
        if let Some(caps) = re.captures(safe_text) {
            if let Some(raw) = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok()) {
                let mins = raw.saturating_mul(*multiplier);
                if mins > 0 {
                    return mins.clamp(MIN_TTL_MINUTES, MAX_TTL_MINUTES);
                }
            }
        }
    }
    default_minutes.clamp(MIN_TTL_MINUTES, MAX_TTL_MINUTES)
}

pub(crate) fn find_interference_spans(text: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    for re in interference_regexes() {
        for m in re.find_iter(text) {
            spans.push(m.start()..m.end());
        }
    }
    spans
}

pub(crate) fn overlaps_any(span: &Range<usize>, ranges: &[Range<usize>]) -> bool {
    ranges
        .iter()
        .any(|r| span.start < r.end && r.start < span.end)
}

/// Checks whether the email subject or body contains any verification-code signal keywords.
pub fn has_otp_signal(email: &NormalizedEmail) -> bool {
    let combined = format!("{}\n{}", email.subject, email.text_body).to_lowercase();
    contains_any_keyword(&combined, STRONG_KEYWORDS)
}

fn slice_context(text: &str, start: usize, end: usize, radius_bytes: usize) -> (&str, &str) {
    let mut before_start = start.saturating_sub(radius_bytes);
    while before_start < start && !text.is_char_boundary(before_start) {
        before_start += 1;
    }
    let mut after_end = (end + radius_bytes).min(text.len());
    while after_end > end && !text.is_char_boundary(after_end) {
        after_end -= 1;
    }
    (&text[before_start..start], &text[end..after_end])
}

fn contains_any_keyword(text_lower: &str, keywords: &[&str]) -> bool {
    keywords.iter().any(|kw| text_lower.contains(kw))
}

#[derive(Debug)]
struct ScoredCandidate {
    code: String,
    score: i32,
}

/// Built-in local heuristic OTP extractor used when no saved exact/general rule matches.
pub fn extract_heuristic_otp(
    email: &NormalizedEmail,
    default_ttl_minutes: u32,
) -> Option<RuleExtractionResult> {
    let combined = format!("{}\n{}", email.subject, email.text_body);
    let safe_text = truncate_safe_input(&combined);
    let subject_lower = email.subject.to_lowercase();
    let subject_has_otp_signal = contains_any_keyword(&subject_lower, STRONG_KEYWORDS);

    let interference_spans = find_interference_spans(safe_text);
    let mut candidates: Vec<ScoredCandidate> = Vec::new();

    for caps in candidate_regex().captures_iter(safe_text) {
        let Some(m) = caps.get(1) else {
            continue;
        };
        let code = m.as_str();
        let span = m.start()..m.end();

        if overlaps_any(&span, &interference_spans) {
            continue;
        }

        let is_numeric = is_plausible_code(code, CodeType::Numeric, None);
        let is_alnum = !is_numeric && is_plausible_code(code, CodeType::Alphanumeric, None);
        if !is_numeric && !is_alnum {
            continue;
        }

        let (before, after) = slice_context(safe_text, span.start, span.end, 120);
        let before_near = {
            let mut s = span.start.saturating_sub(48);
            while s < span.start && !safe_text.is_char_boundary(s) {
                s += 1;
            }
            &safe_text[s..span.start]
        };

        let before_lower = before.to_lowercase();
        let after_lower = after.to_lowercase();
        let near_lower = format!("{before_lower} {after_lower}");

        let direct_anchor = direct_anchor_regex().is_match(before_near);
        let nearby_strong_keyword = contains_any_keyword(&near_lower, STRONG_KEYWORDS);
        let nearby_noise = contains_any_keyword(&before_near.to_lowercase(), NOISE_CONTEXT_WORDS);

        if nearby_noise && !direct_anchor {
            continue;
        }

        // For non-numeric candidates:
        // - Right after a direct OTP anchor (e.g. "验证码：a7k9m2" / "Code: X9kP2m"), accept
        //   mixed-case alphanumeric (letter+digit) or all-uppercase codes (e.g. "ABCD-EFGH").
        // - Without a direct anchor, require uppercase + digit to avoid matching normal English words.
        if is_alnum {
            let has_letter = code.bytes().any(|b| b.is_ascii_alphabetic());
            let has_digit = code.bytes().any(|b| b.is_ascii_digit());
            let all_upper_or_digit_or_hyphen = code
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-');

            let valid_alnum = if direct_anchor {
                (has_letter && has_digit) || all_upper_or_digit_or_hyphen
            } else {
                has_letter && has_digit && all_upper_or_digit_or_hyphen
            };

            if !valid_alnum {
                continue;
            }
        }

        let mut score: i32 = 0;

        if direct_anchor {
            score += 60;
        }
        if nearby_strong_keyword {
            score += 35;
        }
        if subject_has_otp_signal {
            score += 20;
        }

        let compact_len = code.bytes().filter(|&b| b != b'-').count();
        if is_numeric {
            score += match compact_len {
                6 => 18,
                4 | 5 => 10,
                7 | 8 => 8,
                9..=12 => 4,
                _ => 0,
            };
        } else {
            score += match compact_len {
                6 => 12,
                5 | 7 | 8 => 10,
                4 | 9..=12 => 6,
                _ => 0,
            };
        }

        if is_calendar_year(code) && !direct_anchor {
            score -= 45;
        }

        // Penalize numbers appearing in purely promotional/non-OTP context.
        if !direct_anchor && !nearby_strong_keyword && !subject_has_otp_signal {
            continue;
        }

        if score >= 55 {
            candidates.push(ScoredCandidate {
                code: code.to_string(),
                score,
            });
        }
    }

    // Sort by highest score first; keep deterministic ordering on ties.
    candidates.sort_by(|a, b| b.score.cmp(&a.score));

    let best = candidates.first()?;
    let confidence = ((best.score as f32) / 130.0).clamp(0.55, 0.96);
    let expires_minutes = extract_validity_minutes(safe_text, default_ttl_minutes);

    Some(RuleExtractionResult {
        code: best.code.clone(),
        expires_minutes,
        confidence,
        rule_id: None,
        rule_name: None,
        strategy: ExtractionStrategy::Heuristic,
    })
}
