mod input;
mod ledger;
mod models;
mod output;
mod validators;
use crate::ledger::Ledger;
use anyhow::Context;
use std::{
    env,
    ffi::OsString,
    fs::File,
    io,
    path::{Path, PathBuf},
    process::ExitCode,
};

const USAGE: &str = "usage: cargo run -- <transactions.csv> > <accounts.csv>";

fn main() -> ExitCode {
    let path = match parse_args(env::args_os()) {
        Ok(path) => path,
        Err(msg) => {
            eprintln!("error: {msg}\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    match run(&path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}

fn parse_args(mut args: impl Iterator<Item = OsString>) -> Result<PathBuf, String> {
    let _program = args.next();
    let path = args.next().ok_or("missing input file")?;

    if args.next().is_some() {
        return Err("expected exactly one argument".into());
    }

    Ok(PathBuf::from(path))
}

fn run(path: &Path) -> anyhow::Result<()> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    if file.metadata()?.len() == 0 {
        return Err(anyhow::anyhow!("input file {} is empty", path.display()));
    }

    let mut ledger = Ledger::default();
    for record in input::read_records(file) {
        let record = match record {
            Ok(record) => record,
            Err(e) => {
                eprintln!("skipping malformed row: {e}");
                continue;
            }
        };
        if let Err(e) = ledger.process_transaction(&record) {
            eprintln!("skipping transaction {}: {e}", record.tx_id);
        }
    }

    output::write_accounts(io::stdout().lock(), &ledger.get_account_list())
        .context("failed to write accounts")
}
