-- Add optional per-mailbox proxy configuration (none / http / socks5)
ALTER TABLE email_accounts ADD COLUMN proxy_mode TEXT NOT NULL DEFAULT 'none'
    CHECK (proxy_mode IN ('none', 'http', 'socks5'));
ALTER TABLE email_accounts ADD COLUMN proxy_host TEXT;
ALTER TABLE email_accounts ADD COLUMN proxy_port INTEGER;
