-- The Rice v2.1 — Phase 1 additive PostgreSQL migration for Custom Rice Milling
-- Extends warehouses with warehouse_kind ('mill' | 'custody') and adds 7 mill-scoped
-- custom_milling_* tables with exact NUMERIC types, UUIDv7 PKs, and composite indexes.

ALTER TABLE warehouses
    ADD COLUMN IF NOT EXISTS warehouse_kind TEXT NOT NULL DEFAULT 'mill'
    CHECK (warehouse_kind IN ('mill', 'custody'));

CREATE INDEX IF NOT EXISTS idx_warehouses_mill_kind
    ON warehouses(mill_id, warehouse_kind);

-- 1. Custom milling customers (LWW master data)
CREATE TABLE IF NOT EXISTS custom_milling_customers (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    full_name TEXT NOT NULL,
    phone TEXT NOT NULL DEFAULT '',
    phone_normalized TEXT NOT NULL DEFAULT '',
    address TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    version INTEGER NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    synced_at TIMESTAMPTZ,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_cm_customers_mill_phone
    ON custom_milling_customers(mill_id, phone_normalized);
CREATE INDEX IF NOT EXISTS idx_cm_customers_mill_name
    ON custom_milling_customers(mill_id, full_name);

-- 2. Custom milling orders (State machine)
CREATE TABLE IF NOT EXISTS custom_milling_orders (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    order_no TEXT NOT NULL,
    queue_code TEXT NOT NULL DEFAULT '',
    public_token TEXT NOT NULL UNIQUE,
    customer_id UUID REFERENCES custom_milling_customers(id),
    customer_name_snapshot TEXT NOT NULL,
    customer_phone_snapshot TEXT NOT NULL DEFAULT '',
    product_id UUID REFERENCES products(id),
    rice_variety_snapshot TEXT NOT NULL,
    custody_warehouse_id UUID REFERENCES warehouses(id),
    custody_warehouse_name_snapshot TEXT NOT NULL DEFAULT '',
    paddy_bags INTEGER NOT NULL CHECK (paddy_bags > 0),
    paddy_weight_kg NUMERIC(12, 3),
    milled_rice_kg NUMERIC(12, 3) NOT NULL DEFAULT 0,
    milled_rice_bags INTEGER,
    yield_percent NUMERIC(6, 2),
    picked_up_kg NUMERIC(12, 3) NOT NULL DEFAULT 0,
    picked_up_bags INTEGER NOT NULL DEFAULT 0,
    fee_mode TEXT NOT NULL DEFAULT 'byproduct_exchange'
        CHECK (fee_mode IN ('paid', 'byproduct_exchange')),
    fee_unit TEXT NOT NULL DEFAULT 'per_bag'
        CHECK (fee_unit IN ('per_kg', 'per_bag', 'flat')),
    fee_rate NUMERIC(14, 2) NOT NULL DEFAULT 0,
    service_fee NUMERIC(14, 2) NOT NULL DEFAULT 0,
    payment_status TEXT NOT NULL DEFAULT 'unpaid'
        CHECK (payment_status IN ('unpaid', 'paid', 'waived', 'voided')),
    payment_method TEXT NOT NULL DEFAULT ''
        CHECK (payment_method IN ('', 'cash', 'transfer', 'cheque')),
    payment_reference TEXT NOT NULL DEFAULT '',
    paid_at TIMESTAMPTZ,
    paid_by TEXT,
    status TEXT NOT NULL DEFAULT 'queued'
        CHECK (status IN ('queued', 'milling', 'ready', 'partial_pickup', 'picked_up', 'voided')),
    remarks TEXT NOT NULL DEFAULT '',
    void_reason TEXT,
    voided_by TEXT,
    voided_at TIMESTAMPTZ,
    created_by TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    synced_at TIMESTAMPTZ,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (mill_id, order_no)
);
CREATE INDEX IF NOT EXISTS idx_cm_orders_mill_status_date
    ON custom_milling_orders(mill_id, status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_cm_orders_mill_queue
    ON custom_milling_orders(mill_id, queue_code);
CREATE INDEX IF NOT EXISTS idx_cm_orders_mill_customer
    ON custom_milling_orders(mill_id, customer_id);
CREATE INDEX IF NOT EXISTS idx_cm_orders_mill_phone
    ON custom_milling_orders(mill_id, customer_phone_snapshot);

-- 3. Custom milling runs (State machine)
CREATE TABLE IF NOT EXISTS custom_milling_runs (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    run_no TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open'
        CHECK (status IN ('open', 'completed', 'voided')),
    started_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_at TIMESTAMPTZ,
    total_orders INTEGER NOT NULL DEFAULT 0,
    total_paddy_bags INTEGER NOT NULL DEFAULT 0,
    weighed_paddy_kg NUMERIC(12, 3) NOT NULL DEFAULT 0,
    total_milled_rice_kg NUMERIC(12, 3) NOT NULL DEFAULT 0,
    total_milled_rice_bags INTEGER NOT NULL DEFAULT 0,
    total_byproducts_kg NUMERIC(12, 3) NOT NULL DEFAULT 0,
    milled_rice_yield_percent NUMERIC(6, 2),
    remarks TEXT NOT NULL DEFAULT '',
    void_reason TEXT,
    voided_by TEXT,
    voided_at TIMESTAMPTZ,
    created_by TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    synced_at TIMESTAMPTZ,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (mill_id, run_no)
);
CREATE INDEX IF NOT EXISTS idx_cm_runs_mill_status_date
    ON custom_milling_runs(mill_id, status, created_at DESC);

-- 4. Custom milling bags (Per-bag tags, State machine)
CREATE TABLE IF NOT EXISTS custom_milling_bags (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    order_id UUID NOT NULL REFERENCES custom_milling_orders(id) ON DELETE CASCADE,
    bag_index INTEGER NOT NULL CHECK (bag_index > 0),
    bag_total INTEGER NOT NULL CHECK (bag_total > 0),
    bag_tag_code TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'waiting'
        CHECK (status IN ('waiting', 'scanned', 'milled', 'voided')),
    run_id UUID REFERENCES custom_milling_runs(id),
    scanned_at TIMESTAMPTZ,
    scanned_by TEXT,
    milled_at TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    synced_at TIMESTAMPTZ,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (mill_id, bag_tag_code),
    UNIQUE (order_id, bag_index)
);
CREATE INDEX IF NOT EXISTS idx_cm_bags_order
    ON custom_milling_bags(order_id);
CREATE INDEX IF NOT EXISTS idx_cm_bags_mill_status
    ON custom_milling_bags(mill_id, status);
CREATE INDEX IF NOT EXISTS idx_cm_bags_run
    ON custom_milling_bags(run_id)
    WHERE run_id IS NOT NULL;

-- 5. Custom milling run orders (Append-only link + per-order run output)
CREATE TABLE IF NOT EXISTS custom_milling_run_orders (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    run_id UUID NOT NULL REFERENCES custom_milling_runs(id) ON DELETE CASCADE,
    order_id UUID NOT NULL REFERENCES custom_milling_orders(id) ON DELETE CASCADE,
    scanned_bags INTEGER NOT NULL DEFAULT 0,
    milled_rice_kg NUMERIC(12, 3) NOT NULL DEFAULT 0,
    milled_rice_bags INTEGER,
    completed_at TIMESTAMPTZ,
    completed_by TEXT,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    synced_at TIMESTAMPTZ,
    UNIQUE (run_id, order_id)
);
CREATE INDEX IF NOT EXISTS idx_cm_run_orders_run
    ON custom_milling_run_orders(run_id);
CREATE INDEX IF NOT EXISTS idx_cm_run_orders_order
    ON custom_milling_run_orders(order_id);

-- 6. Custom milling byproducts (Append-only run byproduct ledger)
CREATE TABLE IF NOT EXISTS custom_milling_byproducts (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    run_id UUID NOT NULL REFERENCES custom_milling_runs(id) ON DELETE CASCADE,
    kind TEXT NOT NULL
        CHECK (kind IN ('fine_bran', 'coarse_bran', 'broken_rice', 'husk', 'other')),
    product_id UUID REFERENCES products(id),
    product_name_snapshot TEXT NOT NULL,
    warehouse_id UUID REFERENCES warehouses(id),
    warehouse_name_snapshot TEXT NOT NULL DEFAULT '',
    quantity_kg NUMERIC(12, 3) NOT NULL CHECK (quantity_kg > 0),
    belongs_to_mill BOOLEAN NOT NULL DEFAULT TRUE,
    note TEXT NOT NULL DEFAULT '',
    created_by TEXT NOT NULL,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    synced_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_cm_byproducts_run
    ON custom_milling_byproducts(run_id);
CREATE INDEX IF NOT EXISTS idx_cm_byproducts_mill_date
    ON custom_milling_byproducts(mill_id, created_at DESC);

-- 7. Custom milling pickups (Append-only pickup / partial pickup ledger)
CREATE TABLE IF NOT EXISTS custom_milling_pickups (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    order_id UUID NOT NULL REFERENCES custom_milling_orders(id) ON DELETE CASCADE,
    pickup_kg NUMERIC(12, 3) NOT NULL DEFAULT 0 CHECK (pickup_kg >= 0),
    pickup_bags INTEGER NOT NULL DEFAULT 0 CHECK (pickup_bags >= 0),
    receiver_name TEXT NOT NULL DEFAULT '',
    fee_paid NUMERIC(14, 2) NOT NULL DEFAULT 0,
    payment_method TEXT NOT NULL DEFAULT ''
        CHECK (payment_method IN ('', 'cash', 'transfer', 'cheque')),
    payment_reference TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    created_by TEXT NOT NULL,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    synced_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_cm_pickups_order
    ON custom_milling_pickups(order_id);
CREATE INDEX IF NOT EXISTS idx_cm_pickups_mill_date
    ON custom_milling_pickups(mill_id, created_at DESC);
