-- ServiTec: presupuestos/facturas, cédula de técnicos y liquidaciones quincenales.

-- ---------------------------------------------------------------------------
-- Técnicos: número de identificación obligatorio y único.
-- ---------------------------------------------------------------------------
ALTER TABLE workers ADD COLUMN identification_number TEXT;
CREATE UNIQUE INDEX workers_identification_number_key
    ON workers (lower(btrim(identification_number)))
    WHERE identification_number IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Presupuestos y facturas.
--
-- La tabla `services` pasa a representar el documento comercial (presupuesto
-- o factura). Los conceptos del documento viven en `service_items`.
-- ---------------------------------------------------------------------------
CREATE SEQUENCE invoice_number_seq START 1;
CREATE SEQUENCE quote_number_seq START 1;

ALTER TABLE services
    ALTER COLUMN code SET DEFAULT ('PRE-' || lpad(nextval('quote_number_seq')::text, 6, '0'));

ALTER TABLE services
    ADD COLUMN invoice_number TEXT,
    ADD COLUMN invoice_date DATE,
    ADD COLUMN paid_date DATE;

CREATE UNIQUE INDEX services_invoice_number_key
    ON services (invoice_number)
    WHERE invoice_number IS NOT NULL;

-- Mapea los estados anteriores al nuevo flujo.
ALTER TABLE services DROP CONSTRAINT services_status_check;

-- Los servicios que ya tenían un pago confirmado que cubre el total quedan
-- como facturas pagadas.
UPDATE services s
SET status = 'paid',
    paid_date = paid.last_payment_date,
    invoice_date = COALESCE(s.invoice_date, paid.first_payment_date)
FROM (
    SELECT pa.service_id,
           min(p.payment_date) AS first_payment_date,
           max(p.payment_date) AS last_payment_date,
           sum(pa.applied_usd_amount) AS paid_usd
    FROM payment_applications pa
    JOIN payments p ON p.id = pa.payment_id
    WHERE p.status = 'confirmed'
    GROUP BY pa.service_id
) paid
WHERE s.id = paid.service_id
  AND s.agreed_usd IS NOT NULL
  AND paid.paid_usd >= s.agreed_usd;

UPDATE services
SET status = CASE status
        WHEN 'pending' THEN 'quote'
        WHEN 'in_progress' THEN 'in_process'
        WHEN 'finished' THEN 'in_process'
        WHEN 'cancelled' THEN 'cancelled'
        ELSE 'quote'
    END
WHERE status <> 'paid';

UPDATE services
SET invoice_date = service_date
WHERE status IN ('in_process', 'paid') AND invoice_date IS NULL;

ALTER TABLE services
    ADD CONSTRAINT services_status_check
    CHECK (status IN ('quote', 'in_process', 'paid', 'cancelled'));

CREATE TABLE service_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    service_id UUID NOT NULL REFERENCES services(id) ON DELETE CASCADE,
    service_type_id UUID NOT NULL REFERENCES service_types(id),
    description TEXT NOT NULL,
    quantity NUMERIC(12,2) NOT NULL DEFAULT 1 CHECK (quantity > 0),
    unit_price NUMERIC(20,6) NOT NULL DEFAULT 0 CHECK (unit_price >= 0),
    amount NUMERIC(20,6) NOT NULL DEFAULT 0 CHECK (amount >= 0),
    position INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX service_items_service_idx ON service_items(service_id, position);

-- Cada servicio existente conserva su concepto como un único ítem.
INSERT INTO service_items (service_id, service_type_id, description, quantity, unit_price, amount, position)
SELECT id, service_type_id, description, 1, COALESCE(agreed_amount, 0), COALESCE(agreed_amount, 0), 0
FROM services;

-- Permite identificar el pago automático generado al marcar una factura como
-- pagada y así poder revertirlo si aún no está liquidado.
ALTER TABLE payments ADD COLUMN service_id UUID REFERENCES services(id);
CREATE INDEX payments_service_idx ON payments(service_id);

-- ---------------------------------------------------------------------------
-- Liquidaciones globales por quincena.
-- ---------------------------------------------------------------------------
ALTER TABLE settlements
    ADD COLUMN period_start DATE,
    ADD COLUMN period_end DATE,
    ADD COLUMN paid_date DATE;

ALTER TABLE settlements ALTER COLUMN worker_id DROP NOT NULL;
ALTER TABLE settlements ALTER COLUMN payment_method_id DROP NOT NULL;

ALTER TABLE settlements DROP CONSTRAINT settlements_status_check;
UPDATE settlements
SET status = CASE status
        WHEN 'pending' THEN 'quoted'
        WHEN 'confirmed' THEN 'paid'
        WHEN 'voided' THEN 'voided'
        ELSE 'quoted'
    END;
ALTER TABLE settlements
    ADD CONSTRAINT settlements_status_check
    CHECK (status IN ('quoted', 'paid', 'voided'));

UPDATE settlements
SET period_start = COALESCE(period_start, settlement_date),
    period_end = COALESCE(period_end, settlement_date);

UPDATE settlements
SET paid_date = confirmed_at::date
WHERE status = 'paid' AND paid_date IS NULL;

-- Una comisión solo puede estar reservada en una liquidación vigente. Las
-- liquidaciones anuladas liberan sus detalles para que puedan reutilizarse.
ALTER TABLE settlement_details ADD COLUMN is_active BOOLEAN NOT NULL DEFAULT TRUE;

UPDATE settlement_details sd
SET is_active = FALSE
FROM settlements st
WHERE st.id = sd.settlement_id AND st.status = 'voided';

WITH ranked AS (
    SELECT sd.id,
           row_number() OVER (
               PARTITION BY sd.commission_id
               ORDER BY (st.status = 'paid') DESC, st.created_at DESC, sd.id
           ) AS position
    FROM settlement_details sd
    JOIN settlements st ON st.id = sd.settlement_id
)
UPDATE settlement_details sd
SET is_active = FALSE
FROM ranked r
WHERE sd.id = r.id AND r.position > 1;

CREATE UNIQUE INDEX settlement_details_active_commission_key
    ON settlement_details (commission_id)
    WHERE is_active;

-- Las liquidaciones nuevas son globales (sin trabajador). Las antiguas eran
-- por trabajador y podían repetir fecha, por eso el índice solo cubre las
-- globales.
CREATE UNIQUE INDEX settlements_global_period_key
    ON settlements (period_start, period_end)
    WHERE worker_id IS NULL AND status <> 'voided'
      AND period_start IS NOT NULL AND period_end IS NOT NULL;
