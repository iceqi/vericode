pub mod heuristic;
pub mod safety;
pub mod verify;

pub use heuristic::{extract_heuristic_otp, extract_validity_minutes, has_otp_signal};
pub use verify::verify_rule_against_email;
use safety::{
    compile_safe_regex_case_insensitive, is_plausible_code, matches_sender, truncate_safe_input,
    validate_extract_pattern,
};
use serde::{Deserialize, Serialize};
use vericode_core::{LocalParsingRule, ModuleHealth, ModuleState, NormalizedEmail, VericodeResult};

/// Identifies which priority tier produced an extracted verification code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionStrategy {
    ExactRule,
    GeneralRule,
    Heuristic,
}

/// Result of running the local rule engine on a normalized email.
#[derive(Clone, PartialEq)]
pub struct RuleExtractionResult {
    pub code: String,
    pub expires_minutes: u32,
    pub confidence: f32,
    pub rule_id: Option<String>,
    pub rule_name: Option<String>,
    pub strategy: ExtractionStrategy,
}

impl std::fmt::Debug for RuleExtractionResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuleExtractionResult")
            .field("code", &"[REDACTED]")
            .field("expires_minutes", &self.expires_minutes)
            .field("confidence", &self.confidence)
            .field("rule_id", &self.rule_id)
            .field("rule_name", &self.rule_name)
            .field("strategy", &self.strategy)
            .finish()
    }
}

/// Evaluates a single structured parsing rule against a normalized email.
/// Also reused during P4 AI rule verification & backtesting.
pub fn evaluate_rule(
    rule: &LocalParsingRule,
    email: &NormalizedEmail,
    default_ttl_minutes: u32,
) -> VericodeResult<Option<RuleExtractionResult>> {
    if let Some(sender_pat) = rule.match_cond.sender_pattern.as_deref() {
        if !sender_pat.trim().is_empty() {
            let re = compile_safe_regex_case_insensitive(sender_pat)?;
            if !matches_sender(&re, email) {
                return Ok(None);
            }
        }
    }

    if let Some(subject_pat) = rule.match_cond.subject_pattern.as_deref() {
        if !subject_pat.trim().is_empty() {
            let re = compile_safe_regex_case_insensitive(subject_pat)?;
            if !re.is_match(truncate_safe_input(email.subject.trim())) {
                return Ok(None);
            }
        }
    }

    let safe_body = truncate_safe_input(&email.text_body);
    for anchor in &rule.match_cond.body_anchors {
        let trimmed = anchor.trim();
        if !trimmed.is_empty() && !safe_body.contains(trimmed) {
            return Ok(None);
        }
    }

    let extract_re = validate_extract_pattern(&rule.extract.pattern)?;
    let combined = format!("{}\n{}", email.subject, safe_body);
    let safe_combined = truncate_safe_input(&combined);

    let Some(captures) = extract_re.captures(safe_combined) else {
        return Ok(None);
    };
    let Some(matched) = captures.get(rule.extract.capture_group) else {
        return Ok(None);
    };

    let code = matched.as_str().trim();
    if !is_plausible_code(code, rule.extract.code_type, rule.extract.code_length) {
        return Ok(None);
    }

    let expires_minutes = rule
        .expires_minutes
        .unwrap_or_else(|| extract_validity_minutes(safe_combined, default_ttl_minutes))
        .clamp(1, 60);

    let strategy = if rule.is_exact() {
        ExtractionStrategy::ExactRule
    } else {
        ExtractionStrategy::GeneralRule
    };

    Ok(Some(RuleExtractionResult {
        code: code.to_string(),
        expires_minutes,
        confidence: rule.confidence.clamp(0.0, 1.0),
        rule_id: Some(rule.id.clone()),
        rule_name: Some(rule.rule_name.clone()),
        strategy,
    }))
}

