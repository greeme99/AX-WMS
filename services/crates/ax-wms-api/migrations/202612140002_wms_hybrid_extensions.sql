-- AX-WMS 4대 벤치마킹 하이브리드 가산 확장 (12거점, 위험물/랙, 이원화 SKU, LOT/S/N, Wave, STO, 라벨)

-- 1. 12개 거점(공장 7 + 판매법인 5) · 보세창고 · 타임존 확장
ALTER TABLE wms.warehouses
    ADD COLUMN IF NOT EXISTS plant_code VARCHAR(20) NOT NULL DEFAULT 'P01',
    ADD COLUMN IF NOT EXISTS warehouse_type VARCHAR(30) NOT NULL DEFAULT 'MANUFACTURING',
    ADD COLUMN IF NOT EXISTS country_code VARCHAR(8) NOT NULL DEFAULT 'KR',
    ADD COLUMN IF NOT EXISTS timezone VARCHAR(64) NOT NULL DEFAULT 'Asia/Seoul';

-- 2. 구역·랙 시각화·배터리 위험물(SoC) 제한 확장
ALTER TABLE wms.locations
    ADD COLUMN IF NOT EXISTS zone_code VARCHAR(30) NOT NULL DEFAULT 'GEN',
    ADD COLUMN IF NOT EXISTS rack_code VARCHAR(30),
    ADD COLUMN IF NOT EXISTS bay_no INT,
    ADD COLUMN IF NOT EXISTS level_no INT,
    ADD COLUMN IF NOT EXISTS hazmat_class VARCHAR(30),
    ADD COLUMN IF NOT EXISTS max_soc_pct NUMERIC(5, 2),
    ADD COLUMN IF NOT EXISTS temp_zone VARCHAR(30);

-- 3. 제품군별 WMS 물류 속성 Extension (MDM 품목 Projection과 분리 소유)
CREATE TABLE IF NOT EXISTS wms.item_wms_profiles (
    item_id UUID PRIMARY KEY,
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    tracking_mode VARCHAR(20) NOT NULL DEFAULT 'BOX_PLT',
    allocation_rule VARCHAR(10) NOT NULL DEFAULT 'FIFO',
    shelf_life_days INT,
    pack_qty_box NUMERIC(15, 3),
    pack_qty_pallet NUMERIC(15, 3),
    hazmat_flag BOOLEAN NOT NULL DEFAULT FALSE,
    storage_rules JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 4. LOT · 유효기간(FEFO) · 의료기기 UDI · 전장 릴 번호 확장
CREATE TABLE IF NOT EXISTS wms.stock_lots (
    id UUID PRIMARY KEY,
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    item_id UUID NOT NULL,
    lot_no VARCHAR(80) NOT NULL,
    manufactured_at TIMESTAMPTZ,
    expires_at TIMESTAMPTZ,
    udi_code VARCHAR(120),
    reel_no VARCHAR(80),
    attributes JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (company_code, warehouse_id, item_id, lot_no)
);

-- 5. 개별 시리얼(S/N) · 배터리 Grade · SoC 추적
CREATE TABLE IF NOT EXISTS wms.stock_serials (
    id UUID PRIMARY KEY,
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    location_id UUID NOT NULL REFERENCES wms.locations(id),
    item_id UUID NOT NULL,
    lot_no VARCHAR(80) NOT NULL DEFAULT '',
    serial_no VARCHAR(120) NOT NULL,
    grade VARCHAR(20),
    soc_pct NUMERIC(5, 2),
    status VARCHAR(20) NOT NULL DEFAULT 'IN_STOCK',
    attributes JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (company_code, item_id, serial_no)
);

-- 6. 옴니채널 Wave Picking 및 PDA 작업 지시
CREATE TABLE IF NOT EXISTS wms.pick_waves (
    id UUID PRIMARY KEY,
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    wave_no VARCHAR(50) NOT NULL UNIQUE,
    channel_type VARCHAR(30) NOT NULL DEFAULT 'B2B_ENTERPRISE',
    priority INT NOT NULL DEFAULT 5,
    status VARCHAR(20) NOT NULL DEFAULT 'PLANNED',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS wms.pick_tasks (
    id UUID PRIMARY KEY,
    wave_id UUID NOT NULL REFERENCES wms.pick_waves(id) ON DELETE CASCADE,
    warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    outbound_line_id UUID NOT NULL REFERENCES wms.outbound_order_lines(id),
    location_id UUID NOT NULL REFERENCES wms.locations(id),
    assigned_to VARCHAR(100),
    target_qty NUMERIC(15, 3) NOT NULL,
    picked_qty NUMERIC(15, 3) NOT NULL DEFAULT 0,
    scan_verified_at TIMESTAMPTZ,
    status VARCHAR(20) NOT NULL DEFAULT 'OPEN'
);

-- 7. 12개 거점 사간이동(STO) 및 운송중(In-Transit) 추적
CREATE TABLE IF NOT EXISTS wms.stock_transfers (
    id UUID PRIMARY KEY,
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    sto_no VARCHAR(50) NOT NULL UNIQUE,
    from_warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    to_warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    customs_doc_no VARCHAR(80),
    status VARCHAR(20) NOT NULL DEFAULT 'DRAFT',
    in_transit_at TIMESTAMPTZ,
    received_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS wms.stock_transfer_lines (
    id UUID PRIMARY KEY,
    transfer_id UUID NOT NULL REFERENCES wms.stock_transfers(id) ON DELETE CASCADE,
    item_id UUID NOT NULL,
    lot_no VARCHAR(80) NOT NULL DEFAULT '',
    quantity NUMERIC(15, 3) NOT NULL,
    uom VARCHAR(10) NOT NULL
);

-- 8. 대기업(삼성·LG) 납품 라벨 및 수출 패킹 리스트
CREATE TABLE IF NOT EXISTS wms.shipping_labels (
    id UUID PRIMARY KEY,
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    warehouse_id UUID NOT NULL REFERENCES wms.warehouses(id),
    template_type VARCHAR(30) NOT NULL,
    format VARCHAR(10) NOT NULL DEFAULT 'ZPL',
    payload_json JSONB NOT NULL,
    printed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 9. MDM 사업장(12거점) 및 거래처 읽기 전용 Projection (STD-ARC-13)
CREATE TABLE IF NOT EXISTS wms.plant_projections (
    mdm_plant_id UUID PRIMARY KEY,
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    plant_code VARCHAR(20) NOT NULL,
    plant_name VARCHAR(120) NOT NULL,
    country_code VARCHAR(8) NOT NULL DEFAULT 'KR',
    timezone VARCHAR(64) NOT NULL DEFAULT 'Asia/Seoul',
    source_version BIGINT NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (company_code, plant_code)
);

CREATE TABLE IF NOT EXISTS wms.partner_projections (
    mdm_partner_id UUID PRIMARY KEY,
    company_code VARCHAR(10) NOT NULL DEFAULT 'AX',
    partner_code VARCHAR(50) NOT NULL,
    partner_name VARCHAR(200) NOT NULL,
    partner_type VARCHAR(30) NOT NULL,
    source_version BIGINT NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (company_code, partner_code)
);
