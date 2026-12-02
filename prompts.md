# Prompts and results

Log of the prompts used during development, with a short version of each answer and where the result ended up. Steps that don't appear here were done by hand.

## Claude Code (terminal)

### 1. Representing amounts

**Prompt:** Transaction amounts must be numeric values with up to 4 decimal places. What options do we have in Rust to handle that?

**Answer:** there are three options:
- `f64`: ruled out. It works in base 2 and can't represent `0.1` exactly (`0.1 + 0.2 = 0.30000000000000004`). With money, the error accumulates.
- `i64` in ten-thousandths: exact, but parsing and formatting have to be written by hand.
- `rust_decimal::Decimal`: base-10 fixed point, with a 96-bit integer and up to 28 decimal places, in a range of ±7.9 × 10²⁸. Arithmetic is exact and it integrates with serde.

Recommendation: `Decimal` with the `serde-str` feature. Without it, the CSV reader passes amounts through `f64` and large values lose precision.

**Result:** `rust_decimal = { version = "1.43.0", features = ["serde-str"] }` in `Cargo.toml`.

### 2. Native types with 4 decimal places

**Prompt:** And if we knew there would never be more than 4 decimal places, would we lose precision using Rust's native types instead of `Decimal`?

**Answer:** it depends on the type:
- `f64` does lose precision: the problem is how it stores numbers, not how many decimals there are. Comparisons like `available < amount` can fail, errors accumulate, and above about 15 significant digits it's no longer exact.
- An `i64` in ten-thousandths loses nothing: it stores `1.5` as `15000`. It's exact, takes 8 bytes instead of 16 and is faster. The downside is writing the parsing from text (without going through `f64`), the output formatting and the `Deserialize` by hand: about 40 to 60 lines.

**Result:** `Decimal` was kept. The `i64` option remains a possible memory mitigation, and the choice is justified under *Dependencies* in the README.

### 3. Scaffold

**Prompt:** Create a Rust scaffold, adding serde, csv and decimals.

**Answer:**
```sh
cargo init
cargo add serde --features derive
cargo add csv
cargo add rust_decimal --features serde-str
```
Initial structure: `src/main.rs` with `mod input;`, and `src/input.rs` with the CSV reader.

**Result:** `Cargo.toml` and `src/main.rs`.

### 4. Sample CSV

**Prompt:** Generate a generic input data file in CSV format.

**Answer:** I created a CSV with the header `type, client, tx, amount`. It has deposits, withdrawals (one without enough funds), a dispute with its resolve, a chargeback, and spaces around the values to exercise the trim.

**Result:** `tests/transactions/input_transactions1.csv`, later added to `.gitignore`.

### 5. Transaction type enum

**Prompt:** The amount validations repeat the transaction type strings. Create a transaction type enum so we don't repeat code.

**Answer:** serde deserializes the text straight into the enum, so no string comparisons are left. An unknown type like `transfer` also fails when the row is parsed, and every `match` becomes exhaustive: if a variant is added later, any `match` that doesn't handle it stops compiling.
```rust
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum TxType { Deposit, Withdrawal, Dispute, Resolve, Chargeback }
```

**Result:** `src/input.rs` (`TxType`, and `RawRow.tx_type: TxType`).

### 6. Amount validation by type

**Prompt:** Do the validations already cover a positive and present amount depending on the transaction type?

**Answer:** yes. The `match` on `(type, amount)` covers all 5 combinations:

| Type                           | Amount            | Result                         |
|--------------------------------|-------------------|--------------------------------|
| deposit / withdrawal           | `Some(x)`, x > 0  | Ok                             |
| deposit / withdrawal           | `Some(x)`, x <= 0 | Error: amount must be positive |
| deposit / withdrawal           | `None`            | Error: missing amount          |
| dispute / resolve / chargeback | `Some(x)`         | Error: unexpected amount       |
| dispute / resolve / chargeback | `None`            | Ok                             |

