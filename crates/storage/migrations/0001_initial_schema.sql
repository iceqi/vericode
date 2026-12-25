-- Vericode initial SQLite schema (V1)
-- All timestamps are stored in UTC ISO-8601 (RFC 3339) format.
-- Sensitive credentials (mailbox passwords, AI API keys, raw device secrets)
-- are NEVER stored in SQLite; only OS secret-store reference keys or hashes are kept here.

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS email_accounts (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    email_address TEXT NOT NULL UNIQUE,
    imap_host TEXT NOT NULL,
    imap_port INTEGER NOT NULL,
    security_mode TEXT NOT NULL DEFAULT 'tls',
    username TEXT NOT NULL,
    secret_ref TEXT NOT NULL UNIQUE,
    enabled INTEGER NOT NULL DEFAULT 1,
    listen_status TEXT NOT NULL DEFAULT 'idle',
    last_error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_email_accounts_enabled ON email_accounts (enabled);

CREATE TABLE IF NOT EXISTS email_cursors (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT NOT NULL,
    folder TEXT NOT NULL DEFAULT 'INBOX',
    uidvalidity INTEGER,
    last_uid INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL,
    UNIQUE (account_id, folder),
    FOREIGN KEY (account_id) REFERENCES email_accounts (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS parsing_rules (
    id TEXT PRIMARY KEY NOT NULL,
    rule_name TEXT NOT NULL UNIQUE,
    source_label TEXT NOT NULL,
    sender_pattern TEXT,
    status TEXT NOT NULL DEFAULT 'pending_review',
    current_version INTEGER NOT NULL DEFAULT 1,
    hit_count INTEGER NOT NULL DEFAULT 0,
    fail_count INTEGER NOT NULL DEFAULT 0,
    learn_count INTEGER NOT NULL DEFAULT 0,
    last_hit_at TEXT,
    created_source TEXT NOT NULL DEFAULT 'manual',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_parsing_rules_status ON parsing_rules (status);

CREATE TABLE IF NOT EXISTS parsing_rule_versions (
    id TEXT PRIMARY KEY NOT NULL,
    rule_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    match_json TEXT NOT NULL,
    extract_json TEXT NOT NULL,
    expires_minutes INTEGER,
    confidence REAL NOT NULL DEFAULT 0.0,
    created_source TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE (rule_id, version),
    FOREIGN KEY (rule_id) REFERENCES parsing_rules (id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS parsing_rule_tests (
    id TEXT PRIMARY KEY NOT NULL,
    rule_id TEXT NOT NULL,
    rule_version INTEGER NOT NULL,
    passed INTEGER NOT NULL,
    extracted_summary TEXT,
    failure_reason TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (rule_id) REFERENCES parsing_rules (id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_parsing_rule_tests_rule_created
    ON parsing_rule_tests (rule_id, created_at DESC);

CREATE TABLE IF NOT EXISTS otp_records (
    id TEXT PRIMARY KEY NOT NULL,
    code TEXT NOT NULL,
    source_type TEXT NOT NULL,
    source_name TEXT NOT NULL,
    sender TEXT NOT NULL,
    subject TEXT,
    received_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    copied INTEGER NOT NULL DEFAULT 0,
    email_account_id TEXT,
    rule_id TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (email_account_id) REFERENCES email_accounts (id) ON DELETE SET NULL,
    FOREIGN KEY (rule_id) REFERENCES parsing_rules (id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_otp_records_expires_at ON otp_records (expires_at);
CREATE INDEX IF NOT EXISTS idx_otp_records_received_at ON otp_records (received_at DESC);

CREATE TABLE IF NOT EXISTS ai_providers (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    base_url TEXT NOT NULL,
    secret_ref TEXT,
    model TEXT NOT NULL,
    timeout_secs INTEGER NOT NULL DEFAULT 30,
    max_retries INTEGER NOT NULL DEFAULT 2,
    enabled INTEGER NOT NULL DEFAULT 0,
    auto_learn INTEGER NOT NULL DEFAULT 1,
    auto_enable_rule INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ai_providers_enabled ON ai_providers (enabled);

CREATE TABLE IF NOT EXISTS ai_learning_logs (
    id TEXT PRIMARY KEY NOT NULL,
    provider_id TEXT,
    rule_id TEXT,
    rule_version INTEGER,
    sender_summary TEXT NOT NULL,
    status TEXT NOT NULL,
    error_code TEXT,
    latency_ms INTEGER,
    created_at TEXT NOT NULL,
    FOREIGN KEY (provider_id) REFERENCES ai_providers (id) ON DELETE SET NULL,
    FOREIGN KEY (rule_id) REFERENCES parsing_rules (id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_ai_learning_logs_created_at ON ai_learning_logs (created_at DESC);
CREATE INDEX IF NOT EXISTS idx_ai_learning_logs_status ON ai_learning_logs (status);

CREATE TABLE IF NOT EXISTS devices (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    platform TEXT NOT NULL DEFAULT 'android',
    last_ip TEXT,
    allow_receive INTEGER NOT NULL DEFAULT 1,
    last_seen_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS device_tokens (
    id TEXT PRIMARY KEY NOT NULL,
    device_id TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    revoked_at TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (device_id) REFERENCES devices (id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_device_tokens_device_id ON device_tokens (device_id);

CREATE TABLE IF NOT EXISTS message_delivery_logs (
    id TEXT PRIMARY KEY NOT NULL,
    message_id TEXT NOT NULL UNIQUE,
    device_id TEXT,
    message_type TEXT NOT NULL,
    received_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    FOREIGN KEY (device_id) REFERENCES devices (id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_message_delivery_logs_expires_at
    ON message_delivery_logs (expires_at);
