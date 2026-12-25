use serde::Deserialize;
use vericode_core::{
    CodeType, LocalParsingRule, RuleExtractConfig, RuleMatchCondition, VericodeError,
    VericodeResult,
};

#[derive(Debug, Deserialize)]
struct RawAiRuleResponse {
    #[serde(default)]
    no_otp: bool,
    rule_name: Option<String>,
    #[serde(default = "default_version")]
    version: u32,
    #[serde(rename = "match")]
    match_cond: Option<RuleMatchCondition>,
    extract: Option<RuleExtractConfig>,
    expires_minutes: Option<u32>,
    #[serde(default = "default_confidence")]
    confidence: f32,
}

fn default_version() -> u32 {
    1
}

fn default_confidence() -> f32 {
    0.5
}

/// Outcome of strictly parsing and schema-validating raw AI model output.
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedAiRuleOutput {
    NoOtp,
    Rule(LocalParsingRule),
}

/// Extracts the first JSON object from an AI response (stripping optional markdown code fences)
/// and validates it against the strict Vericode rule JSON schema.
pub fn parse_ai_rule_json(raw_output: &str) -> VericodeResult<ParsedAiRuleOutput> {
    let json_slice = extract_json_object(raw_output)?;
    let parsed: RawAiRuleResponse = serde_json::from_str(json_slice).map_err(|err| {
        VericodeError::Ai(format!(
            "AI output failed strict JSON schema validation: {err}"
        ))
    })?;

    if parsed.no_otp {
        return Ok(ParsedAiRuleOutput::NoOtp);
    }

    let raw_name = parsed
        .rule_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| VericodeError::Ai("AI rule JSON missing required field 'rule_name'".to_string()))?;

    let rule_name = sanitize_rule_name(raw_name);
    if rule_name.is_empty() {
        return Err(VericodeError::Ai(
            "AI rule_name contains no valid identifier characters".to_string(),
        ));
    }

    let match_cond = parsed
        .match_cond
        .ok_or_else(|| VericodeError::Ai("AI rule JSON missing required field 'match'".to_string()))?;

    let extract = parsed
        .extract
        .ok_or_else(|| VericodeError::Ai("AI rule JSON missing required field 'extract'".to_string()))?;

    if extract.pattern.trim().is_empty() {
        return Err(VericodeError::Ai(
            "AI rule JSON missing non-empty 'extract.pattern'".to_string(),
        ));
    }

    if extract.capture_group == 0 {
        return Err(VericodeError::Ai(
            "AI rule JSON 'extract.capture_group' must be >= 1".to_string(),
        ));
    }

    let normalized_length = match extract.code_length {
        Some(0) | None => None,
        Some(len) if (4..=12).contains(&len) => Some(len),
        Some(_) => {
            return Err(VericodeError::Ai(
                "AI rule JSON 'extract.code_length' must be null or between 4 and 12".to_string(),
            ));
        }
    };

    if !parsed.confidence.is_finite() || !(0.0..=1.0).contains(&parsed.confidence) {
        return Err(VericodeError::Ai(
            "AI rule JSON 'confidence' must be between 0.0 and 1.0".to_string(),
        ));
    }

    let code_type = match extract.code_type {
        CodeType::Numeric => CodeType::Numeric,
        CodeType::Alphanumeric => CodeType::Alphanumeric,
    };

    Ok(ParsedAiRuleOutput::Rule(LocalParsingRule {
        id: String::new(),
        rule_name,
        version: parsed.version.max(1),
        match_cond,
        extract: RuleExtractConfig {
            pattern: extract.pattern,
            capture_group: extract.capture_group,
            code_type,
            code_length: normalized_length,
        },
        expires_minutes: parsed.expires_minutes.map(|m| m.clamp(1, 60)),
        confidence: parsed.confidence,
        enabled: false,
    }))
}

fn extract_json_object(raw: &str) -> VericodeResult<&str> {
    let trimmed = raw.trim();
    let stripped = if trimmed.starts_with("```") {
        let without_open = trimmed
            .trim_start_matches("```json")
            .trim_start_matches("```JSON")
            .trim_start_matches("```")
            .trim();
        without_open.trim_end_matches("```").trim()
    } else {
        trimmed
    };

    let start = stripped.find('{').ok_or_else(|| {
        VericodeError::Ai("AI output did not contain a JSON object".to_string())
    })?;
    let end = stripped.rfind('}').ok_or_else(|| {
        VericodeError::Ai("AI output JSON object was truncated".to_string())
    })?;

    if end < start {
        return Err(VericodeError::Ai(
            "AI output contained malformed JSON boundaries".to_string(),
        ));
    }

    Ok(&stripped[start..=end])
}

fn sanitize_rule_name(input: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = false;

    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if (ch == '_' || ch == '-' || ch == ' ') && !out.is_empty() && !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
        if out.len() >= 64 {
            break;
        }
    }

    out.trim_end_matches('_').to_string()
}
