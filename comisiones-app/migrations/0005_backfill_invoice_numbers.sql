-- Los documentos históricos que ya eran facturas (en proceso o pagadas) no
-- tenían número de factura porque el modelo anterior solo manejaba el código
-- del servicio. Se les asigna uno para que la interfaz y los reportes los
-- muestren de forma consistente.
DO $$
DECLARE
    document RECORD;
BEGIN
    FOR document IN
        SELECT id
        FROM services
        WHERE status IN ('in_process', 'paid')
          AND invoice_number IS NULL
        ORDER BY service_date, created_at, id
    LOOP
        UPDATE services
        SET invoice_number = 'FAC-' || lpad(nextval('invoice_number_seq')::text, 6, '0'),
            invoice_date = COALESCE(invoice_date, service_date)
        WHERE id = document.id;
    END LOOP;
END $$;
