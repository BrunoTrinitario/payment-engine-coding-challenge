use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Output};

use rust_decimal::Decimal;

type Accounts = BTreeMap<u16, (Decimal, Decimal, Decimal, bool)>;

fn run_with_input(name: &str, csv: &str) -> Output {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, csv).unwrap();
    Command::new(env!("CARGO_BIN_EXE_payment-engine-coding-challenge"))
        .arg(&path)
        .output()
        .unwrap()
}

fn parse_accounts(output: &Output) -> Accounts {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout.clone()).unwrap();
    let mut lines = stdout.lines();
    assert_eq!(
        lines.next().unwrap().replace(' ', ""),
        "client,available,held,total,locked"
    );

    lines
        .map(|line| {
            let f: Vec<&str> = line.split(',').map(str::trim).collect();
            (
                f[0].parse().unwrap(),
                (
                    f[1].parse().unwrap(),
                    f[2].parse().unwrap(),
                    f[3].parse().unwrap(),
                    f[4].parse().unwrap(),
                ),
            )
        })
        .collect()
}

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

#[test]
fn spec_example() {
    let output = run_with_input(
        "spec_example.csv",
        "type, client, tx, amount
deposit, 1, 1, 1.0
deposit, 2, 2, 2.0
deposit, 1, 3, 2.0
withdrawal, 1, 4, 1.5
withdrawal, 2, 5, 3.0
",
    );
    let accounts = parse_accounts(&output);
    assert_eq!(accounts[&1], (d("1.5"), d("0"), d("1.5"), false));
    assert_eq!(accounts[&2], (d("2"), d("0"), d("2"), false));
}

#[test]
fn accepts_whitespace_and_four_decimal_precision() {
    let output = run_with_input(
        "whitespace.csv",
        "type,client,tx,amount
deposit,1,1,0.0001
  deposit ,   1 ,  2 ,   1.2345
withdrawal,1,3,0.2346
",
    );
    let accounts = parse_accounts(&output);
    assert_eq!(accounts[&1], (d("1"), d("0"), d("1"), false));
}

#[test]
fn dispute_and_chargeback_flow() {
    let output = run_with_input(
        "chargeback.csv",
        "type, client, tx, amount
deposit, 1, 1, 10.0
deposit, 1, 2, 5.0
dispute, 1, 1,
chargeback, 1, 1,
withdrawal, 1, 3, 1.0
dispute, 1, 99,
",
    );
    let accounts = parse_accounts(&output);
    assert_eq!(accounts[&1], (d("5"), d("0"), d("5"), true));
}

#[test]
fn missing_argument_fails() {
    let output = Command::new(env!("CARGO_BIN_EXE_payment-engine-coding-challenge"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}

#[test]
fn nonexistent_file_fails() {
    let output = Command::new(env!("CARGO_BIN_EXE_payment-engine-coding-challenge"))
        .arg("does_not_exist.csv")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}

#[test]
fn malformed_rows_are_skipped() {
    let output = run_with_input(
        "malformed.csv",
        "type, client, tx, amount
deposit, 1, 1, 10.0
transfer, 1, 2, 5.0
deposit, 70000, 3, 5.0
deposit, 1, 4, abc
withdrawal, 1, 5, 3.0
",
    );
    let accounts = parse_accounts(&output);
    assert_eq!(accounts[&1], (d("7"), d("0"), d("7"), false));
    assert_eq!(accounts.len(), 1);
}
