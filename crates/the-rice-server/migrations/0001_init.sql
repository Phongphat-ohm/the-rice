-- The Rice — initial PostgreSQL schema (Phase 2, task 2.4)
-- Multi-mill Cloud Sync model: every business table is keyed by UUIDv7 and
-- scoped by mill_id; all hot composite indexes lead with mill_id.
-- Weights/money use exact NUMERIC types; enums mirror the SQLite CHECKs.

CREATE TABLE IF NOT EXISTS mills (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    address TEXT NOT NULL DEFAULT '',
    phone TEXT NOT NULL DEFAULT '',
    tax_id TEXT NOT NULL DEFAULT '',
    buy_prefix TEXT NOT NULL DEFAULT 'BUY',
    sell_prefix TEXT NOT NULL DEFAULT 'SELL',
    rounding_mode TEXT NOT NULL DEFAULT 'two_decimals'
        CHECK (rounding_mode IN ('two_decimals', 'whole_baht')),
    default_paper_size TEXT NOT NULL DEFAULT 'a5_landscape',
    queue_slip_width TEXT NOT NULL DEFAULT '80mm',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS devices (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    device_id TEXT NOT NULL,
    station_code TEXT NOT NULL,
    device_name TEXT NOT NULL DEFAULT '',
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    last_pulled_cursor BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (mill_id, device_id),
    UNIQUE (mill_id, station_code)
);

CREATE TABLE IF NOT EXISTS roles (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    is_system BOOLEAN NOT NULL DEFAULT FALSE,
    is_super_admin BOOLEAN NOT NULL DEFAULT FALSE,
    version INTEGER NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    synced_at TIMESTAMPTZ,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (mill_id, code)
);
CREATE INDEX IF NOT EXISTS idx_roles_mill ON roles(mill_id);

CREATE TABLE IF NOT EXISTS role_permissions (
    role_id UUID REFERENCES roles(id) ON DELETE CASCADE,
    permission_key TEXT NOT NULL,
    PRIMARY KEY (role_id, permission_key)
);

CREATE TABLE IF NOT EXISTS users (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    username TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    full_name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'operator')),
    role_id UUID REFERENCES roles(id),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    must_change_password BOOLEAN NOT NULL DEFAULT FALSE,
    version INTEGER NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    synced_at TIMESTAMPTZ,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (mill_id, username)
);
CREATE INDEX IF NOT EXISTS idx_users_mill ON users(mill_id);