**Result:** `validate_amount` in `src/validators.rs`.

### 7. Error handling library

**Prompt:** Vanilla error handling adds a lot of extra code. What library can we use to generalize this?

**Answer:** `anyhow`. With `anyhow::Result`, `?` accepts any error (`io::Error`, `csv::Error`), and `.context()` adds a message such as `failed to open <path>`.
- It's used only in `main.rs`, where errors are just reported.
- The ledger returns `Result<(), String>`, because a rejected transaction is skipped and doesn't stop the program.
- The library-free alternative would be `Box<dyn Error>` with `map_err`: a bit more code, and no chain of causes.

**Result:** `anyhow = "1.0.105"`, used in `run` in `src/main.rs`.

### 8. Disputes on withdrawals

**Prompt:** I'm going to allow disputes on withdrawals. My logic: on dispute, add the withdrawn amount to held; on resolve, just remove it from held; on chargeback, add it to available and lock the account. Did I miss anything, or does it break the system's logic?

**Answer:** the logic is consistent. Six points to keep in mind:
1. Store withdrawals too. A single map, `transactions: HashMap<u32, StoredTx>`, with a `kind: TxKind` field, keeps the lookup to one search.
2. `total` rises during the dispute, because `held` goes up while `available` doesn't go down. It's a pending refund, and it should be documented.
3. The same state machine for both kinds: `Normal → Disputed → Normal | ChargedBack`.
4. Check that the dispute's client matches the transaction's client.
5. The `Ledger` is created once, before the `for` loop, so state isn't lost between rows.
6. The spec only describes disputes on deposits, so this rule has to be justified in the README.

**Result:** `handle_dispute` in `src/ledger.rs`, and *Disputed withdrawals* in the README.

### 9. Reviewing the match cases

**Prompt:** Check that the `match` cases in the ledger's `process_transaction` cover these cases:
1. No account and a deposit: the account is created.
2. No account and a withdrawal: the account is created at 0.
3. No account and anything else: ignored.
4. Existing account and a deposit: deposit it.
5. Existing account and a withdrawal: validate and withdraw.
6. Existing account and dispute logic.

**Answer:** they're all covered by a `match` on the type, with each case delegated to a method:
- 1 and 4: `deposit` uses `entry().or_default()`, which gets the account or creates it at 0.
- 2 and 5: `withdraw` does the same. If the account is new, its balance is 0, so the withdrawal fails for insufficient funds and the account stays created, as the spec asks.
- 3: `handle_dispute` looks up the transaction first. If it doesn't exist, the row is ignored without creating the account, because it uses `get_mut` instead of `entry`.
- 6: `handle_dispute` matches on `(state, action)` and rejects any combination that isn't listed.

**Result:** `process_transaction`, `deposit`, `withdraw` and `handle_dispute` in `src/ledger.rs`.

### 10. Removing the account creation method

**Prompt:** Remove the create account method, and create the account in deposit or withdraw with the default.

**Answer:** `entry(client_id).or_default()` replaces the method. For that, `Account` has to implement `Default`, via `#[derive(Default)]`: `Decimal` starts at 0 and `bool` at `false`. A manual `Default` isn't worth it: an accidental `locked: true` would lock every account.

**Result:** `#[derive(Debug, Default)] pub struct Account` in `src/models.rs`.

### 11. Output to stdout

**Prompt:** Generate an `output.rs` to write the output to stdout.

**Answer:** `write_accounts<W: Write>` takes any destination: stdout in production, or a buffer in tests. It writes the header and one row per account, with amounts rounded to 4 decimal places. The terminal handles `> accounts.csv`, so the program never sees that file. Diagnostic messages go through `eprintln!` to stderr, so they don't break the CSV.

**Result:** `src/output.rs`, called from `main.rs` with `output::write_accounts(io::stdout().lock(), ...)`.

