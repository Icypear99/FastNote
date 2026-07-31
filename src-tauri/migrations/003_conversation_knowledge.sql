-- Columns are added by the migration runner after checking PRAGMA table_info.
-- Keeping the idempotency check in Rust protects databases restored from a partial migration.
SELECT 1;
