-- Add next_retry_at column for exponential backoff scheduling.
-- Matches ERP worker pattern: NULL = ready to process, non-NULL = wait until that time.
ALTER TABLE wms.outbox ADD COLUMN IF NOT EXISTS next_retry_at TIMESTAMPTZ;
