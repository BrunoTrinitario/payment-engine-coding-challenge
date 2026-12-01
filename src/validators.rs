use crate::input::{RawRow, TxType};
use rust_decimal::Decimal;

pub fn validate_transaction(raw_row: &RawRow) -> Result<bool, String> {
    validate_amount(&raw_row.tx_type, &raw_row.amount)?;

    Ok(true)
}

fn validate_amount(tx_type: &TxType, amount: &Option<Decimal>) -> Result<bool, String> {
    use TxType::*;
    match (tx_type, amount) {
        (Deposit | Withdrawal, Some(amount)) if *amount > Decimal::ZERO => Ok(true),
        (Deposit | Withdrawal, Some(amount)) => Err(format!(
            "amount must be positive for {:?}: {}",
            tx_type, amount
        )),
        (Deposit | Withdrawal, None) => Err(format!("missing amount for {:?}", tx_type)),
        (Dispute | Resolve | Chargeback, Some(amount)) => {
            Err(format!("unexpected amount for {:?}: {}", tx_type, amount))
        }
        (Dispute | Resolve | Chargeback, None) => Ok(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    #[test]
    fn smallest_positive_amount_is_valid() {
        assert!(validate_amount(&TxType::Deposit, &Some(d("0.0001"))).is_ok());
        assert!(validate_amount(&TxType::Withdrawal, &Some(d("0.0001"))).is_ok());
    }

    #[test]
    fn zero_and_negative_amounts_are_rejected() {
        assert!(validate_amount(&TxType::Deposit, &Some(d("0"))).is_err());
        assert!(validate_amount(&TxType::Withdrawal, &Some(d("-0.0001"))).is_err());
    }

    #[test]
    fn missing_amount_is_rejected_for_deposit_and_withdrawal() {
        assert!(validate_amount(&TxType::Deposit, &None).is_err());
        assert!(validate_amount(&TxType::Withdrawal, &None).is_err());
    }

    #[test]
    fn dispute_types_require_no_amount() {
        for t in [TxType::Dispute, TxType::Resolve, TxType::Chargeback] {
            assert!(validate_amount(&t, &None).is_ok());
            assert!(validate_amount(&t, &Some(d("1"))).is_err());
        }
    }
}
