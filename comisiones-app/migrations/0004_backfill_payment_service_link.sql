-- Vincula los pagos históricos que se aplican a un único servicio. Esto
-- permite que la reversión de una factura pagada encuentre y anule el pago
-- correcto, incluidas las comisiones generadas por datos importados.
UPDATE payments p
SET service_id = linked.service_id
FROM (
    SELECT payment_id, min(service_id::text)::uuid AS service_id
    FROM payment_applications
    GROUP BY payment_id
    HAVING count(DISTINCT service_id) = 1
) linked
WHERE p.id = linked.payment_id
  AND p.service_id IS NULL;
