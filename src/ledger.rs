use crate::input::{RawRow, TxType};
use crate::models::{Account, StoredTx, TxKind, TxState};
use crate::validators::validate_transaction;
use std::collections::HashMap;

#[derive(Default)]
pub struct Ledger {
    accounts: HashMap<u16, Account>,
    transactions: HashMap<u32, StoredTx>,
}

impl Ledger {
    pub fn process_transaction(&mut self, raw_row: &RawRow) -> Result<(), String> {
        validate_transaction(raw_row)?;
        match raw_row.tx_type {
            TxType::Deposit => self.deposit(raw_row),
            TxType::Withdrawal => self.withdraw(raw_row),
            TxType::Dispute | TxType::Resolve | TxType::Chargeback => self.handle_dispute(raw_row),
        }
    }

    fn deposit(&mut self, raw_row: &RawRow) -> Result<(), String> {
        let amount = raw_row.amount.expect("validated by validate_transaction");
        let account = self.accounts.entry(raw_row.client_id).or_default();
        if account.locked {
            return Err(format!("account {} is locked", raw_row.client_id));
        }
        account.available += amount;
        self.transactions.insert(
            raw_row.tx_id,
            StoredTx {
                client_id: raw_row.client_id,
                kind: TxKind::Deposit,
                amount,
                state: TxState::Normal,
            },
        );
        Ok(())
    }

    fn withdraw(&mut self, raw_row: &RawRow) -> Result<(), String> {
        let amount = raw_row.amount.expect("validated by validate_transaction");
        let account = self.accounts.entry(raw_row.client_id).or_default();
        if account.locked {
            return Err(format!("account {} is locked", raw_row.client_id));
        }
        if account.available < amount {
            return Err(format!(
                "insufficient funds for client {}",
                raw_row.client_id
            ));
        }
        account.available -= amount;
        self.transactions.insert(
            raw_row.tx_id,
            StoredTx {
                client_id: raw_row.client_id,
                kind: TxKind::Withdrawal,
                amount,
                state: TxState::Normal,
            },
        );
        Ok(())
    }

    fn handle_dispute(&mut self, raw_row: &RawRow) -> Result<(), String> {
        let Some(tx) = self.transactions.get_mut(&raw_row.tx_id) else {
            return Err("transaction not found".into());
        };

        if tx.client_id != raw_row.client_id {
            return Err("transaction client ID does not match dispute client ID".into());
        };

        let Some(account) = self.accounts.get_mut(&raw_row.client_id) else {
            return Err("account not found".into());
        };

        if account.locked {
            return Err(format!("account {} is locked", raw_row.client_id));
        }

        let amount = tx.amount;
        match (tx.state, raw_row.tx_type) {
            (TxState::Normal, TxType::Dispute) => {
                if tx.kind == TxKind::Deposit {
                    account.available -= amount;
                }
                account.held += amount;
                tx.state = TxState::Disputed;
            }
            (TxState::Disputed, TxType::Resolve) => {
                account.held -= amount;
                if tx.kind == TxKind::Deposit {
                    account.available += amount;
                }
                tx.state = TxState::Normal;
            }
            (TxState::Disputed, TxType::Chargeback) => {
                account.held -= amount;
                if tx.kind == TxKind::Withdrawal {
                    account.available += amount;
                }
                account.locked = true;
                tx.state = TxState::ChargedBack;
            }
            _ => {
                return Err("invalid dispute operation".into());
            }
        }
        Ok(())
    }

