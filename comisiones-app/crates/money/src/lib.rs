//! Aritmética monetaria exacta para ServiTec.
//!
//! Reglas documentadas (SRS 7.8 y 12.6):
//! - Nunca se usa coma flotante binaria. Todos los importes son `Decimal`.
//! - Los importes monetarios se redondean a 2 decimales con la regla
//!   "mitad hacia arriba" (`MidpointAwayFromZero`).
//! - El residuo de redondeo del reparto equitativo se asigna de forma
//!   determinista a los primeros trabajadores ordenados por id, de 0.01 en 0.01,
//!   de modo que la suma de las comisiones coincide exactamente con el fondo.
//! - La participación de la empresa se calcula primero y el fondo de trabajadores
//!   se obtiene por diferencia, evitando que la suma empresa+trabajadores se
//!   desvíe del importe elegible.

use rust_decimal::{Decimal, RoundingStrategy};
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MONEY_SCALE: u32 = 2;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MoneyError {
    #[error("la cantidad de participantes debe ser mayor que cero")]
    NoParticipants,
    #[error("el importe no puede ser negativo")]
    NegativeAmount,
    #[error("la tasa de cambio debe ser mayor que cero")]
    InvalidRate,
    #[error("no se pudo representar el resultado monetario")]
    Overflow,
}

/// Redondea un importe a la precisión monetaria estándar (2 decimales).
pub fn round_money(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(MONEY_SCALE, RoundingStrategy::MidpointAwayFromZero)
}

/// Importe con precisión monetaria. Se conserva como alias para expresar la intención.
pub type Money = Decimal;

/// Convierte un importe en una moneda a su equivalente en USD usando la tasa
/// "unidades de moneda por 1 USD". Para USD la tasa es 1.
pub fn to_usd(amount: Decimal, rate: Decimal) -> Result<Decimal, MoneyError> {
    if rate <= Decimal::ZERO {
        return Err(MoneyError::InvalidRate);
    }
    Ok(round_money(amount / rate))
}

/// Convierte un importe USD a la moneda destino usando la tasa indicada
/// (unidades de moneda destino por 1 USD).
pub fn from_usd(amount_usd: Decimal, rate: Decimal) -> Result<Decimal, MoneyError> {
    if rate <= Decimal::ZERO {
        return Err(MoneyError::InvalidRate);
    }
    Ok(round_money(amount_usd * rate))
}

/// Resultado del reparto de un importe elegible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Split {
    /// Participación de la empresa.
    pub company_share: Decimal,
    /// Fondo total destinado a los trabajadores.
    pub workers_pool: Decimal,
    /// Participaciones individuales, en el orden recibido.
    pub worker_shares: Vec<Decimal>,
}

/// Reparte un importe elegible entre empresa y trabajadores.
///
/// `workers_percentage` se expresa como fracción (0.50 = 50%). El porcentaje de
/// la empresa es `1 - workers_percentage` para que ambas partes sumen exactamente
/// el importe elegible.
pub fn split_amount(
    eligible_amount: Decimal,
    workers_percentage: Decimal,
    participants: usize,
) -> Result<Split, MoneyError> {
    if eligible_amount < Decimal::ZERO {
        return Err(MoneyError::NegativeAmount);
    }
    if participants == 0 {
        return Err(MoneyError::NoParticipants);
    }
    let eligible = round_money(eligible_amount);
    let workers_pool = round_money(eligible * workers_percentage);
    let company_share = eligible - workers_pool;
    let worker_shares = distribute_evenly(workers_pool, participants)?;
    Ok(Split {
        company_share,
        workers_pool,
        worker_shares,
    })
}

