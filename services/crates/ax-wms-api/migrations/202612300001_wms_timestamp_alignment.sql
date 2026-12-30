-- Align NestJS-origin timestamp(3) columns to TIMESTAMPTZ.
-- Existing values are treated as UTC (NestJS stored UTC without zone).
-- Idempotent: columns already TIMESTAMPTZ are skipped by DO block.
DO $$
DECLARE
    r RECORD;
BEGIN
    FOR r IN
        SELECT table_name, column_name
        FROM information_schema.columns
        WHERE table_schema = 'wms'
          AND data_type = 'timestamp without time zone'
        ORDER BY table_name, column_name
    LOOP
        EXECUTE format(
            'ALTER TABLE wms.%I ALTER COLUMN %I TYPE TIMESTAMPTZ USING %I AT TIME ZONE ''UTC''',
            r.table_name, r.column_name, r.column_name
        );
    END LOOP;
END
$$;
