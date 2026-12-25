use crate::heuristic::{extract_validity_minutes, find_interference_spans, overlaps_any};
use crate::safety::{
    compile_safe_regex, is_calendar_year, is_plausible_code, truncate_safe_input,
    validate_extract_pattern,
};
use std::collections::BTreeSet;
use vericode_core::{LocalParsingRule, NormalizedEmail, RuleVerificationReport};

const MIN_AUTO_ENABLE_CONFIDENCE: f32 = 0.75;

/// Verifies a structured parsing rule (AI-generated or user-edited) against a concrete email.
/// Checks schema invariants, regex safety, false-positive interference, ambiguity, and consistency.
pub fn verify_rule_against_email(
    rule: &LocalParsingRule,
    email: &NormalizedEmail,
    expected_candidate_hint: Option<&str>,
    default_ttl_minutes: u32,
) -> RuleVerificationReport {
    let mut issues: Vec<String> = Vec::new();
    let mut blocking_failure = false;

    if rule.rule_name.trim().is_empty() || rule.rule_name.trim().len() > 80 {
        blocking_failure = true;
        issues.push("Rule name must be 1 to 80 characters".to_string());
    }

    let has_sender = rule
        .match_cond
        .sender_pattern
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_subject = rule
        .match_cond
        .subject_pattern
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_anchor = rule
        .match_cond
        .body_anchors
        .iter()
        .any(|a| !a.trim().is_empty());

    if !has_sender && !has_subject && !has_anchor {
        blocking_failure = true;
        issues.push(
            "Rule must specify at least one sender, subject, or body anchor condition".to_string(),
        );
    }

    if rule.extract.capture_group == 0 {
        blocking_failure = true;
        issues.push("Capture group must be >= 1".to_string());
    }

    if let Some(len) = rule.extract.code_length {
        if !(4..=8).contains(&len) {
            blocking_failure = true;
            issues.push("Code length must be between 4 and 8".to_string());
        }
    }

    if let Some(ttl) = rule.expires_minutes {
        if !(1..=60).contains(&ttl) {
            issues.push("Expires minutes outside recommended 1..60 range".to_string());
        }
    }

    // Validate sender & subject match regexes against the sample email.
    if let Some(sender_pat) = rule.match_cond.sender_pattern.as_deref() {
        if !sender_pat.trim().is_empty() {
            match compile_safe_regex(sender_pat) {
                Ok(re) => {
                    let haystack = format!("{} {}", email.sender_address, email.sender_display);
                    if !re.is_match(truncate_safe_input(&haystack)) {
                        blocking_failure = true;
                        issues.push("Sender pattern did not match current email".to_string());
                    }
                }
                Err(err) => {
                    blocking_failure = true;
                    issues.push(format!("Invalid sender regex: {err}"));
                }
            }
        }
    }

    if let Some(subject_pat) = rule.match_cond.subject_pattern.as_deref() {
        if !subject_pat.trim().is_empty() {
            match compile_safe_regex(subject_pat) {
                Ok(re) => {
                    if !re.is_match(truncate_safe_input(&email.subject)) {
                        blocking_failure = true;
                        issues.push("Subject pattern did not match current email".to_string());
                    }
                }
                Err(err) => {
                    blocking_failure = true;
                    issues.push(format!("Invalid subject regex: {err}"));
                }
            }
        }
    }

    let safe_body = truncate_safe_input(&email.text_body);
    for anchor in &rule.match_cond.body_anchors {
        let trimmed = anchor.trim();
        if !trimmed.is_empty() && !safe_body.contains(trimmed) {
            blocking_failure = true;
            issues.push(format!("Body anchor '{trimmed}' not found in current email"));
        }
    }

    let extract_re = match validate_extract_pattern(&rule.extract.pattern) {
        Ok(re) => Some(re),
        Err(err) => {
            blocking_failure = true;
            issues.push(err.to_string());
            None
        }
    };

    if let Some(re) = &extract_re {
        if re.captures_len() <= rule.extract.capture_group {
            blocking_failure = true;
            issues.push(format!(
                "Extraction regex does not contain capture group {}",
                rule.extract.capture_group
            ));
        }
    }

    if blocking_failure {
        return RuleVerificationReport {
            passed: false,
            extracted_code: None,
            candidate_count: 0,
            expires_minutes: None,
            auto_enable_eligible: false,
            issues,
        };
    }

    let extract_re = extract_re.expect("checked above");
    let combined = format!("{}\n{}", email.subject, safe_body);
    let safe_combined = truncate_safe_input(&combined);
    let interference_spans = find_interference_spans(safe_combined);

    let mut distinct_codes = BTreeSet::new();
    let mut first_code: Option<String> = None;

    for caps in extract_re.captures_iter(safe_combined) {
        let Some(m) = caps.get(rule.extract.capture_group) else {
            continue;
        };
        let raw = m.as_str().trim();
        let span = m.start()..m.end();

        if overlaps_any(&span, &interference_spans) {
            issues.push(
                "Matched value overlaps phone, order ID, currency, date, URL, or long ID"
                    .to_string(),
            );
            return RuleVerificationReport {
                passed: false,
                extracted_code: None,
                candidate_count: 0,
                expires_minutes: None,
                auto_enable_eligible: false,
                issues,
            };
        }

        if !is_plausible_code(raw, rule.extract.code_type, rule.extract.code_length) {
            issues.push("Extracted token failed length or character type checks".to_string());
            return RuleVerificationReport {
                passed: false,
                extracted_code: None,
                candidate_count: 0,
                expires_minutes: None,
                auto_enable_eligible: false,
                issues,
            };
        }

        if is_calendar_year(raw) && !has_anchor && !has_subject {
            issues.push("Extracted 4-digit value resembles a calendar year without strong anchors".to_string());
            return RuleVerificationReport {
                passed: false,
                extracted_code: None,
                candidate_count: 0,
                expires_minutes: None,
                auto_enable_eligible: false,
                issues,
            };
        }

        if first_code.is_none() {
            first_code = Some(raw.to_string());
        }
        distinct_codes.insert(raw.to_string());
    }

    let candidate_count = distinct_codes.len();
    let Some(extracted_code) = first_code else {
        issues.push("Extraction regex matched zero candidates in current email".to_string());
        return RuleVerificationReport {
            passed: false,
            extracted_code: None,
            candidate_count: 0,
            expires_minutes: None,
            auto_enable_eligible: false,
            issues,
        };
    };

    let mut ambiguous = false;
    if candidate_count > 1 {
        ambiguous = true;
        issues.push(format!(
            "Rule matched {candidate_count} distinct candidates; manual review required"
        ));
    }

    if let Some(hint) = expected_candidate_hint {
        if !hint.is_empty() && hint != extracted_code {
            ambiguous = true;
            issues.push(
                "Extracted result differs from local candidate hint; manual review required"
                    .to_string(),
            );
        }
    }

    if !rule.is_exact() {
        ambiguous = true;
        issues.push(
            "Rule lacks sender or subject scope; manual review recommended before enabling"
                .to_string(),
        );
    }

    if rule.confidence < MIN_AUTO_ENABLE_CONFIDENCE {
        ambiguous = true;
        issues.push("Rule confidence below auto-enable threshold; manual review required".to_string());
    }

    let expires_minutes = Some(
        rule.expires_minutes
            .unwrap_or_else(|| extract_validity_minutes(safe_combined, default_ttl_minutes))
            .clamp(1, 60),
    );

    RuleVerificationReport {
        passed: true,
        extracted_code: Some(extracted_code),
        candidate_count,
        expires_minutes,
        auto_enable_eligible: !ambiguous && issues.is_empty(),
        issues,
    }
}
