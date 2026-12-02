use rust_decimal::Decimal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TxKind {
    Deposit,
    Withdrawal,
}

#[derive(Debug, Default)]
pub struct Account {
    pub available: Decimal,
    pub held: Decimal,
    pub locked: bool,
}
impl Account {
    pub fn total(&self) -> Decimal {
        self.available + self.held
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TxState {
    Normal,
    Disputed,
    ChargedBack,
}

#[derive(Debug)]
pub struct StoredTx {
    pub client_id: u16,
    pub kind: TxKind,
    pub amount: Decimal,
    pub state: TxState,
}