### 12. Demo CSV and ignoring the rest

**Prompt:** Create a `demo_input_transaction.csv` so I can create a `demo_output_transaction.csv`. Add the rest of the CSVs in `tests/transactions` to `.gitignore`.

**Answer:** I created the demo input and added negation rules to `.gitignore`:
```
/tests/transactions/*.csv
!/tests/transactions/demo_input_transaction.csv
!/tests/transactions/demo_output_transaction.csv
```
Watch out when generating the output on Windows: PowerShell 5.1's `>` writes UTF-16.

**Result:** `tests/transactions/demo_input_transaction.csv` and `.gitignore`.

### 13. Expanding the demo

**Prompt:** Add 100+ lines to the demo input.

**Answer:** the demo now has 126 transactions across 27 clients. It covers every scenario:
- exact-balance withdrawals and withdrawals without enough funds;
- disputes, resolves and chargebacks on deposits and on withdrawals;
- re-disputes;
- operations on locked accounts;
- negative balances;
- disputes on another client's or a nonexistent transaction;
- amounts with 4 decimal places, and extra spaces.

**Result:** `tests/transactions/demo_input_transaction.csv`.

### 14. Edge case tests

**Prompt:** I'd like you to propose and add edge case and boundary tests for the ledger and the validations.

**Answer:** unit tests at the end of each module (`#[cfg(test)]`), focused on the boundaries:
- `ledger.rs`:
  - withdrawing the exact balance, and one ten-thousandth over;
  - a zero deposit;
  - every dispute transition, for deposits and for withdrawals;
  - negative balance;
  - locked account;
  - invalid transitions;
  - another client's or a nonexistent transaction.
- `validators.rs`:
  - `0.0001` as the smallest valid amount;
  - 0 and negative amounts rejected;
  - missing amounts;
  - disputes with an amount.

"Normal" amounts don't need testing: if `0.0001` is valid and `0` isn't, every value in between is covered.

**Result:** 11 tests in `src/ledger.rs` and 4 in `src/validators.rs`.

### 15. End-to-end tests

**Prompt:** Let's create an `e2e.rs` that covers loading a CSV and checking the output.

**Answer:** integration tests go in `tests/*.rs`. Each test writes a temporary CSV, runs the compiled binary (`env!("CARGO_BIN_EXE_...")`) and parses the output. The comparison is numeric, so `1.5` equals `1.5000`, and it doesn't depend on row order, since the spec says order doesn't matter.

**Result:** `tests/e2e.rs`, with 6 tests:
- `spec_example`;
- `accepts_whitespace_and_four_decimal_precision`;
- `dispute_and_chargeback_flow`;
- `missing_argument_fails`;
- `nonexistent_file_fails`;
- `malformed_rows_are_skipped`.

### 16. Checking that the input file exists

**Prompt:** Validate that the input file exists.

**Answer:** `File::open(path).with_context(...)?` already stops if the file doesn't exist. That's better than checking `path.exists()` first: it also covers a file without read permission or a directory, and the file can't change between the check and the open.
- Empty file: I added a check, because otherwise the program ends successfully and prints only the header.
- The output file: the terminal creates it with `>` before the program starts. What the program guarantees is an empty stdout and an exit code ≠ 0.

**Result:** `run` in `src/main.rs`, and the `nonexistent_file_fails` test.

### 17. A CSV in a different format

**Prompt:** What happens if we use another CSV without the expected format?

**Answer:** I tried several cases. Columns in a different order work, because serde finds them by name, and a single invalid row is skipped. But a file with another separator, no header or different columns makes every row get skipped: the program exits with code 0 and the output is just the header. The fix is to validate the header columns in `input.rs` before reading any row.

**Result:** left as a known limitation, under *Known limitations* in the README.

### 18. Draft README

**Prompt:** From the notes, what we've discussed, the spec and the code, generate a draft README, removing mentions of real banks.