CREATE TABLE IF NOT EXISTS refresh_tokens (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    device_id UUID REFERENCES devices(id),
    issued_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_refresh_tokens_user ON refresh_tokens(user_id);
CREATE INDEX IF NOT EXISTS idx_refresh_tokens_expiry ON refresh_tokens(expires_at)
    WHERE revoked_at IS NULL;

CREATE TABLE IF NOT EXISTS companies (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    phone TEXT NOT NULL DEFAULT '',
    address TEXT NOT NULL DEFAULT '',
    tax_id TEXT NOT NULL DEFAULT '',
    company_type TEXT NOT NULL DEFAULT 'both'
        CHECK (company_type IN ('supplier', 'buyer', 'both')),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    version INTEGER NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    synced_at TIMESTAMPTZ,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (mill_id, code)
);
CREATE INDEX IF NOT EXISTS idx_companies_mill ON companies(mill_id);

CREATE TABLE IF NOT EXISTS warehouses (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    location TEXT NOT NULL DEFAULT '',
    capacity_tons NUMERIC(12, 3) NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    version INTEGER NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    synced_at TIMESTAMPTZ,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (mill_id, code)
);
CREATE INDEX IF NOT EXISTS idx_warehouses_mill ON warehouses(mill_id);

CREATE TABLE IF NOT EXISTS products (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    category TEXT NOT NULL
        CHECK (category IN ('paddy', 'milled_rice', 'broken_rice', 'bran', 'husk', 'other')),
    default_price NUMERIC(14, 2) NOT NULL DEFAULT 0,
    default_price_unit TEXT NOT NULL DEFAULT 'kg' CHECK (default_price_unit IN ('kg', 'ton')),
    default_warehouse_id UUID REFERENCES warehouses(id),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    version INTEGER NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at TIMESTAMPTZ,
    synced_at TIMESTAMPTZ,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (mill_id, code)
);
CREATE INDEX IF NOT EXISTS idx_products_mill ON products(mill_id);

CREATE TABLE IF NOT EXISTS weigh_tickets (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    ticket_no TEXT NOT NULL,
    queue_code TEXT NOT NULL DEFAULT '',
    transaction_type TEXT NOT NULL CHECK (transaction_type IN ('buy', 'sell')),
    status TEXT NOT NULL CHECK (status IN ('pending_out', 'completed', 'voided')),
    license_plate TEXT NOT NULL,
    company_id UUID REFERENCES companies(id),
    company_name_snapshot TEXT NOT NULL,
    product_id UUID REFERENCES products(id),
    product_name_snapshot TEXT NOT NULL,
    product_category_snapshot TEXT NOT NULL DEFAULT 'paddy',
    warehouse_id UUID REFERENCES warehouses(id),
    warehouse_name_snapshot TEXT NOT NULL DEFAULT '',
    time_in TIMESTAMPTZ NOT NULL,
    time_out TIMESTAMPTZ,
    weight_deduct_value NUMERIC(12, 3) NOT NULL DEFAULT 0,
    weight_deduct_mode TEXT NOT NULL DEFAULT 'percent'
        CHECK (weight_deduct_mode IN ('percent', 'kg')),
    unit_price NUMERIC(14, 2) NOT NULL DEFAULT 0,
    price_unit TEXT NOT NULL DEFAULT 'kg' CHECK (price_unit IN ('kg', 'ton')),
    money_deduct_value NUMERIC(14, 2) NOT NULL DEFAULT 0,
    money_deduct_mode TEXT NOT NULL DEFAULT 'flat'
        CHECK (money_deduct_mode IN ('flat', 'per_ton')),
    weight_in NUMERIC(12, 3) NOT NULL DEFAULT 0,
    weight_out NUMERIC(12, 3) NOT NULL DEFAULT 0,
    net_weight NUMERIC(12, 3) NOT NULL DEFAULT 0,
    weight_deduct_amount NUMERIC(12, 3) NOT NULL DEFAULT 0,
    remaining_weight NUMERIC(12, 3) NOT NULL DEFAULT 0,
    gross_amount NUMERIC(14, 2) NOT NULL DEFAULT 0,
    money_deduct_amount NUMERIC(14, 2) NOT NULL DEFAULT 0,
    net_amount NUMERIC(14, 2) NOT NULL DEFAULT 0,
    remarks TEXT NOT NULL DEFAULT '',
    payment_status TEXT NOT NULL DEFAULT 'unpaid'
        CHECK (payment_status IN ('unpaid', 'paid', 'voided')),
    payment_method TEXT NOT NULL DEFAULT '' CHECK (payment_method IN ('', 'cash', 'transfer', 'cheque')),
    payment_reference TEXT NOT NULL DEFAULT '',
    paid_at TIMESTAMPTZ,
    paid_by TEXT,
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
    UNIQUE (mill_id, ticket_no)
);
CREATE INDEX IF NOT EXISTS idx_tickets_mill_type_date
    ON weigh_tickets(mill_id, transaction_type, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_tickets_mill_status
    ON weigh_tickets(mill_id, status);
CREATE INDEX IF NOT EXISTS idx_tickets_mill_queue
    ON weigh_tickets(mill_id, queue_code);
CREATE INDEX IF NOT EXISTS idx_tickets_mill_plate
    ON weigh_tickets(mill_id, license_plate);

CREATE TABLE IF NOT EXISTS stock_movements (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    warehouse_id UUID REFERENCES warehouses(id),
    warehouse_name_snapshot TEXT NOT NULL,
    product_id UUID REFERENCES products(id),
    product_name_snapshot TEXT NOT NULL,
    product_category_snapshot TEXT NOT NULL DEFAULT 'paddy',
    movement_type TEXT NOT NULL
        CHECK (movement_type IN ('in', 'out', 'adjust', 'transfer_in', 'transfer_out', 'void_reversal')),
    quantity_kg NUMERIC(12, 3) NOT NULL,
    reference_no TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    created_by TEXT NOT NULL,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    synced_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_stock_mill_wh_product
    ON stock_movements(mill_id, warehouse_id, product_id, created_at);

CREATE TABLE IF NOT EXISTS milling_batches (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    legacy_id INTEGER,
    batch_no TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('in_progress', 'completed', 'voided')),
    started_at TIMESTAMPTZ NOT NULL,
    completed_at TIMESTAMPTZ,
    total_input_kg NUMERIC(12, 3) NOT NULL DEFAULT 0,
    total_output_kg NUMERIC(12, 3) NOT NULL DEFAULT 0,
    milled_rice_kg NUMERIC(12, 3) NOT NULL DEFAULT 0,
    loss_kg NUMERIC(12, 3) NOT NULL DEFAULT 0,
    loss_percent NUMERIC(6, 2) NOT NULL DEFAULT 0,
    yield_percent NUMERIC(6, 2) NOT NULL DEFAULT 0,
    milled_rice_percent NUMERIC(6, 2) NOT NULL DEFAULT 0,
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
    UNIQUE (mill_id, batch_no)
);
CREATE INDEX IF NOT EXISTS idx_milling_mill_status_date
    ON milling_batches(mill_id, status, created_at DESC);

CREATE TABLE IF NOT EXISTS milling_inputs (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    batch_id UUID NOT NULL REFERENCES milling_batches(id) ON DELETE CASCADE,
    warehouse_id UUID REFERENCES warehouses(id),
    warehouse_name_snapshot TEXT NOT NULL,
    product_id UUID REFERENCES products(id),
    product_name_snapshot TEXT NOT NULL,
    product_category_snapshot TEXT NOT NULL DEFAULT 'paddy',
    quantity_kg NUMERIC(12, 3) NOT NULL,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_milling_inputs_batch ON milling_inputs(batch_id);

CREATE TABLE IF NOT EXISTS milling_outputs (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    batch_id UUID NOT NULL REFERENCES milling_batches(id) ON DELETE CASCADE,
    warehouse_id UUID REFERENCES warehouses(id),
    warehouse_name_snapshot TEXT NOT NULL,
    product_id UUID REFERENCES products(id),
    product_name_snapshot TEXT NOT NULL,
    product_category_snapshot TEXT NOT NULL DEFAULT 'milled_rice',
    quantity_kg NUMERIC(12, 3) NOT NULL,
    yield_percent NUMERIC(6, 2) NOT NULL DEFAULT 0,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_milling_outputs_batch ON milling_outputs(batch_id);

CREATE TABLE IF NOT EXISTS milling_revisions (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    batch_id UUID NOT NULL REFERENCES milling_batches(id) ON DELETE CASCADE,
    legacy_id INTEGER,
    revision_no INTEGER NOT NULL,
    reason TEXT NOT NULL,
    summary_note TEXT NOT NULL,
    before_json JSONB NOT NULL,
    after_json JSONB NOT NULL,
    edited_by TEXT NOT NULL,
    edited_at TIMESTAMPTZ NOT NULL,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (batch_id, revision_no)
);

CREATE TABLE IF NOT EXISTS audit_logs (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL REFERENCES mills(id),
    user_id UUID REFERENCES users(id),
    username TEXT NOT NULL,
    action TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    before_json JSONB,
    after_json JSONB,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_audit_mill_created
    ON audit_logs(mill_id, created_at DESC);

CREATE TABLE IF NOT EXISTS app_settings (
    id UUID PRIMARY KEY,
    mill_id UUID NOT NULL UNIQUE REFERENCES mills(id),
    mill_name TEXT NOT NULL DEFAULT '',
    mill_address TEXT NOT NULL DEFAULT '',
    mill_phone TEXT NOT NULL DEFAULT '',
    mill_tax_id TEXT NOT NULL DEFAULT '',
    buy_prefix TEXT NOT NULL DEFAULT 'BUY',
    sell_prefix TEXT NOT NULL DEFAULT 'SELL',
    rounding_mode TEXT NOT NULL DEFAULT 'two_decimals',
    default_paper_size TEXT NOT NULL DEFAULT 'a5_landscape',
    queue_slip_width TEXT NOT NULL DEFAULT '80mm',
    sig_weigher_name TEXT NOT NULL DEFAULT '',
    sig_payer_name TEXT NOT NULL DEFAULT '',
    sig_receiver_name TEXT NOT NULL DEFAULT '',
    allow_manual_signer_edit BOOLEAN NOT NULL DEFAULT FALSE,
    version INTEGER NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    origin_device_id TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS sync_events (
    seq BIGSERIAL PRIMARY KEY,
    event_id UUID NOT NULL UNIQUE,
    mill_id UUID NOT NULL REFERENCES mills(id),
    entity_table TEXT NOT NULL,
    entity_uuid UUID NOT NULL,
    operation TEXT NOT NULL CHECK (operation IN ('insert', 'update', 'delete')),
    payload JSONB NOT NULL,
    origin_device_id TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_sync_events_mill_seq
    ON sync_events(mill_id, seq);

CREATE TABLE IF NOT EXISTS sync_conflicts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    event_id UUID NOT NULL,
    mill_id UUID NOT NULL REFERENCES mills(id),
    entity_table TEXT NOT NULL,
    entity_uuid UUID NOT NULL,
    local_json JSONB NOT NULL,
    incoming_json JSONB NOT NULL,
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'resolved', 'dismissed')),
    resolution JSONB,
    resolved_by TEXT,
    resolved_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_sync_conflicts_pending
    ON sync_conflicts(mill_id, created_at) WHERE status = 'pending';