    pub fn get_account_list(&self) -> Vec<(u16, &Account)> {
        let account_list: Vec<(u16, &Account)> = self
            .accounts
            .iter()
            .map(|(client_id, account)| (*client_id, account))
            .collect();
        account_list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    fn tx(
        ledger: &mut Ledger,
        tx_type: TxType,
        client_id: u16,
        tx_id: u32,
        amount: Option<&str>,
    ) -> Result<(), String> {
        ledger.process_transaction(&RawRow {
            tx_type,
            client_id,
            tx_id,
            amount: amount.map(d),
        })
    }

    fn account(ledger: &Ledger, client_id: u16) -> &Account {
        &ledger.accounts[&client_id]
    }

    #[test]
    fn withdraw_exact_balance_leaves_zero() {
        let mut l = Ledger::default();
        tx(&mut l, TxType::Deposit, 1, 1, Some("1.5")).unwrap();
        tx(&mut l, TxType::Withdrawal, 1, 2, Some("1.5")).unwrap();
        assert_eq!(account(&l, 1).available, Decimal::ZERO);
    }

    #[test]
    fn withdraw_one_unit_over_balance_fails() {
        let mut l = Ledger::default();
        tx(&mut l, TxType::Deposit, 1, 1, Some("1.5")).unwrap();
        assert!(tx(&mut l, TxType::Withdrawal, 1, 2, Some("1.5001")).is_err());
        assert_eq!(account(&l, 1).available, d("1.5"));
    }

    #[test]
    fn zero_amount_deposit_is_rejected() {
        let mut l = Ledger::default();
        assert!(tx(&mut l, TxType::Deposit, 1, 1, Some("0")).is_err());
    }

    #[test]
    fn dispute_then_resolve_restores_funds() {
        let mut l = Ledger::default();
        tx(&mut l, TxType::Deposit, 1, 1, Some("10")).unwrap();
        tx(&mut l, TxType::Dispute, 1, 1, None).unwrap();
        assert_eq!(account(&l, 1).available, Decimal::ZERO);
        assert_eq!(account(&l, 1).held, d("10"));

        tx(&mut l, TxType::Resolve, 1, 1, None).unwrap();
        assert_eq!(account(&l, 1).available, d("10"));
        assert_eq!(account(&l, 1).held, Decimal::ZERO);
    }

    #[test]
    fn chargeback_on_deposit_removes_funds_and_locks() {
        let mut l = Ledger::default();
        tx(&mut l, TxType::Deposit, 1, 1, Some("10")).unwrap();
        tx(&mut l, TxType::Dispute, 1, 1, None).unwrap();
        tx(&mut l, TxType::Chargeback, 1, 1, None).unwrap();
        let acc = account(&l, 1);
        assert_eq!(acc.total(), Decimal::ZERO);
        assert!(acc.locked);
    }

    #[test]
    fn chargeback_on_withdrawal_returns_funds_and_locks() {
        let mut l = Ledger::default();
        tx(&mut l, TxType::Deposit, 1, 1, Some("10")).unwrap();
        tx(&mut l, TxType::Withdrawal, 1, 2, Some("4")).unwrap();
        tx(&mut l, TxType::Dispute, 1, 2, None).unwrap();
        tx(&mut l, TxType::Chargeback, 1, 2, None).unwrap();
        let acc = account(&l, 1);
        assert_eq!(acc.available, d("10"));
        assert_eq!(acc.held, Decimal::ZERO);
        assert!(acc.locked);
    }

    #[test]
    fn resolve_on_withdrawal_restores_previous_balance() {
        let mut l = Ledger::default();
        tx(&mut l, TxType::Deposit, 1, 1, Some("100")).unwrap();
        tx(&mut l, TxType::Withdrawal, 1, 2, Some("40")).unwrap();
        tx(&mut l, TxType::Dispute, 1, 2, None).unwrap();
        assert_eq!(account(&l, 1).held, d("40"));
        assert_eq!(account(&l, 1).total(), d("100"));

        tx(&mut l, TxType::Resolve, 1, 2, None).unwrap();
        let acc = account(&l, 1);
        assert_eq!(acc.available, d("60"));
        assert_eq!(acc.held, Decimal::ZERO);
        assert!(!acc.locked);
    }

    #[test]
    fn dispute_after_funds_withdrawn_goes_negative() {
        let mut l = Ledger::default();
        tx(&mut l, TxType::Deposit, 1, 1, Some("10")).unwrap();
        tx(&mut l, TxType::Withdrawal, 1, 2, Some("10")).unwrap();
        tx(&mut l, TxType::Dispute, 1, 1, None).unwrap();
        assert_eq!(account(&l, 1).available, d("-10"));
        assert_eq!(account(&l, 1).held, d("10"));
    }

    #[test]
    fn locked_account_rejects_withdrawal_and_deposit() {
        let mut l = Ledger::default();
        tx(&mut l, TxType::Deposit, 1, 1, Some("10")).unwrap();
        tx(&mut l, TxType::Deposit, 1, 2, Some("5")).unwrap();
        tx(&mut l, TxType::Dispute, 1, 1, None).unwrap();
        tx(&mut l, TxType::Chargeback, 1, 1, None).unwrap();
        assert!(tx(&mut l, TxType::Withdrawal, 1, 3, Some("1")).is_err());
        assert!(tx(&mut l, TxType::Deposit, 1, 4, Some("1")).is_err());
        assert_eq!(account(&l, 1).available, d("5"));
    }

    #[test]
    fn invalid_state_transitions_are_rejected() {
        let mut l = Ledger::default();
        tx(&mut l, TxType::Deposit, 1, 1, Some("10")).unwrap();
        assert!(tx(&mut l, TxType::Resolve, 1, 1, None).is_err());
        assert!(tx(&mut l, TxType::Chargeback, 1, 1, None).is_err());

        tx(&mut l, TxType::Dispute, 1, 1, None).unwrap();
        assert!(tx(&mut l, TxType::Dispute, 1, 1, None).is_err());
        assert_eq!(account(&l, 1).held, d("10"));
    }

    #[test]
    fn dispute_unknown_or_foreign_tx_is_rejected() {
        let mut l = Ledger::default();
        tx(&mut l, TxType::Deposit, 1, 1, Some("10")).unwrap();
        tx(&mut l, TxType::Deposit, 2, 2, Some("5")).unwrap();
        assert!(tx(&mut l, TxType::Dispute, 1, 99, None).is_err());
        assert!(tx(&mut l, TxType::Dispute, 2, 1, None).is_err());
        assert_eq!(account(&l, 1).held, Decimal::ZERO);
        assert_eq!(account(&l, 2).held, Decimal::ZERO);
    }
}
