-- ServiTec: esquema inicial (SRS sección 9).
-- Importes: NUMERIC. Eventos: TIMESTAMPTZ. Entidades expuestas: UUID.

CREATE SEQUENCE service_code_seq START 1;
CREATE SEQUENCE payment_number_seq START 1;
CREATE SEQUENCE settlement_number_seq START 1;

CREATE TABLE users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    full_name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'operator', 'finance', 'viewer')),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_login_at TIMESTAMPTZ
);

CREATE TABLE refresh_tokens (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    replaced_by_hash TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX refresh_tokens_user_idx ON refresh_tokens(user_id, created_at DESC);

CREATE TABLE customers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name TEXT NOT NULL,
    customer_type TEXT NOT NULL DEFAULT 'person' CHECK (customer_type IN ('person', 'company')),
    phone TEXT,
    email TEXT,
    address TEXT,
    notes TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX customers_name_idx ON customers(name);
CREATE INDEX customers_phone_idx ON customers(phone);

CREATE TABLE workers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name TEXT NOT NULL,
    phone TEXT,
    email TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX workers_name_idx ON workers(name);

CREATE TABLE service_types (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name TEXT NOT NULL UNIQUE,
    description TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE currencies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    symbol TEXT NOT NULL,
    minor_unit_digits INT NOT NULL DEFAULT 2 CHECK (minor_unit_digits >= 0),
    is_active BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE TABLE exchange_rates (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    source_currency_id UUID NOT NULL REFERENCES currencies(id),
    target_currency_id UUID NOT NULL REFERENCES currencies(id),
    rate NUMERIC(24,10) NOT NULL CHECK (rate > 0),
    effective_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    source TEXT,
    created_by UUID REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (source_currency_id <> target_currency_id)
);
CREATE INDEX exchange_rates_pair_idx ON exchange_rates(source_currency_id, target_currency_id, effective_at DESC);

CREATE TABLE payment_methods (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name TEXT NOT NULL UNIQUE,
    is_active BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE TABLE services (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE DEFAULT ('SRV-' || lpad(nextval('service_code_seq')::text, 6, '0')),
    customer_id UUID NOT NULL REFERENCES customers(id),
    service_type_id UUID NOT NULL REFERENCES service_types(id),
    service_date DATE NOT NULL,
    note_number TEXT,
    order_number TEXT,
    description TEXT NOT NULL,
    agreed_amount NUMERIC(20,6),
    agreed_currency_id UUID REFERENCES currencies(id),
    agreed_exchange_rate NUMERIC(24,10) CHECK (agreed_exchange_rate IS NULL OR agreed_exchange_rate > 0),
    agreed_usd NUMERIC(20,6) CHECK (agreed_usd IS NULL OR agreed_usd >= 0),
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'in_progress', 'finished', 'cancelled')),
    notes TEXT,
    created_by UUID REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX services_customer_date_idx ON services(customer_id, service_date);
CREATE INDEX services_status_date_idx ON services(status, service_date);
CREATE INDEX services_code_idx ON services(code);

CREATE TABLE service_workers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    service_id UUID NOT NULL REFERENCES services(id),
    worker_id UUID NOT NULL REFERENCES workers(id),
    assigned_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    UNIQUE (service_id, worker_id)
);
CREATE INDEX service_workers_worker_idx ON service_workers(worker_id, is_active);

CREATE TABLE commission_rules (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name TEXT NOT NULL,
    company_percentage NUMERIC(7,4) NOT NULL CHECK (company_percentage >= 0 AND company_percentage <= 1),
    workers_percentage NUMERIC(7,4) NOT NULL CHECK (workers_percentage >= 0 AND workers_percentage <= 1),
    distribution_method TEXT NOT NULL DEFAULT 'equal' CHECK (distribution_method IN ('equal')),
    valid_from DATE NOT NULL DEFAULT CURRENT_DATE,
    valid_until DATE,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_by UUID REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (company_percentage + workers_percentage = 1)
);

CREATE TABLE payments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    payment_number TEXT NOT NULL UNIQUE DEFAULT ('PAG-' || lpad(nextval('payment_number_seq')::text, 6, '0')),
    payment_date DATE NOT NULL,
    payment_method_id UUID NOT NULL REFERENCES payment_methods(id),
    currency_id UUID NOT NULL REFERENCES currencies(id),
    original_amount NUMERIC(20,6) NOT NULL CHECK (original_amount > 0),
    exchange_rate_id UUID REFERENCES exchange_rates(id),
    applied_exchange_rate NUMERIC(24,10) CHECK (applied_exchange_rate IS NULL OR applied_exchange_rate > 0),
    usd_equivalent NUMERIC(20,6) CHECK (usd_equivalent IS NULL OR usd_equivalent > 0),
    reference TEXT,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'confirmed', 'voided')),
    notes TEXT,
    is_historical BOOLEAN NOT NULL DEFAULT FALSE,
    void_reason TEXT,
    created_by UUID REFERENCES users(id),
    confirmed_by UUID REFERENCES users(id),
    confirmed_at TIMESTAMPTZ,
    voided_by UUID REFERENCES users(id),
    voided_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX payments_date_status_idx ON payments(payment_date, status);
