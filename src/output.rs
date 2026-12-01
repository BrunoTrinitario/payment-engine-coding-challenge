use std::io::Write;

use crate::models::Account;

pub fn write_accounts<W: Write>(out: W, accounts: &[(u16, &Account)]) -> csv::Result<()> {
    let mut writer = csv::Writer::from_writer(out);

    writer.write_record(["client", "available", "held", "total", "locked"])?;
    for (client_id, account) in accounts {
        let fmt = |d: rust_decimal::Decimal| {
            let d = d.round_dp(4);
            if d.scale() == 0 {
                format!("{d}.0")
            } else {
                d.to_string()
            }
        };
        writer.write_record([
            client_id.to_string(),
            fmt(account.available),
            fmt(account.held),
            fmt(account.total()),
            account.locked.to_string(),
        ])?;
    }

    writer.flush()?;
    Ok(())
}
