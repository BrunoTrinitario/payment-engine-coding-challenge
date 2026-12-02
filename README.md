# Payment Engine

A toy payments engine that reads a CSV of transactions, applies deposits, withdrawals,
disputes, resolves and chargebacks to client accounts, and writes the final state of
every account as CSV to stdout.

## Usage

```sh
cargo run -- transactions.csv > accounts.csv
```

Diagnostics (skipped rows, rejected transactions) are written to stderr, so they never
mix with the CSV output.

```sh
cargo test
```

## Output

```
client,available,held,total,locked
1,1.5,0.0,1.5,false
2,2.0,0.0,2.0,false
```

- One row per client that appears in the input, with `total = available + held`.
- Amounts are rounded to 4 decimal places. Trailing zeros may vary (`0.0`, `0.00`,
  `0.0000`); they represent the same value.
- Row order is not guaranteed, since the spec states it doesn't matter.

## Project structure

| Module          | Responsibility                                                       |
|-----------------|----------------------------------------------------------------------|
| `main.rs`       | CLI parsing, wiring, error reporting and exit codes                  |
| `input.rs`      | Streaming CSV reader, deserializes rows into `RawRow`                |
| `validators.rs` | Row-level validation (amount presence and sign)                      |
| `ledger.rs`     | Business logic: accounts, stored transactions, dispute state machine |
| `models.rs`     | `Account`, `StoredTx`, `TxKind`, `TxState`                           |
| `output.rs`     | Writes accounts as CSV to any `Write` (stdout in production)         |

## Design

- **Streaming:** rows are read and processed one at a time; the input file is never
  loaded into memory.
- **Exact arithmetic:** amounts use `rust_decimal::Decimal` instead of floats, so
  `0.1 + 0.2 == 0.3` and balances never drift.
- **Type system:** the transaction type is deserialized straight into the `TxType` enum,
  so unknown types are rejected at parse time and every `match` must handle all
  variants. Disputes are modeled as a state machine on `TxState`:

  ```
  Normal --dispute--> Disputed --chargeback--> ChargedBack (final)
     ^                   |
     +----- resolve -----+
  ```

  Any other (state, action) combination is rejected.

## Dependencies

- **`serde`** and **`csv`**: the de facto standard in Rust today for serialization and
  CSV handling, and the libraries suggested by the challenge statement.
- **`rust_decimal`**: exact base-10 arithmetic for money. Floats can't represent values
  like `0.1` exactly and would accumulate rounding errors across transactions. It's used
  with the `serde-str` feature so amounts are parsed straight from the CSV text; without
  it, the CSV reader turns them into `f64` first and large amounts lose precision.
- **`anyhow`**: error propagation with context (e.g. `failed to open <file>`) in `main`,
  where errors only need to be reported, not handled case by case. A vanilla alternative
  would be `Box<dyn Error>` with `map_err`, at the cost of losing the error chain: the
  original cause gets flattened into the message text.

**Note:** `rust_decimal` and `anyhow` could be avoided, but that would mean writing our
own code to keep decimal arithmetic exact and to propagate errors. They were kept to
avoid reinventing the wheel and adding noise to the code.

## Assumptions

**Input**
- Only `amount` is validated beyond what the spec guarantees: deposits and withdrawals
  must have a strictly positive amount; disputes, resolves and chargebacks must not
  have one.
- Transaction IDs are assumed globally unique (as stated in the spec), so duplicates
  are not checked. If one did arrive, it would be applied again and overwrite the
  stored original, so a later dispute would use the wrong amount. Rejecting it would
  take a single lookup in the transactions map.

**Accounts**
- An account is created on its first deposit or withdrawal. A withdrawal on a new
  account creates it with a zero balance and then fails for insufficient funds.
