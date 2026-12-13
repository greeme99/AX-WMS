-- AX-WMS 기존 17개 테이블 무파괴 베이스라인 마이그레이션 (axedp.wms 스키마 승계)
CREATE SCHEMA IF NOT EXISTS wms;

CREATE TABLE IF NOT EXISTS wms.outbox (
    id UUID PRIMARY KEY,
    type VARCHAR(200) NOT NULL,
    source VARCHAR(100) NOT NULL,
    time TIMESTAMPTZ NOT NULL,
    payload JSONB NOT NULL,
    attempts INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    published_at TIMESTAMPTZ,
    archived_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_outbox_published ON wms.outbox (published_at, created_at);
CREATE INDEX IF NOT EXISTS idx_outbox_archived ON wms.outbox (archived_at, created_at);

CREATE TABLE IF NOT EXISTS wms.processed_events (
    event_id UUID PRIMARY KEY,
    event_type VARCHAR(200) NOT NULL,
    event_source VARCHAR(100) NOT NULL,
    business_key VARCHAR(200) NOT NULL,
    payload_hash VARCHAR(64) NOT NULL,
    processed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_processed_events_type ON wms.processed_events (event_type, processed_at);

CREATE TABLE IF NOT EXISTS wms.idempotency_records (
    scope VARCHAR(700) PRIMARY KEY,
    request_hash VARCHAR(64) NOT NULL,
    state VARCHAR(20) NOT NULL DEFAULT 'PENDING',
    status_code INT,
    response JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_idempotency_expires ON wms.idempotency_records (expires_at);

CREATE TABLE IF NOT EXISTS wms.audit_logs (
    id UUID PRIMARY KEY,
    actor_id VARCHAR(100) NOT NULL,
    action VARCHAR(100) NOT NULL,
    resource VARCHAR(100) NOT NULL,
    resource_id VARCHAR(100),
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    detail JSONB,
    trace_id VARCHAR(100),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_audit_resource ON wms.audit_logs (resource, resource_id, created_at);
CREATE INDEX IF NOT EXISTS idx_audit_actor ON wms.audit_logs (actor_id, created_at);

CREATE TABLE IF NOT EXISTS wms.warehouses (
    id UUID PRIMARY KEY,
    code VARCHAR(30) NOT NULL,
    name VARCHAR(120) NOT NULL,
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    status VARCHAR(20) NOT NULL DEFAULT 'ACTIVE',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (company_code, code)
);

CREATE TABLE IF NOT EXISTS wms.locations (
    id UUID PRIMARY KEY,
    warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    code VARCHAR(50) NOT NULL,
    type VARCHAR(20) NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'AVAILABLE',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (warehouse_id, code)
);

CREATE TABLE IF NOT EXISTS wms.outbound_orders (
    id UUID PRIMARY KEY,
    shipment_instruction_id UUID NOT NULL UNIQUE,
    shipment_instruction_no VARCHAR(50) NOT NULL,
    source_version INT NOT NULL,
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    warehouse_code VARCHAR(30) NOT NULL,
    sales_order_id UUID NOT NULL,
    requested_ship_at TIMESTAMPTZ NOT NULL,
    status VARCHAR(30) NOT NULL DEFAULT 'RECEIVED',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_outbound_company_wh ON wms.outbound_orders (company_code, warehouse_code, status);

CREATE TABLE IF NOT EXISTS wms.outbound_order_lines (
    id UUID PRIMARY KEY,
    outbound_order_id UUID NOT NULL REFERENCES wms.outbound_orders(id) ON DELETE CASCADE,
    source_line_id UUID NOT NULL,
    sales_order_line_id UUID NOT NULL,
    item_id UUID NOT NULL,
    instructed_qty NUMERIC(15, 3) NOT NULL,
    allocated_qty NUMERIC(15, 3) NOT NULL DEFAULT 0,
    picked_qty NUMERIC(15, 3) NOT NULL DEFAULT 0,
    issued_qty NUMERIC(15, 3) NOT NULL DEFAULT 0,
    uom VARCHAR(10) NOT NULL,
    lot_policy VARCHAR(10) NOT NULL DEFAULT 'NONE',
    UNIQUE (outbound_order_id, source_line_id)
);

CREATE TABLE IF NOT EXISTS wms.goods_receipts (
    id UUID PRIMARY KEY,
    receipt_no VARCHAR(50) NOT NULL UNIQUE,
    warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    reference_type VARCHAR(30) NOT NULL,
    reference_no VARCHAR(100) NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'DRAFT',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    confirmed_at TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS wms.goods_receipt_lines (
    id UUID PRIMARY KEY,
    goods_receipt_id UUID NOT NULL REFERENCES wms.goods_receipts(id) ON DELETE CASCADE,
    location_id UUID NOT NULL REFERENCES wms.locations(id),
    item_id UUID NOT NULL,
    quantity NUMERIC(15, 3) NOT NULL,
    uom VARCHAR(10) NOT NULL,
    lot_no VARCHAR(80) NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS wms.stock_balances (
    id UUID PRIMARY KEY,
    warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    location_id UUID NOT NULL REFERENCES wms.locations(id),
    item_id UUID NOT NULL,
    lot_no VARCHAR(80) NOT NULL DEFAULT '',
    uom VARCHAR(10) NOT NULL,
    on_hand NUMERIC(15, 3) NOT NULL DEFAULT 0 CHECK (on_hand >= 0),
    allocated NUMERIC(15, 3) NOT NULL DEFAULT 0 CHECK (allocated >= 0),
    hold NUMERIC(15, 3) NOT NULL DEFAULT 0 CHECK (hold >= 0),
    version INT NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (warehouse_id, location_id, item_id, lot_no, uom),
    CHECK (on_hand - allocated - hold >= 0)
);
CREATE INDEX IF NOT EXISTS idx_stock_balances_item ON wms.stock_balances (item_id, uom);

CREATE TABLE IF NOT EXISTS wms.stock_ledger_entries (
    id UUID PRIMARY KEY,
    warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    location_id UUID NOT NULL REFERENCES wms.locations(id),
    item_id UUID NOT NULL,
    lot_no VARCHAR(80) NOT NULL DEFAULT '',
    uom VARCHAR(10) NOT NULL,
    movement_type VARCHAR(30) NOT NULL,
    quantity NUMERIC(15, 3) NOT NULL,
    balance_after NUMERIC(15, 3) NOT NULL,
    reference_type VARCHAR(30) NOT NULL,
    reference_id UUID NOT NULL,
    reference_line_id UUID,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_ledger_wh_loc_item ON wms.stock_ledger_entries (warehouse_id, location_id, item_id, occurred_at);

CREATE TABLE IF NOT EXISTS wms.stock_allocations (
    id UUID PRIMARY KEY,
    outbound_line_id UUID NOT NULL REFERENCES wms.outbound_order_lines(id) ON DELETE CASCADE,
    stock_balance_id UUID NOT NULL REFERENCES wms.stock_balances(id),
    quantity NUMERIC(15, 3) NOT NULL,
    picked_qty NUMERIC(15, 3) NOT NULL DEFAULT 0,
    issued_qty NUMERIC(15, 3) NOT NULL DEFAULT 0,
    status VARCHAR(20) NOT NULL DEFAULT 'ACTIVE',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (outbound_line_id, stock_balance_id)
);

CREATE TABLE IF NOT EXISTS wms.item_references (
    item_id UUID PRIMARY KEY,
    item_code VARCHAR(50) NOT NULL,
    item_name VARCHAR(200) NOT NULL,
    base_uom VARCHAR(10) NOT NULL,
    status VARCHAR(20) NOT NULL,
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    revision VARCHAR(20) NOT NULL,
    source_updated_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE IF NOT EXISTS wms.cycle_counts (
    id UUID PRIMARY KEY,
    count_no VARCHAR(50) NOT NULL UNIQUE,
    warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    location_id UUID NOT NULL REFERENCES wms.locations(id),
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    status VARCHAR(20) NOT NULL DEFAULT 'COUNTED',
    counted_at TIMESTAMPTZ NOT NULL,
    created_by VARCHAR(100) NOT NULL,
    approved_by VARCHAR(100),
    approved_at TIMESTAMPTZ,
    posted_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS wms.cycle_count_lines (
    id UUID PRIMARY KEY,
    cycle_count_id UUID NOT NULL REFERENCES wms.cycle_counts(id) ON DELETE CASCADE,
    item_id UUID NOT NULL,
    lot_no VARCHAR(80) NOT NULL DEFAULT '',
    uom VARCHAR(10) NOT NULL,
    system_qty NUMERIC(15, 3) NOT NULL,
    counted_qty NUMERIC(15, 3) NOT NULL,
    UNIQUE (cycle_count_id, item_id, lot_no, uom)
);

CREATE TABLE IF NOT EXISTS wms.stock_adjustments (
    id UUID PRIMARY KEY,
    warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    location_id UUID NOT NULL REFERENCES wms.locations(id),
    item_id UUID NOT NULL,
    lot_no VARCHAR(80) NOT NULL DEFAULT '',
    uom VARCHAR(10) NOT NULL,
    delta NUMERIC(15, 3) NOT NULL,
    qty_before NUMERIC(15, 3) NOT NULL,
    qty_after NUMERIC(15, 3) NOT NULL,
    reason VARCHAR(500) NOT NULL,
    cycle_count_id UUID REFERENCES wms.cycle_counts(id),
    approved_by VARCHAR(100) NOT NULL,
    posted_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
