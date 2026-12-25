use regex::{Regex, RegexBuilder};
use vericode_core::{CodeType, NormalizedEmail, VericodeError, VericodeResult};

pub const MAX_INPUT_CHARS: usize = 32_768;
pub const MAX_PATTERN_LEN: usize = 512;
pub const REGEX_SIZE_LIMIT: usize = 1 << 20;

/// Truncates untrusted email text to a safe character budget before regex execution.
pub fn truncate_safe_input(text: &str) -> &str {
    if text.len() <= MAX_INPUT_CHARS {
        return text;
    }
    let mut end = MAX_INPUT_CHARS;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Compiles a regex using Rust's linear-time NFA/DFA engine with strict size bounds
/// to prevent memory exhaustion or catastrophic backtracking.
pub fn compile_safe_regex(pattern: &str) -> VericodeResult<Regex> {
    compile_safe_regex_with_case(pattern, false)
}

/// Compiles a case-insensitive regex for sender and subject scope matching.
pub fn compile_safe_regex_case_insensitive(pattern: &str) -> VericodeResult<Regex> {
    compile_safe_regex_with_case(pattern, true)
}

fn compile_safe_regex_with_case(pattern: &str, case_insensitive: bool) -> VericodeResult<Regex> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return Err(VericodeError::Rule(
            "Regular expression pattern must not be empty".to_string(),
        ));
    }
    if trimmed.len() > MAX_PATTERN_LEN {
        return Err(VericodeError::Rule(format!(
            "Regular expression exceeds maximum length of {MAX_PATTERN_LEN} characters"
        )));
    }
    RegexBuilder::new(trimmed)
        .case_insensitive(case_insensitive)
        .size_limit(REGEX_SIZE_LIMIT)
        .dfa_size_limit(REGEX_SIZE_LIMIT)
        .build()
        .map_err(|err| VericodeError::Rule(format!("Invalid regular expression: {err}")))
}

/// Matches a sender pattern against the trimmed sender address, trimmed display name,
/// or combined sender string so anchored patterns like `^security@example\.com$` work reliably.
pub fn matches_sender(re: &Regex, email: &NormalizedEmail) -> bool {
    let addr = email.sender_address.trim();
    if !addr.is_empty() && re.is_match(truncate_safe_input(addr)) {
        return true;
    }

    let display = email.sender_display.trim();
    if !display.is_empty() && re.is_match(truncate_safe_input(display)) {
        return true;
    }

    if !addr.is_empty() && !display.is_empty() {
        let combined = format!("{display} <{addr}>");
        if re.is_match(truncate_safe_input(&combined)) {
            return true;
        }
        let legacy_combined = format!("{addr} {display}");
        if re.is_match(truncate_safe_input(&legacy_combined)) {
            return true;
        }
    }

    false
}

/// Rejects overly broad extraction patterns that would cause false positives across arbitrary emails.
pub fn validate_extract_pattern(pattern: &str) -> VericodeResult<Regex> {
    let trimmed = pattern.trim();
    const FORBIDDEN_BROAD_PATTERNS: &[&str] = &[
        r"(\d+)",
        r"(.+)",
        r"(.*)",
        r"(\w+)",
        r"([0-9]+)",
        r"([A-Za-z0-9]+)",
        r"\d+",
        r".+",
    ];
    if FORBIDDEN_BROAD_PATTERNS.contains(&trimmed) {
        return Err(VericodeError::Rule(
            "Extraction regex is too broad and lacks context or length bounds".to_string(),
        ));
    }
    compile_safe_regex(trimmed)
}

pub const MIN_CODE_LEN: usize = 4;
pub const MAX_CODE_LEN: usize = 12;

/// Validates whether an extracted token looks like a legitimate verification code.
/// Supports pure digits, mixed alphanumeric (upper/lower), and grouped hyphenated codes (e.g. `123-456`, `AB12-CD34`)
/// with variable length from 4 to 12 characters.
pub fn is_plausible_code(code: &str, code_type: CodeType, expected_len: Option<u8>) -> bool {
    if code.is_empty()
        || code.starts_with('-')
        || code.ends_with('-')
        || code.contains("--")
    {
        return false;
    }

    let compact_len = code.bytes().filter(|&b| b != b'-').count();
    if !(MIN_CODE_LEN..=MAX_CODE_LEN).contains(&compact_len) {
        return false;
    }
    if let Some(expected) = expected_len {
        let exp = usize::from(expected);
        if code.len() != exp && compact_len != exp {
            return false;
        }
    }

    match code_type {
        CodeType::Numeric => code.bytes().all(|b| b.is_ascii_digit() || b == b'-'),
        CodeType::Alphanumeric => code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-'),
    }
}

/// Checks whether a candidate code looks like a calendar year (e.g. 2025, 2026).
pub fn is_calendar_year(code: &str) -> bool {
    if code.len() != 4 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    matches!(code.parse::<u16>(), Ok(1990..=2099))
}