- A locked account is frozen: it rejects deposits, withdrawals and any dispute
  operation, including resolving disputes opened before the lock. The spec only says
  the account must be "immediately frozen", so this follows its most literal reading.
  Balances, including any funds in `held`, stay as they are until the account is
  reviewed manually, as is common practice in Argentine retail banking and payment
  apps once a problem locks an account.

**Disputes**
- A dispute is ignored if the transaction doesn't exist, belongs to another client, or
  is not in a valid state for that action (e.g. resolve without a prior dispute,
  or a second dispute on the same transaction).
- A resolved transaction returns to `Normal` and can be disputed again. This is
  intentional: a real banking system would mark the case as resolved and review a new
  dispute to tell whether it's the same claim or a different one, even though the
  initial dispute usually closes every open question. Since the engine can't tell the
  two apart, it doesn't block the new dispute.
  - **Note (possible improvement):** a new `Resolved` state could mark a transaction
    that was disputed and resolved, keeping that history and rejecting any new
    dispute on it, as a final state like `ChargedBack`. It's a small change: resolve
    would move the transaction to `Resolved` instead of `Normal`, and the state
    machine already rejects any action that isn't listed.
- **Disputed deposits** follow the spec: `available` → `held` on dispute, back on
  resolve, removed from `held` and account locked on chargeback.
- **Disputed withdrawals** are also supported, since reversing a withdrawal made by a
  third party is a realistic fraud case. The money already left the account, so:
  - dispute: the amount goes to `held` as a pending refund the client can't use yet
    (`total` increases temporarily);
  - resolve: the withdrawal was legitimate, the pending refund is dropped;
  - chargeback: the withdrawal is reversed, the amount moves to `available` and the
    account is locked.
- **Negative balances are allowed.** Disputing a deposit whose funds were already
  withdrawn (deposit → withdraw → dispute → chargeback) leaves `available` and `total`
  negative. This reflects money already lost by the platform instead of hiding it, and
  works as a clear fraud signal. Since the chargeback locks the account, the debt
  stays visible until it is settled through a manual review.

## Error handling

| Situation                                     | Behavior                                  |
|-----------------------------------------------|-------------------------------------------|
| Missing argument, missing or empty input file | Error on stderr, exit code ≠ 0, no output |
| Malformed row (unknown type, bad number...)   | Logged to stderr and skipped              |
| Rejected transaction (insufficient funds...)  | Logged to stderr and skipped              |
| Failure writing the output                    | Error on stderr, exit code ≠ 0            |

One bad row never aborts the whole file: with large inputs, failing at row N would
discard all the work for every client. Skipped rows are only logged to stderr; writing
them to a separate file would let the team review them later. There is no `unsafe` code.

## Efficiency

**Streaming.** Rows are read and processed one at a time (see Design), so memory
doesn't depend on the input size, only on the state kept below.

**Processing time.** Each row does at most two `HashMap` lookups, so time grows
linearly with the number of rows. Everything runs on a single thread, which is enough
for reading a file, since the bottleneck is usually disk and CSV parsing.

**Accounts.** Client IDs are `u16`, so there can be at most 65,536 accounts, no matter
how large the input is:

- `Account` = `available` (16 B) + `held` (16 B) + `locked` (1 B) + 3 B padding = 36 B
- each map entry also stores the `u16` key (40 B with padding) plus 1 control byte = 41 B
- the map keeps at most 7/8 of its slots full, so 65,536 accounts need 131,072 slots

131,072 × 41 B ≈ **5.4 MB** at most.

**Stored transactions.** This is where memory grows. Every applied deposit and
withdrawal is kept, since any of them can be disputed later, and each one takes up to
~55 B in the map (`u32` key + 20 B `StoredTx` + map overhead). Transaction IDs are
`u32`, so an input using all of them would keep 2³² × 55 B ≈ **236 GB** in memory.
Ways to reduce it:

- a cleanup process that moves charged-back transactions (a final state) to a
  persistent database and removes them from memory;
- a time window for disputes, discarding transactions that have been in the system
  longer than X, since they can no longer be disputed;