/// Divide un fondo en partes iguales con reparto determinista del residuo.
///
/// El residuo (múltiplos de 0.01) se asigna a las primeras posiciones. El
/// llamador debe ordenar a los trabajadores por un criterio estable (id) para
/// que el resultado sea reproducible.
pub fn distribute_evenly(pool: Decimal, participants: usize) -> Result<Vec<Decimal>, MoneyError> {
    if participants == 0 {
        return Err(MoneyError::NoParticipants);
    }
    if pool < Decimal::ZERO {
        return Err(MoneyError::NegativeAmount);
    }
    let pool = round_money(pool);
    let count = Decimal::from(participants as u64);
    let base = (pool / count).round_dp_with_strategy(MONEY_SCALE, RoundingStrategy::ToZero);
    let assigned = base
        .checked_mul(count)
        .ok_or(MoneyError::Overflow)?;
    let remainder = pool - assigned;
    let cents = (remainder * Decimal::from(100u64))
        .round_dp_with_strategy(0, RoundingStrategy::ToZero)
        .to_u32()
        .unwrap_or(0) as usize;
    let cent = Decimal::new(1, 2);
    let mut shares = Vec::with_capacity(participants);
    for index in 0..participants {
        let extra = if index < cents { cent } else { Decimal::ZERO };
        shares.push(base + extra);
    }
    let total: Decimal = shares.iter().copied().sum();
    if total != pool {
        return Err(MoneyError::Overflow);
    }
    Ok(shares)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn caso_a_pago_completo_dos_trabajadores() {
        let split = split_amount(dec!(100.00), dec!(0.50), 2).unwrap();
        assert_eq!(split.company_share, dec!(50.00));
        assert_eq!(split.workers_pool, dec!(50.00));
        assert_eq!(split.worker_shares, vec![dec!(25.00), dec!(25.00)]);
    }

    #[test]
    fn caso_b_pago_parcial() {
        let split = split_amount(dec!(40.00), dec!(0.50), 2).unwrap();
        assert_eq!(split.company_share, dec!(20.00));
        assert_eq!(split.workers_pool, dec!(20.00));
        assert_eq!(split.worker_shares, vec![dec!(10.00), dec!(10.00)]);
    }

    #[test]
    fn caso_c_tres_trabajadores() {
        let split = split_amount(dec!(120.00), dec!(0.50), 3).unwrap();
        assert_eq!(split.workers_pool, dec!(60.00));
        assert_eq!(split.worker_shares, vec![dec!(20.00), dec!(20.00), dec!(20.00)]);
    }

    #[test]
    fn caso_d_pago_en_bolivares() {
        let usd = to_usd(dec!(59800.00), dec!(2990)).unwrap();
        assert_eq!(usd, dec!(20.00));
        let split = split_amount(usd, dec!(0.50), 2).unwrap();
        assert_eq!(split.company_share, dec!(10.00));
        assert_eq!(split.workers_pool, dec!(10.00));
    }

    #[test]
    fn convierte_usd_a_moneda_local_con_tasa_decimal() {
        assert_eq!(from_usd(dec!(4.00), dec!(2)).unwrap(), dec!(8.00));
        assert_eq!(from_usd(dec!(1.25), dec!(2.124)).unwrap(), dec!(2.66));
    }

    #[test]
    fn reparto_con_residuo_es_exacto() {
        let split = split_amount(dec!(10.00), dec!(0.50), 3).unwrap();
        assert_eq!(split.workers_pool, dec!(5.00));
        let total: Decimal = split.worker_shares.iter().copied().sum();
        assert_eq!(total, split.workers_pool);
        assert_eq!(
            split.worker_shares,
            vec![dec!(1.67), dec!(1.67), dec!(1.66)]
        );
    }

    #[test]
    fn total_empresa_mas_trabajadores_es_exacto() {
        for amount in [dec!(0.01), dec!(0.03), dec!(99.99), dec!(1234.56)] {
            let split = split_amount(amount, dec!(0.50), 7).unwrap();
            assert_eq!(split.company_share + split.workers_pool, amount);
        }
    }

    #[test]
    fn rechaza_tasa_invalida() {
        assert_eq!(to_usd(dec!(10), dec!(0)), Err(MoneyError::InvalidRate));
    }
}