CREATE INDEX payments_reference_idx ON payments(reference);

CREATE TABLE payment_applications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    payment_id UUID NOT NULL REFERENCES payments(id),
    service_id UUID NOT NULL REFERENCES services(id),
    applied_original_amount NUMERIC(20,6) NOT NULL CHECK (applied_original_amount > 0),
    applied_usd_amount NUMERIC(20,6) NOT NULL CHECK (applied_usd_amount >= 0),
    company_share_usd NUMERIC(20,6) NOT NULL DEFAULT 0 CHECK (company_share_usd >= 0),
    workers_pool_usd NUMERIC(20,6) NOT NULL DEFAULT 0 CHECK (workers_pool_usd >= 0),
    company_percentage NUMERIC(7,4) NOT NULL DEFAULT 0.5,
    workers_percentage NUMERIC(7,4) NOT NULL DEFAULT 0.5,
    participant_count INT NOT NULL DEFAULT 0 CHECK (participant_count >= 0),
    commission_rule_id UUID NOT NULL REFERENCES commission_rules(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (payment_id, service_id)
);
CREATE INDEX payment_applications_service_idx ON payment_applications(service_id);

CREATE TABLE commissions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    payment_application_id UUID NOT NULL REFERENCES payment_applications(id),
    service_id UUID NOT NULL REFERENCES services(id),
    worker_id UUID NOT NULL REFERENCES workers(id),
    commission_rule_id UUID NOT NULL REFERENCES commission_rules(id),
    calculation_base_usd NUMERIC(20,6) NOT NULL CHECK (calculation_base_usd >= 0),
    workers_percentage_snapshot NUMERIC(7,4) NOT NULL,
    participant_count_snapshot INT NOT NULL CHECK (participant_count_snapshot > 0),
    amount_usd NUMERIC(20,6) NOT NULL CHECK (amount_usd >= 0),
    status TEXT NOT NULL DEFAULT 'generated' CHECK (status IN ('generated', 'partially_settled', 'settled', 'reversed')),
    generated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (payment_application_id, worker_id)
);
CREATE INDEX commissions_worker_status_idx ON commissions(worker_id, status, generated_at);
CREATE INDEX commissions_service_idx ON commissions(service_id);

CREATE TABLE commission_adjustments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    commission_id UUID NOT NULL REFERENCES commissions(id),
    amount_usd NUMERIC(20,6) NOT NULL,
    reason TEXT NOT NULL,
    created_by UUID REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX commission_adjustments_commission_idx ON commission_adjustments(commission_id);

CREATE TABLE settlements (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    settlement_number TEXT NOT NULL UNIQUE DEFAULT ('LIQ-' || lpad(nextval('settlement_number_seq')::text, 6, '0')),
    worker_id UUID NOT NULL REFERENCES workers(id),
    settlement_date DATE NOT NULL,
    currency_id UUID NOT NULL REFERENCES currencies(id),
    total_amount NUMERIC(20,6) NOT NULL CHECK (total_amount > 0),
    exchange_rate NUMERIC(24,10) CHECK (exchange_rate IS NULL OR exchange_rate > 0),
    total_amount_usd NUMERIC(20,6) NOT NULL CHECK (total_amount_usd > 0),
    payment_method_id UUID NOT NULL REFERENCES payment_methods(id),
    reference TEXT,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'confirmed', 'voided')),
    notes TEXT,
    void_reason TEXT,
    created_by UUID REFERENCES users(id),
    confirmed_by UUID REFERENCES users(id),
    confirmed_at TIMESTAMPTZ,
    voided_by UUID REFERENCES users(id),
    voided_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX settlements_worker_date_idx ON settlements(worker_id, settlement_date);