- keeping the history in persistent storage instead of memory, with specialized
  indexes by transaction ID, read and written asynchronously so lookups don't slow
  down processing.

## Scalability and concurrency

Today the engine runs on a single thread and reads one file. `read_records` is
generic over `Read`, so it already accepts a `TcpStream` for a single connection.
For thousands of concurrent streams, the proposed design relies on one fact: **no
operation crosses clients** (a dispute must match the client of its transaction), so
only the order of each client's transactions matters, not a global order.

1. **Sequence assigned at the origin, per client.** Each transaction carries
   `(client_id, seq)`, consecutive within that client. A number assigned on receipt
   can't rebuild the real order, and a single global counter would become a
   bottleneck.
2. **Queue partitioned by `client_id`.** Connections are read asynchronously (one task
   per connection) and only write to a persistent queue (Kafka-style), keyed by
   `client_id`, through bounded channels so a fast connection can't fill memory. Each
   partition is consumed by exactly one worker that owns its own `Ledger`, so there
   are no locks. There are more partitions than workers (sized to the cores
   available), so a high-volume client can be balanced by reassigning partitions.
3. **Per-client cursor stored with the account.** `Account` keeps `last_seq`, saved in
   the same transaction as the balance. After a restart each client resumes from its
   own cursor, never from the broker's offset.
4. **Deduplication by sequence.** Delivery is at-least-once, so a row with
   `seq <= last_seq` is dropped and a retried deposit is never credited twice. The
   `tx_id` can't be used for this, since disputes, resolves and chargebacks reuse the
   `tx_id` of the original transaction.
5. **Gaps wait, they are never skipped.** A row with `seq > last_seq + 1` is stored in
   a persistent pending table (not in memory) and applied once the gap is filled. If
   it isn't, that client stays blocked and an alert is raised; it never moves forward
   silently.

The trade-off is giving up a global order across clients, which this engine doesn't
need. In return it scales horizontally, and a missing message blocks only one client
instead of the whole stream.

The challenge CSV has no sequence number, so this is a proposed design, not
implemented. It would mean adding `seq` to `RawRow`, `last_seq` to `Account`, and a
duplicate/gap check in `process_transaction` before dispatching.

**Note:** at a previous job I took part in a similar design decision for a web3
financial system, and used it as a reference for this design.

## Known limitations

- **Decimal overflow:** `Decimal` additions and subtractions panic if a result exceeds
  about 7.9 × 10²⁸. A single amount that large is rejected as a malformed row, but
  accumulating several of them aborts the run (exit code 101) without writing any
  accounts. This is the only panic point outside the tests; it could be avoided with
  `checked_add`/`checked_sub`, rejecting the transaction instead.
- **Input in a different format:** the input is assumed to have the expected columns,
  in any order. A CSV with another separator, no header row or different column names
  is not rejected as a whole: every row is skipped as malformed and the program exits
  successfully, printing only the output header. Handling this would be a small change
  in `input.rs`, validating the header columns before reading any rows.

## Testing

- **Unit tests** (`ledger.rs`, `validators.rs`): boundary amounts (`0.0001`, exact
  balance, one unit over), every dispute transition for deposits and withdrawals,
  invalid transitions, foreign/unknown transactions, locked accounts and negative
  balances.
- **End-to-end tests** (`tests/e2e.rs`): run the compiled binary like the grader would,
  covering the spec example, whitespace and 4-decimal precision, a full chargeback
  flow, malformed rows and CLI errors. Output is compared numerically and ignoring row
  order, as the spec allows.
- **Sample data:** `tests/transactions/demo_input_transaction.csv` (126 transactions
  covering every scenario) and `demo_output_transaction.csv`, the program's output for
  it, reviewed by hand as a reference. It is not checked by an automated test.

## AI assistance

[`prompts.md`](prompts.md) lists the prompts used with an AI assistant to build the
system. Everything not covered by a prompt was done by hand.