/// Local-first OTP parsing rule engine.
/// Strictly decoupled from `vericode-ai-engine` so local rules always work offline.
#[derive(Debug, Default, Clone)]
pub struct RuleEngine {
    rules: Vec<LocalParsingRule>,
}

impl RuleEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_rules(rules: Vec<LocalParsingRule>) -> Self {
        Self { rules }
    }

    pub fn set_rules(&mut self, rules: Vec<LocalParsingRule>) {
        self.rules = rules;
    }

    pub fn loaded_rule_count(&self) -> usize {
        self.rules.iter().filter(|r| r.enabled).count()
    }

    pub fn health(&self) -> ModuleHealth {
        ModuleHealth {
            module: "rule-engine".to_string(),
            state: ModuleState::Ready,
            detail: Some(format!("{} enabled rules + built-in recognizer", self.loaded_rule_count())),
        }
    }

    /// Runs only persisted enabled local rules (exact rules first, then general rules).
    /// Returns `None` if no saved rule matches so callers can optionally trigger AI learning.
    pub fn extract_saved_rules(
        &self,
        email: &NormalizedEmail,
        default_ttl_minutes: u32,
    ) -> Option<RuleExtractionResult> {
        for rule in self.rules.iter().filter(|r| r.enabled && r.is_exact()) {
            if let Ok(Some(hit)) = evaluate_rule(rule, email, default_ttl_minutes) {
                return Some(hit);
            }
        }

        for rule in self.rules.iter().filter(|r| r.enabled && !r.is_exact()) {
            if let Ok(Some(hit)) = evaluate_rule(rule, email, default_ttl_minutes) {
                return Some(hit);
            }
        }

        None
    }

    /// Runs local extraction following PRD priority:
    /// 1. Enabled exact rules (sender/subject matched)
    /// 2. Enabled general rules
    /// 3. Built-in heuristic OTP recognizer
    pub fn extract(
        &self,
        email: &NormalizedEmail,
        default_ttl_minutes: u32,
    ) -> Option<RuleExtractionResult> {
        if let Some(hit) = self.extract_saved_rules(email, default_ttl_minutes) {
            return Some(hit);
        }

        extract_heuristic_otp(email, default_ttl_minutes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use vericode_core::{CodeType, RuleExtractConfig, RuleMatchCondition};

    fn sample_email(sender: &str, subject: &str, body: &str) -> NormalizedEmail {
        NormalizedEmail {
            uid: 1,
            uidvalidity: Some(100),
            folder: "INBOX".to_string(),
            sender_name: None,
            sender_address: sender.to_string(),
            sender_display: sender.to_string(),
            subject: subject.to_string(),
            text_body: body.to_string(),
            received_at: Utc::now(),
        }
    }

    #[test]
    fn rule_engine_starts_ready_without_ai() {
        let engine = RuleEngine::new();
        let health = engine.health();
        assert_eq!(health.module, "rule-engine");
        assert_eq!(health.state, ModuleState::Ready);
    }

    #[test]
    fn heuristic_extracts_chinese_six_digit_otp_and_validity() {
        let engine = RuleEngine::new();
        let email = sample_email(
            "security@example.com",
            "【示例云】登录验证码",
            "尊敬的用户，您本次登录验证码为：583921，请在 5 分钟内输入完成验证。如非本人操作请忽略。",
        );

        let hit = engine.extract(&email, 10).expect("should extract otp");
        assert_eq!(hit.code, "583921");
        assert_eq!(hit.expires_minutes, 5);
        assert_eq!(hit.strategy, ExtractionStrategy::Heuristic);
    }

    #[test]
    fn heuristic_extracts_english_alphanumeric_otp_and_ignores_year() {
        let engine = RuleEngine::new();
        let email = sample_email(
            "noreply@github.com",
            "Your verification code",
            "Copyright 2026 Example Inc. Your one-time security code is: A7K9P2. Valid for 15 minutes.",
        );

        let hit = engine.extract(&email, 10).expect("should extract alnum otp");
        assert_eq!(hit.code, "A7K9P2");
        assert_eq!(hit.expires_minutes, 15);
    }

    #[test]
    fn heuristic_excludes_order_phone_amount_and_date_false_positives() {
        let engine = RuleEngine::new();
        let email = sample_email(
            "billing@shop.example.com",
            "您的订单已发货",
            "下单日期：2026-12-25 14:30:00，订单号：982341，实付金额：￥1299.00，收货手机号：13800138000。",
        );

        assert!(engine.extract(&email, 10).is_none());
    }

    #[test]
    fn exact_rule_takes_priority_over_general_rule_and_heuristic() {
        let exact = LocalParsingRule {
            id: "rule-exact".to_string(),
            rule_name: "acme_login".to_string(),
            version: 1,
            match_cond: RuleMatchCondition {
                sender_pattern: Some(r"security@acme\.com".to_string()),
                subject_pattern: Some("登录验证".to_string()),
                body_anchors: vec!["动态口令".to_string()],
            },
            extract: RuleExtractConfig {
                pattern: r"动态口令[:：]?\s*(\d{6})".to_string(),
                capture_group: 1,
                code_type: CodeType::Numeric,
                code_length: Some(6),
            },
            expires_minutes: Some(8),
            confidence: 0.99,
            enabled: true,
        };

        let engine = RuleEngine::with_rules(vec![exact]);
        let email = sample_email(
            "security@acme.com",
            "Acme 登录验证通知",
            "请勿泄露：动态口令：904128，参考编号 123456。",
        );

        let hit = engine.extract(&email, 10).expect("exact rule should hit");
        assert_eq!(hit.code, "904128");
        assert_eq!(hit.expires_minutes, 8);
        assert_eq!(hit.rule_id.as_deref(), Some("rule-exact"));
        assert_eq!(hit.strategy, ExtractionStrategy::ExactRule);
    }

    #[test]
    fn rejects_overly_broad_regex_patterns() {
        assert!(validate_extract_pattern(r"(\d+)").is_err());
        assert!(validate_extract_pattern(r"(.+)").is_err());
        assert!(validate_extract_pattern(r"验证码[:：]?\s*(\d{6})").is_ok());
    }

    #[test]
    fn verifier_approves_strict_unique_rule_and_blocks_interference_or_ambiguity() {
        let email = sample_email(
            "security@example.com",
            "登录验证码",
            "尊敬的用户，本次验证码为：583921，5分钟内有效。客服电话 13800138000。",
        );

        let good_rule = LocalParsingRule {
            id: "r1".to_string(),
            rule_name: "example_login_otp".to_string(),
            version: 1,
            match_cond: RuleMatchCondition {
                sender_pattern: Some(r"security@example\.com".to_string()),
                subject_pattern: Some("登录验证码".to_string()),
                body_anchors: vec!["本次验证码为".to_string()],
            },
            extract: RuleExtractConfig {
                pattern: r"验证码为[:：]?\s*(\d{6})".to_string(),
                capture_group: 1,
                code_type: CodeType::Numeric,
                code_length: Some(6),
            },
            expires_minutes: Some(5),
            confidence: 0.96,
            enabled: false,
        };

        let ok_report = verify_rule_against_email(&good_rule, &email, Some("583921"), 10);
        assert!(ok_report.passed);
        assert!(ok_report.auto_enable_eligible);
        assert_eq!(ok_report.extracted_code.as_deref(), Some("583921"));
        assert_eq!(ok_report.candidate_count, 1);

        // Rule matching a phone number fragment must be rejected even with high confidence.
        let phone_rule = LocalParsingRule {
            extract: RuleExtractConfig {
                pattern: r"电话\s*13800(\d{6})".to_string(),
                capture_group: 1,
                code_type: CodeType::Numeric,
                code_length: Some(6),
            },
            confidence: 0.99,
            ..good_rule.clone()
        };
        let bad_report = verify_rule_against_email(&phone_rule, &email, None, 10);
        assert!(!bad_report.passed);
        assert!(!bad_report.auto_enable_eligible);

        // Rule matching two distinct candidates passes backtest but requires manual review.
        let multi_email = sample_email(
            "security@example.com",
            "登录验证码",
            "本次验证码为：583921，备用验证码为：123456",
        );
        let multi_report = verify_rule_against_email(&good_rule, &multi_email, None, 10);
        assert!(multi_report.passed);
        assert_eq!(multi_report.candidate_count, 2);
        assert!(!multi_report.auto_enable_eligible);
    }

    #[test]
    fn accuracy_benchmark_across_diverse_otp_templates_and_distractors() {
        let engine = RuleEngine::new();

        let positive_cases = [
            (
                "noreply@github.com",
                "[GitHub] Please verify your device",
                "Verification code: 492817. Expires in 15 minutes.",
                "492817",
                15,
            ),
            (
                "no-reply@accounts.google.com",
                "Google Verification Code",
                "Your Google verification code is 730194. Valid for 10 minutes.",
                "730194",
                10,
            ),
            (
                "security@aliyun.com",
                "阿里云账号安全验证",
                "【阿里云】您正在进行登录操作，验证码：608421，5分钟内有效，请勿告知他人。",
                "608421",
                5,
            ),
            (
                "notice@bank.example.cn",
                "动态口令通知",
                "【示例银行】动态码 918273，有效期为3分钟。尾号8866消费¥520.00，客服13800138000。",
                "918273",
                3,
            ),
            (
                "auth@cloudflare.com",
                "Your Cloudflare login passcode",
                "Use one-time passcode K8M4P9 to finish signing in. Copyright 2026 Cloudflare.",
                "K8M4P9",
                10,
            ),
            (
                "verify@stripe.com",
                "Stripe security code",
                "Your security code is 552109. Order #99301822 created on 2026-12-25 10:15.",
                "552109",
                10,
            ),
            (
                "10690001",
                "短信验证码",
                "【企业微信】839204是您的登录校验码，请在8分钟内完成验证。",
                "839204",
                8,
            ),
            (
                "security@aws.amazon.com",
                "AWS One-Time Password",
                "Your OTP is 314159. It expires in 20 minutes. Visit https://aws.amazon.com/help?id=123456.",
                "314159",
                20,
            ),
        ];

        for (sender, subject, body, expected_code, expected_ttl) in positive_cases {
            let email = sample_email(sender, subject, body);
            let hit = engine
                .extract(&email, 10)
                .unwrap_or_else(|| panic!("expected OTP extraction for {sender}"));
            assert_eq!(hit.code, expected_code, "code mismatch for {sender}");
            assert_eq!(hit.expires_minutes, expected_ttl, "ttl mismatch for {sender}");
        }

        let negative_cases = [
            (
                "invoice@cloud.example.com",
                "December 2026 Invoice #884920",
                "Total amount due: $128.50 by 2026-12-31. Call 13912345678 for support.",
            ),
            (
                "shipping@mall.example.cn",
                "包裹已派送",
                "【物流】您的订单号 78492011 已由快递员 13800138000 派送，实付￥89.90。",
            ),
            (
                "digest@news.example.com",
                "Weekly Tech Digest 2026",
                "Top 6 articles this week. Read more at https://news.example.com/p/482910.",
            ),
            (
                "hr@company.example.com",
                "会议室预约确认",
                "会议时间：2026-12-25 14:30，会议室号 4021，参会人数 12。",
            ),
        ];

        for (sender, subject, body) in negative_cases {
            let email = sample_email(sender, subject, body);
            assert!(
                engine.extract(&email, 10).is_none(),
                "false positive extracted for {sender}"
            );
        }
    }

    #[test]
    fn anchored_and_case_insensitive_sender_patterns_match_cleanly() {
        let mut email = sample_email(
            "Security@Example.COM",
            "登录验证码",
            "尊敬的用户，您本次验证码为：583921，5分钟内有效。",
        );
        email.sender_display = "Example Security".to_string();

        let rule = LocalParsingRule {
            id: "r-anchored".to_string(),
            rule_name: "example_anchored_sender".to_string(),
            version: 1,
            match_cond: vericode_core::RuleMatchCondition {
                sender_pattern: Some(r"^security@example\.com$".to_string()),
                subject_pattern: Some("^登录验证码$".to_string()),
                body_anchors: vec!["验证码为".to_string()],
            },
            extract: vericode_core::RuleExtractConfig {
                pattern: r"验证码为[:：]?\s*(\d{6})".to_string(),
                capture_group: 1,
                code_type: vericode_core::CodeType::Numeric,
                code_length: Some(6),
            },
            expires_minutes: Some(5),
            confidence: 0.96,
            enabled: true,
        };

        let report = verify_rule_against_email(&rule, &email, Some("583921"), 10);
        assert!(report.passed, "unexpected issues: {:?}", report.issues);
        assert!(report.auto_enable_eligible);
        assert_eq!(report.extracted_code.as_deref(), Some("583921"));

        let extracted = evaluate_rule(&rule, &email, 10)
            .expect("rule evaluation should succeed")
            .expect("anchored sender rule should match at runtime");
        assert_eq!(extracted.code, "583921");
    }

    #[test]
    fn flexible_rules_and_heuristics_handle_variable_length_mixed_alphanumeric_codes() {
        let rule = LocalParsingRule {
            id: "r-flex".to_string(),
            rule_name: "flexible_alnum_otp".to_string(),
            version: 1,
            match_cond: vericode_core::RuleMatchCondition {
                sender_pattern: Some(r"@service\.example\.com".to_string()),
                subject_pattern: None,
                body_anchors: vec!["验证码".to_string()],
            },
            extract: vericode_core::RuleExtractConfig {
                pattern: r"验证码(?:为|是)?[:：]?\s*([A-Za-z0-9-]{4,12})".to_string(),
                capture_group: 1,
                code_type: CodeType::Alphanumeric,
                code_length: None,
            },
            expires_minutes: Some(10),
            confidence: 0.94,
            enabled: true,
        };

        let samples = [
            ("5839", "您的验证码为：5839，请勿泄露。"),
            ("a7k9m2", "本次登录验证码：a7k9m2，5分钟内有效。"),
            ("AB12-CD34", "安全验证码是 AB12-CD34，请尽快输入。"),
            ("9F4A7K2B8C", "一次性验证码：9F4A7K2B8C，10分钟有效。"),
        ];

        for (expected, body) in samples {
            let email = sample_email("noreply@service.example.com", "安全验证", body);
            let report = verify_rule_against_email(&rule, &email, None, 10);
            assert!(report.passed, "failed for {expected}: {:?}", report.issues);
            assert_eq!(report.extracted_code.as_deref(), Some(expected));

            let extracted = evaluate_rule(&rule, &email, 10)
                .expect("eval ok")
                .expect("rule should match");
            assert_eq!(extracted.code, expected);
        }

        // Also verify built-in heuristic without any saved rule handles mixed-case & hyphenated OTPs.
        let engine = RuleEngine::new();
        for (expected, body) in [
            ("a7k9m2", "您的登录验证码：a7k9m2，5分钟内有效。"),
            ("AB12-CD34", "Your verification code: AB12-CD34. Valid for 10 minutes."),
            ("K9mP2xQ8", "Security verification code: K9mP2xQ8."),
        ] {
            let email = sample_email("auth@other.example.com", "Verification", body);
            let hit = engine
                .extract(&email, 10)
                .unwrap_or_else(|| panic!("heuristic missed {expected}"));
            assert_eq!(hit.code, expected);
        }
    }
}