CREATE TABLE settlement_details (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    settlement_id UUID NOT NULL REFERENCES settlements(id),
    commission_id UUID NOT NULL REFERENCES commissions(id),
    amount_usd NUMERIC(20,6) NOT NULL CHECK (amount_usd > 0),
    UNIQUE (settlement_id, commission_id)
);
CREATE INDEX settlement_details_commission_idx ON settlement_details(commission_id);

CREATE TABLE excel_imports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    file_name TEXT NOT NULL,
    file_hash TEXT,
    imported_by UUID REFERENCES users(id),
    imported_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    total_rows INT NOT NULL DEFAULT 0,
    successful_rows INT NOT NULL DEFAULT 0,
    warning_rows INT NOT NULL DEFAULT 0,
    error_rows INT NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'preview' CHECK (status IN ('preview', 'completed', 'failed')),
    notes TEXT
);

CREATE TABLE excel_import_rows (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    import_id UUID NOT NULL REFERENCES excel_imports(id) ON DELETE CASCADE,
    source_row_number INT NOT NULL,
    raw_data JSONB NOT NULL,
    normalized_data JSONB NOT NULL,
    created_service_id UUID REFERENCES services(id),
    created_payment_id UUID REFERENCES payments(id),
    status TEXT NOT NULL DEFAULT 'valid' CHECK (status IN ('valid', 'warning', 'error', 'imported', 'skipped')),
    warnings JSONB NOT NULL DEFAULT '[]'::jsonb,
    errors JSONB NOT NULL DEFAULT '[]'::jsonb,
    UNIQUE (import_id, source_row_number)
);

CREATE TABLE audit_logs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID REFERENCES users(id),
    entity_type TEXT NOT NULL,
    entity_id UUID,
    action TEXT NOT NULL,
    before_data JSONB,
    after_data JSONB,
    ip_address TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX audit_logs_entity_idx ON audit_logs(entity_type, entity_id, created_at DESC);
CREATE INDEX audit_logs_created_idx ON audit_logs(created_at DESC);

CREATE TABLE idempotency_keys (
    scope TEXT NOT NULL,
    key TEXT NOT NULL,
    user_id UUID REFERENCES users(id),
    response JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (scope, key)
);

-- Mantiene updated_at de las entidades editables.
CREATE OR REPLACE FUNCTION set_updated_at() RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = now();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER users_updated_at BEFORE UPDATE ON users FOR EACH ROW EXECUTE FUNCTION set_updated_at();
CREATE TRIGGER customers_updated_at BEFORE UPDATE ON customers FOR EACH ROW EXECUTE FUNCTION set_updated_at();
CREATE TRIGGER workers_updated_at BEFORE UPDATE ON workers FOR EACH ROW EXECUTE FUNCTION set_updated_at();
CREATE TRIGGER service_types_updated_at BEFORE UPDATE ON service_types FOR EACH ROW EXECUTE FUNCTION set_updated_at();
CREATE TRIGGER services_updated_at BEFORE UPDATE ON services FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Datos de referencia iniciales.
INSERT INTO currencies (code, name, symbol, minor_unit_digits) VALUES
    ('USD', 'Dólar estadounidense', '$', 2),
    ('VES', 'Bolívar venezolano', 'Bs', 2);

INSERT INTO payment_methods (name) VALUES
    ('Pago móvil'),
    ('Transferencia'),
    ('Efectivo'),
    ('Otros');

INSERT INTO commission_rules (name, company_percentage, workers_percentage, distribution_method, valid_from)
SELECT 'Regla inicial 50/50', 0.50, 0.50, 'equal', CURRENT_DATE
WHERE NOT EXISTS (SELECT 1 FROM commission_rules);

INSERT INTO service_types (name, description) VALUES
    ('Mantenimiento', 'Mantenimiento preventivo o correctivo'),
    ('Servicios varios', 'Trabajos generales'),
    ('Instalación de programas', 'Instalación y configuración de software'),
    ('Revisión', 'Diagnóstico y revisión'),
    ('Instalación de sistema operativo', 'Instalación y configuración del sistema operativo');
