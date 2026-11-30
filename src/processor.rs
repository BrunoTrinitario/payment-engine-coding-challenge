use crate::input::{RawRow, txType};
use rust_decimal::Decimal;

fn validate_transaction(rawRow: &RawRow) -> Result<(bool), String> {
    validate_amount(&rawRow.tx_type, &rawRow.amount)?;

     Ok((true))
}

fn validate_amount(tx_type: &txType, amount: &Option<Decimal>) -> Result<bool, String> {
    use txType::*;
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

pub fn process_transaction(rawRow: &RawRow) -> Result<(), String> {
    validate_transaction(rawRow)?;


    Ok(())
}