**Answer:** I put together the README with these sections:
- *Usage*, *Output* and *Project structure*;
- *Design*: streaming, exact arithmetic and the state machine;
- *Assumptions*: input, accounts and disputes;
- *Error handling* and *Testing*.

Mentions of specific banks became "common practice in Argentine retail banking and payment apps".

**Result:** `README_temp.md`, later moved to `README.md`.

### 19. Integers without .0

**Prompt:** In the spec's expected output, integer results are written with `.0`. Is there a native way in `Decimal` to do that?

**Answer:** there's no native function that adds `.0` only to integers. `Decimal` keeps the value's scale: `2` prints as `2` and `2.0` as `2.0`. The closest option is `format!("{:.4}", d)`, which always prints 4 decimal places (`60.0000`). The spec says the formatting of round values doesn't matter.

**Result:** see the next prompt.

### 20. The formatting function

**Prompt:** Write the function.

**Answer:** a closure in `output.rs` that rounds to 4 decimal places and adds `.0` when the scale ends up at 0:
```rust
let fmt = |d: rust_decimal::Decimal| {
    let d = d.round_dp(4);
    if d.scale() == 0 { format!("{d}.0") } else { d.to_string() }
};
```

**Result:** `src/output.rs`. The output matches the spec's example: `1,1.5,0.0,1.5,false`.

### 21. Notes against the draft README

**Prompt:** Let's double-check whether what's in my notes is reflected in the draft README.

**Answer:** almost everything was covered. Four ideas from the notes were missing, and there was a contradiction:
1. A negative balance as a fraud signal, not just as money lost.
2. The real risk of a duplicate `tx_id`: it overwrites the original transaction, so a later dispute would use the wrong amount.
3. Logging skipped rows to a separate file so they can be reviewed.
4. The link between a locked account and a negative balance.
5. A contradiction: the README said open issues on a locked account were resolved "one at a time", but the engine rejects them and they're left for manual review.

**Result:** *Assumptions* and *Error handling* in the README.

### 22. Note on dependencies

**Prompt:** Add a note to dependencies: `rust_decimal` and `anyhow` could be avoided in the final solution, but that means rewriting code to keep decimals exact and to propagate errors. We decided to use them to avoid reinventing the wheel and adding noise to the code.

**Answer:** I added the note below the dependency list.

**Result:** README, *Dependencies*:
> Note: `rust_decimal` and `anyhow` could be avoided, but that would mean writing our own code to keep decimal arithmetic exact and to propagate errors. They were kept to avoid reinventing the wheel and adding noise to the code.

### 23. Maximum memory

**Prompt:** Calculate the worst-case memory usage for storing every possible client and transaction.

**Answer:**
- Accounts: the id is a `u16`, so there are at most 65,536.
  - `Account` takes 36 B: `available` (16) + `held` (16) + `locked` (1) + 3 of padding.
  - Each map entry adds the `u16` key, for 40 B + 1 control byte = 41 B.
  - The map fills up to 7/8, so it needs 131,072 slots: 131,072 × 41 B ≈ 5.4 MB.
- Transactions: each one takes 24 B (4 for the `u32` key + 20 for `StoredTx`). With the map's overhead, up to ~55 B.
  - With every possible id: 2³² × 55 B ≈ 236 GB.
  - Accounts are bounded; the history isn't.

**Result:** see the next prompt.

### 24. Efficiency section

**Prompt:** Let's add efficiency to the README:
1. The maximum memory that can be allocated to accounts is about 5.4 MB (show the calculation, simply).
2. The problem is the stored transactions: each one takes up to 55 bytes, so if every id were used we'd keep up to 235 GB in memory. Strategies to reduce it: a cleanup process that moves charged-back transactions to a persistent database and removes them from memory; a time window for disputes, discarding old transactions or those that have been in the system for X time; and keeping the history in storage with specialized indexes, read and written asynchronously, without losing performance or memory.

