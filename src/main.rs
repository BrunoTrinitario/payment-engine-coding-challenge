mod input;
mod processor;
use std::{
    env,
    ffi::OsString,
    fs::File,
    io,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::Context;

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
    let file = File::open(path)
        .with_context(|| format!("failed to open {}", path.display()))?;

    for record in input::read_records(file) {
        let record = record.context("failed to parse CSV record")?;
        processor::process_transaction(&record)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("failed to process transaction {}", record.tx_id))?;
    }

    Ok(())
}
