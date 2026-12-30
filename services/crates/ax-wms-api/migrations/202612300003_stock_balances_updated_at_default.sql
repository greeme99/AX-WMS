-- Prisma-origin wms.stock_balances.updated_at is NOT NULL without a default,
-- so goods receipt confirmation fails on INSERT. Idempotent.
ALTER TABLE wms.stock_balances ALTER COLUMN updated_at SET DEFAULT now();
