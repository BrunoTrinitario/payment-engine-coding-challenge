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
        (Deposit | Withdrawal, Some(amount)) => {
            Err(format!("amount must be positive for {:?}: {}", tx_type, amount))
        }
        (Deposit | Withdrawal, None) => Err(format!("missing amount for {:?}", tx_type)),
        (Dispute | Resolve | Chargeback, Some(amount)) => {
            Err(format!("unexpected amount for {:?}: {}", tx_type, amount))
        }
        (Dispute | Resolve | Chargeback, None) => Ok(true),
    }
}