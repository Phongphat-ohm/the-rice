-- The Rice — Phase 3 additive PostgreSQL migration
-- Adds per-user RBAC overrides, app_settings.auto_open_queue_slip parity,
-- refresh token family tracking for reuse detection, and idempotent conflict indexing.

CREATE TABLE IF NOT EXISTS user_permission_overrides (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    permission_key TEXT NOT NULL,
    effect TEXT NOT NULL CHECK (effect IN ('grant', 'deny')),
    PRIMARY KEY (user_id, permission_key)
);
CREATE INDEX IF NOT EXISTS idx_user_permission_overrides_user
    ON user_permission_overrides(user_id);

ALTER TABLE app_settings
    ADD COLUMN IF NOT EXISTS auto_open_queue_slip BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE refresh_tokens
    ADD COLUMN IF NOT EXISTS family_id UUID NOT NULL DEFAULT gen_random_uuid();
CREATE INDEX IF NOT EXISTS idx_refresh_tokens_family
    ON refresh_tokens(family_id);

CREATE UNIQUE INDEX IF NOT EXISTS uq_sync_conflicts_mill_event
    ON sync_conflicts(mill_id, event_id);
