use std::io::Write;

use crate::models::Account;

pub fn write_accounts<W: Write>(out: W, accounts: &[(u16, &Account)]) -> csv::Result<()> {
    let mut writer = csv::Writer::from_writer(out);

    writer.write_record(["client", "available", "held", "total", "locked"])?;
    for (client_id, account) in accounts {
        writer.write_record([
            client_id.to_string(),
            account.available.round_dp(4).to_string(),
            account.held.round_dp(4).to_string(),
            account.total().round_dp(4).to_string(),
            account.locked.to_string(),
        ])?;
    }

    writer.flush()?;
    Ok(())
}
