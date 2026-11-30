use crate::input::{RawRow, TxType};
use crate::validators::validate_transaction;
use std::collections::HashMap;
use crate::models::{Account, StoredTx, TxKind, TxState};


#[derive(Default)]
pub struct Ledger {
    accounts: HashMap<u16, Account>,
    transactions: HashMap<u32, StoredTx>,
}

impl Ledger{

    pub fn process_transaction(&mut self, raw_row: &RawRow) -> Result<(), String> {
        validate_transaction(&raw_row)?;
        match raw_row.tx_type {
            TxType::Deposit => self.deposit(raw_row),
            TxType::Withdrawal => self.withdraw(raw_row),
            TxType::Dispute | TxType::Resolve | TxType::Chargeback => self.handle_dispute(raw_row),
        }
    }

    fn deposit(&mut self, raw_row: &RawRow) -> Result<(), String> {
        let amount = raw_row.amount.ok_or("missing amount for deposit")?;
        let account = self.accounts.entry(raw_row.client_id).or_default();
        account.available += amount;
        self.transactions.insert(raw_row.tx_id, StoredTx {
            client_id: raw_row.client_id,
            kind: TxKind::Deposit,
            amount,
            state: TxState::Normal,
        });
        Ok(())
    }

    fn withdraw(&mut self, raw_row: &RawRow) -> Result<(), String> {
        let amount = raw_row.amount.ok_or("missing amount")?;
        let account = self.accounts.entry(raw_row.client_id).or_default();
        if account.locked {
            return Err(format!("account {} is locked", raw_row.client_id));
        }
        if account.available < amount {
            return Err(format!("insufficient funds for client {}", raw_row.client_id));
        }
        account.available -= amount;
        self.transactions.insert(raw_row.tx_id, StoredTx {
            client_id: raw_row.client_id,
            kind: TxKind::Withdrawal,
            amount,
            state: TxState::Normal,
        });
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
            return Err("account not found".into())
        };

        if account.locked {
            return Err(format!("account {} is locked", raw_row.client_id));
        }

        let amount = tx.amount;
        match(tx.state, raw_row.tx_type) {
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
        let account_list: Vec<(u16, &Account)> = self.accounts.iter().map(|(client_id, account)| (*client_id, account)).collect();
        account_list
    }

}

