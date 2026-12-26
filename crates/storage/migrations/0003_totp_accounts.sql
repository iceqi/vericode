-- Google Authenticator / RFC 6238 TOTP accounts metadata.
-- Base32 secret keys are NEVER stored here; they live exclusively in OS credential storage under `totp:{id}`.

CREATE TABLE IF NOT EXISTS totp_accounts (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    issuer TEXT NOT NULL DEFAULT '',
    account_name TEXT NOT NULL DEFAULT '',
    digits INTEGER NOT NULL DEFAULT 6,
    period_secs INTEGER NOT NULL DEFAULT 30,
    algorithm TEXT NOT NULL DEFAULT 'SHA1',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_totp_accounts_created_at
    ON totp_accounts(created_at DESC);