**Answer:** I added the section with the step-by-step account calculation and the history's worst case. I corrected the figure to ~236 GB, since 2³² × 55 B = 236,223,201,280 B. The mitigations:
- clean up charged-back transactions by moving them to a persistent database;
- a time window for disputes;
- the history in persistent storage, with indexes by id and asynchronous access.

I also added a paragraph on streaming and one on processing time: at most two lookups per row, so time grows linearly.

**Result:** README, *Efficiency*.

### 25. Pros and cons of the scalability strategy

**Prompt:** Within the scalability strategy, briefly mention the pros and cons of:
- Asynchronous reading (e.g. with `tokio`): one task per connection, which parses the rows.
- Partitioning the ledger by client: each transaction is sent over a channel to worker `client_id % N`. Each worker owns its own `Ledger` and processes it on a single thread, so no locks are needed.
- Why it works: the order that matters is each client's, and a dispute always lands on the same worker as its transaction.
- Bounded channels, so a very fast connection can't fill memory.
- The simple alternative would be a single `Ledger` behind a `Mutex`.

**Answer:**

| Strategy                        | Pros                                                | Cons                                                                                                                                                   |
|---------------------------------|-----------------------------------------------------|--------------------------------------------------------------------------------------------------------------------------------------------------------|
| Asynchronous reading (`tokio`)  | Thousands of connections on a few threads           | Adds a runtime and complexity                                                                                                                          |
| Partitioning by `client_id % N` | No locks; keeps per-client order; scales with cores | A high-volume client overloads its worker; no order across several connections of the same client; `tx_id` uniqueness isn't checked across partitions |
| Bounded channels                | Bounded memory and backpressure                     | A slow worker slows down the connections feeding it                                                                                                    |
| A single `Mutex<Ledger>`        | The simplest option                                 | Contention with thousands of connections; order depends on who takes the lock first                                                                    |

For a high-volume client: use more partitions than workers and reassign them by load. The `Mutex` is ruled out.

**Result:** the trade-offs are reflected in *Scalability and concurrency* in the README.

### 26. Combining with the design from my previous job

**Prompt:** Together with what we have for the system's scalability, let's add how we solved it at my job \*\*\*\*\* *(+ pasted the comparison with the \*\*\*\*\*\* design)*. I'd like to take it into account for the solution.

**Answer:** they can be combined, because in this engine no operation crosses clients. A per-client order is enough, instead of a global order with a single consumer:
1. A per-client sequence, assigned at the origin: `(client_id, seq)`.
2. A persistent queue partitioned by `client_id`, with one worker per partition and more partitions than workers.
3. A `last_seq` cursor per client, saved in the same transaction as the balance.
4. Deduplication by sequence: delivery is at-least-once. The `tx_id` can't be used for this, because disputes reuse it.
5. Gaps wait in a persistent table, never skipped: if they aren't filled, an alert is raised.

The advantage over a global order is that it scales horizontally, and a gap blocks a single client instead of the whole stream.

**Result:** README, *Scalability and concurrency*, with a note about the previous experience on a web3 financial system.

## Browser

### 1. State diagram

**Prompt:** I'd like you to draw a state diagram of the transactions.

**Answer:**
```
Normal --dispute--> Disputed --chargeback--> ChargedBack (final)
   ^                   |
   +----- resolve -----+
```
- `resolve` and `chargeback` only apply to a transaction in `Disputed`. The spec says so: if "the tx isn't under dispute", they're ignored.
- Any other combination is rejected, for example a dispute on a transaction already under dispute.

Five decisions were left open:
- whether withdrawals can be disputed;
- whether `available` can go negative;
- which operations a locked account accepts;
- whether a resolved transaction can be disputed again;
- what happens if the dispute's client doesn't match the transaction's client.

**Result:** the diagram is in *Design* in the README, and the decisions in *Assumptions*.
