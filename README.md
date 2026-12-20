# Drydock

Drydock rehearses a Soroban contract upgrade against the live state of every contract that will run it. It blocks the upgrade if any of them would fail, return a different value, drop a required authorization or write different storage. On chain, a fleet manager contract publishes the new code only after a separate checker key has approved that exact rehearsal report.

It is for teams that run many instances of one contract, such as AMM pairs, lending pools, vaults and smart accounts. Soroswap, for example, runs 232 pair contracts on one Wasm on mainnet. Since Protocol 28, [CAP-85](https://github.com/stellar/stellar-protocol/blob/master/core/cap-0085.md) lets a fleet like that share one executable through a tag, so a single transaction upgrades every instance at once.

The live page at https://drydock-nu.vercel.app reads the testnet demo fleet from your browser. A 2:31 demo video is at https://youtu.be/vFuTzWcSqO0.

## What a spec diff misses

The usual check before an upgrade is a diff of the two contract specs. With soroban-sdk 30.0.0 and Stellar CLI 30.0.1, a `#[contracttype]` that no public function takes or returns is left out of the spec, so storage keys and stored structs do not appear there at all. We built six upgrade candidates of one demo vault, and all six have a byte-for-byte identical spec. Drydock rehearsed each of them against three testnet vaults with balances of 100, 250 and 1,000.

| Candidate | Change | Drydock on the 100 / 250 / 1,000 vaults | Why |
|---|---|---|---|
| `v2-compatible` | fee math refactored | PASS / PASS / PASS | |
| `v2-enum-reorder` | storage key enum reordered | PASS / PASS / PASS | `#[contracttype]` enum variants are stored by name, not by position |
| `v2-key-rename` | `DataKey::Position` renamed | BLOCK / BLOCK / BLOCK | every call that reads the position fails |
| `v2-required-field` | required field added to `Position` | BLOCK / BLOCK / BLOCK | the stored position no longer decodes |
| `v2-fee-regression` | 3% fee for vaults holding 1,000 or more | PASS / PASS / BLOCK | `quote(100)` returns less, and `withdraw` stores a different position |
| `v2-auth-regression` | owner check skipped below 100 | BLOCK / BLOCK / BLOCK | `withdraw(50)` no longer needs the owner's authorization |

`v2-fee-regression` shows why every member is rehearsed on its own state. It changes nothing for the vaults holding 100 and 250, so a check on fresh test state, or on a single canary vault below 1,000, would let it through.

The fleet manager then rejected an upgrade that had no approval (`Error(Contract, #3)`), accepted the checker's approval of the `v2-compatible` report and upgraded all three vaults in one transaction. In each of the six rehearsals, all 24 calls on the current code (8 per vault) matched the network's own `simulateTransaction`.

## Soroswap's 232 pairs on mainnet

To test Drydock on production contracts we did not write, we rehearsed three candidates of Soroswap's pair contract against all 232 Soroswap pairs on mainnet with `--verify`. Drydock calls the ten zero-argument public functions on each pair, for 2,320 calls per candidate. Each run also replays the 334 successful transactions that touched a pair in the day before the forked ledger, sent to 21 contracts including Soroswap's router, other routing contracts and trading contracts. The `soroswap` workflow runs each candidate in about 14 minutes on a GitHub-hosted runner ([run 50555106205](https://github.com/zzunkie/drydock/actions/runs/50555106205)), and the reports and saved forks are in `examples/soroswap/recorded/`.

| Candidate | Change | Pairs blocked | Transactions blocked | What Drydock found |
|---|---|---|---|---|
| the deployed Wasm | none, as a control | 0 of 232 | 0 of 334 | identical results, stored data and metered cost on every pair and in every transaction |
| `port-sdk30.patch` | Soroswap's pair source ported from soroban-sdk 20.2 to 30.1, storage layout unchanged | 0 of 232 | 0 of 334 | `transfer` now takes a `MuxedAddress`, which every existing caller still satisfies; CPU instructions change by -1.1% to +0.3% per call and by -0.6% to +0.1% per transaction |
| `contracttype-keys.patch` | the same port with the pair's `DataKey` written as a `#[contracttype]` enum | 232 of 232 | 334 of 334 | `factory()`, `get_reserves()`, `sync()`, `token_0()` and `token_1()` fail on every pair, and on the 18 pairs that store a `KLast` value `k_last()` returns 0 instead; 309 of the transactions fail inside a pair's `get_reserves()` |

The pairs store their keys as raw `u32` values, while a `#[contracttype]` enum encodes each key by its variant name, so the new build looks for every value under a different key. A spec diff of the two ports shows the same single change (`transfer`), because storage types are not in the spec.

All 6,960 calls made on the deployed code across the three runs matched mainnet's own `simulateTransaction`. The replays are checked against the chain itself. In the control run on the deployed code, 297 of the 334 transactions reproduced exactly what the chain recorded (return value, events and ledger entries), with their original signatures verified again. The two candidate runs, which forked later, reproduced 299 each. When a replay on the deployed code differs from the chain, the report lists the entries that differ. Entries a transaction wrote are rebuilt from its metadata, while entries it only read come from the fork, and in 21 of the 37 the differing entries include ticks of a pool outside Soroswap that emitted events in 1,455 transactions Drydock did not replay, between the first replayed transaction and the fork. Both runs of a transaction start from the same state, so the candidate and the deployed code are still compared on equal inputs. The report also warns on 34 pairs whose calls read an archived entry, which adds a restoration fee to the transaction that touches it (27 with an archived instance, 4 with an archived token contract and 3 with an archived token balance).

## How it works

`drydock check` reads the fleet, forks its state and runs the same calls twice on every member, once on the code the member runs now and once on the candidate.

With `--manager` and `--tag`, the members are the contracts the fleet manager has spawned on that tag. `--member` adds any other contract, whether it follows a tag (`ExternalRef`) or runs its own Wasm.

State is read lazily from Stellar RPC. The first time the Soroban host asks for a ledger entry, Drydock fetches it with `getLedgerEntries` and caches it, so both runs see identical state. The cache is saved to a file, and `--offline` replays the rehearsal from it later (it also accepts a snapshot from `stellar snapshot create`). Drydock runs the Soroban host from soroban-sdk 30 at the forked ledger's sequence, timestamp, protocol version and network ID.

Drydock calls every public function that takes no arguments, plus the calls listed in a scenario file (`examples/demo-vault.toml`). For each call it compares the result or error, the addresses that had to authorize it, the events the member emitted and the storage entries it wrote. A call that fails only on the candidate, a changed result, a dropped authorization or different stored data blocks the upgrade. The scenario file can allow results that are expected to change, such as `version`.

With `--replay <n>`, Drydock also replays up to n of the fleet's latest successful transactions, found through the events its members emitted over the last day (`--replay-window` sets how many ledgers back), and `--tx <hash>` adds any transaction by hash. Stellar RPC serves only the current ledger state, but each transaction's metadata records the pre-transaction value of every entry the transaction modified. Drydock overlays those values onto the fork, sets the transaction's original ledger sequence and close time, and runs the recorded call with its real arguments twice: once on the current code, to check that the return value, events and written entries match what the chain recorded, and once with every member the transaction touched running the candidate. Both runs enforce Soroban authorization in full: the host verifies the signatures the transaction carried and consumes their nonces, and smart accounts execute their own `__check_auth`, so a candidate that demands a different authorization fails the transaction. Drydock compares the two runs like the calls above and reports where a failure started (for example `VM call trapped: UnreachableCodeReached, get_reserves` when a router swap fails inside a pair). When a replay on the current code does not match the chain, for example because an entry the transaction only read has changed since, the report lists what differs next to its verdict.

The host enforces mainnet's per-transaction CPU and memory limits, so a candidate that runs out of budget on some member's state is blocked on that member like any other failure. Drydock also records the metered CPU instructions and the fee soroban-sdk estimates for every call (without rent, which depends on how close each entry is to archival), warns when the candidate needs more than 1.5 times the instructions of the current code, and prints the range of changes over the whole fleet.

With `--verify`, every call on the current code is also sent to the RPC's `simulateTransaction`, and the report counts how many results match. When the two disagree, Drydock fetches the entries that call read once more. If they changed on the network after the fork (a pool that traded in the meantime, for example), the call is counted as moved; otherwise the mismatch is a warning.

The report also warns when the tag, its code or a member instance is archived or will be within about seven days, and when a call reads an archived entry that the network would restore for a fee.

The fleet manager contract (`contracts/fleet-manager`) owns the tag and moves it only after a separate checker key has approved that exact move. The approval covers the current code hash, the candidate hash, the SHA-256 of the Drydock report and a hash of the member list. It expires within one day, can be used once, and becomes void if a member joins or the tag moves first. After an upgrade the manager keeps a release record (from, to, report hash, ledger) in contract storage, so anyone can check later which report approved the code a fleet runs. The web page makes that check by reading the release record from testnet and comparing the stored hash with the SHA-256 of the report file it serves.

## How to run

### In a minute, without Rust

The [latest release](https://github.com/zzunkie/drydock/releases/latest) has the CLI for Linux x86_64 and macOS on Apple silicon, and the six demo candidates. This rehearses one of them against the three vaults live on testnet:

```sh
base=https://github.com/zzunkie/drydock/releases/latest/download
curl -fsSL "$base/drydock-$(uname -s)-$(uname -m).tar.gz" | tar -xz
curl -fsSL "$base/demo-vault-candidates.tar.gz" | tar -xz
./drydock check --manager CCIMLKLCQ7RQRVAMCFLRGERBMEDSS4XY42QROINZRVORWB32U63WEOOP --tag stable \
  --candidate demo-vault/v2-fee-regression.wasm --scenarios demo-vault/demo-vault.toml --verify
```

It exits 1 with a BLOCK on the vault holding 1,000. Swap in any other file from `demo-vault/` to see the table above.

### The whole flow from source

Requirements: Rust 1.91 or newer with the `wasm32v1-none` target, [Stellar CLI 30.0.1](https://github.com/stellar/stellar-cli/releases/tag/v30.0.1), `jq` and `curl`. No environment variables or secrets are needed. `DRYDOCK_RPC` optionally sets the RPC endpoint.

The whole flow on testnet, in one command:

```sh
./scripts/demo-testnet.sh
```

It builds the contracts and Drydock, creates two throwaway testnet identities funded by friendbot in `.demo-keys/`, deploys a fleet manager and three vaults, extends the TTL of their entries, rehearses all six candidates with `--verify`, shows the manager refusing an unapproved upgrade, approves the passing candidate with `drydock approve`, upgrades the three vaults in one transaction and prints their state. Reports, saved forks and transaction hashes go to `.drydock/demo/`. The first run takes a few minutes, mostly compiling.

Without sending any transaction:

```sh
rustup target add wasm32v1-none
./scripts/build-contracts.sh     # fleet manager, vault v1 and the six candidates into artifacts/
cargo test                       # engine, every candidate on a local fleet, three Soroswap transactions replayed
(cd contracts && cargo test)     # fleet manager rules

# replay a recorded testnet rehearsal from its saved fork, no network needed
cargo run --release -p drydock -- check --offline web/public/demo/v2-fee-regression.fork.json \
  --manager "$(jq -r .manager web/public/demo/demo.json)" --tag stable \
  --candidate artifacts/demo-vault/v2-fee-regression.wasm --scenarios examples/demo-vault.toml

# rehearse against Soroswap's 232 pairs on mainnet, read-only
./examples/soroswap/rehearse.sh
```

## Verify the testnet run

The recorded run behind the web page is in `web/public/demo/`: `demo.json` with the addresses and transaction hashes, and one report and one saved fork per candidate. It was recorded by the `demo` workflow, which runs `./scripts/demo-testnet.sh` on a clean GitHub-hosted runner ([run 50431119402](https://github.com/zzunkie/drydock/actions/runs/50431119402), about six minutes).

| | On testnet |
|---|---|
| Fleet manager | [`CCIMLKLCQ7RQRVAMCFLRGERBMEDSS4XY42QROINZRVORWB32U63WEOOP`](https://stellar.expert/explorer/testnet/contract/CCIMLKLCQ7RQRVAMCFLRGERBMEDSS4XY42QROINZRVORWB32U63WEOOP) |
| Vault holding 100 | [`CDRXHCNL6BPHG4JVDKHVK6EIYZ2EO4WVFWYZWQDM7KG2SS3IHEIS2EBL`](https://stellar.expert/explorer/testnet/contract/CDRXHCNL6BPHG4JVDKHVK6EIYZ2EO4WVFWYZWQDM7KG2SS3IHEIS2EBL) |
| Vault holding 250 | [`CCQR2RLEAPGIPH7R232ASHGAND55PD3XUSXAV6PDSLET5PQVIHVPPJ3G`](https://stellar.expert/explorer/testnet/contract/CCQR2RLEAPGIPH7R232ASHGAND55PD3XUSXAV6PDSLET5PQVIHVPPJ3G) |
| Vault holding 1,000 | [`CAHGWQFNBRVUMW3RD65FP67C5D5AOPCGWGBLAEHAN775BMMEHQPKIX7K`](https://stellar.expert/explorer/testnet/contract/CAHGWQFNBRVUMW3RD65FP67C5D5AOPCGWGBLAEHAN775BMMEHQPKIX7K) |
| Approval of the `v2-compatible` report | [`a5420695c43b441850a4d887d3a92a23f28839ec5c000cea1858cfecf52dfeee`](https://stellar.expert/explorer/testnet/tx/a5420695c43b441850a4d887d3a92a23f28839ec5c000cea1858cfecf52dfeee) |
| Upgrade of all three vaults | [`88682ad3052a4f565399bae37f86463d2a80e1d96fc55683e9ddffff1eacdedf`](https://stellar.expert/explorer/testnet/tx/88682ad3052a4f565399bae37f86463d2a80e1d96fc55683e9ddffff1eacdedf) |

The unapproved upgrade to `v2-fee-regression` fails in simulation with `Error(Contract, #3)` and is never submitted. The manager's `release` function returns the report hash it stored with the upgrade; the web page compares it with the SHA-256 of `web/public/demo/v2-compatible.json`.

## Use it on your own contracts

Install the CLI with `cargo install --locked --path crates/drydock` from a clone (or `cargo install --locked --git https://github.com/zzunkie/drydock drydock`).

```sh
drydock check --manager <fleet manager> --tag stable --candidate target/new.wasm --scenarios drydock.toml --verify
drydock check --member <contract> --member <contract> --candidate target/new.wasm
```

Exit code 0 means pass (or warnings only), 1 means blocked, 2 means the check could not run. When the report passes, the checker approves it on the fleet manager. `drydock approve` refuses a blocked report, hashes the report file and submits the approval through Stellar CLI:

```sh
drydock approve --report drydock-report.json --source <checker identity>
stellar contract invoke --id <fleet manager> --source <admin> -- upgrade --tag stable --to <candidate hash>
```

The same check runs on pull requests as a GitHub Action. It writes the verdict and a findings table to the job summary, uploads the report and the fork, and fails the job on a blocked report:

```yaml
- uses: zzunkie/drydock@main
  with:
    candidate: target/wasm32v1-none/release/pool.wasm
    manager: C...        # or members: C... C...
    tag: stable
    scenarios: drydock.toml
    replay: 200          # also replay the fleet's latest 200 transactions
```

`.github/workflows/rehearse.yml` runs it against the testnet demo fleet with three candidates and checks the verdicts.

## Status

Everything in this repository was written during Stellar Hacks: Full Orbit.

Working now and covered by CI:

- rehearsal of fleet members and standalone contracts against state forked from RPC, offline replay
- comparison of results, authorizations, events, stored data and metered cost; fidelity check against `simulateTransaction`; archival warnings
- replay of a fleet's recent mainnet or testnet transactions on the ledger state each one saw, with their real signatures
- the fleet manager with checker approvals, release records, rollback and TTL extension; `drydock approve`
- the GitHub Action, the testnet demo script (the `demo` workflow runs it on a clean runner) and the web page

Mocked or approximated:

- Calls Drydock makes itself (the zero-argument functions and scenario calls) run with mocked authorizations, recorded to compare which addresses had to sign. `--replay` and `--tx` check the real signatures and custom `__check_auth`.
- Replay covers transactions that call a contract; uploads and deployments are skipped. Entries a transaction modified are rebuilt from its metadata, and entries it only read come from the fork.
- Fee estimates use the mainnet fee settings built into soroban-sdk 30 and exclude rent.

## Layout

```
crates/drydock            the CLI and rehearsal engine
contracts/fleet-manager   CAP-85 tag owner with checker-gated upgrades and release records
contracts/demo-vault      vault with six upgrade candidates behind cargo features
examples/                 scenario file for the demo vault, Soroswap mainnet rehearsal
scripts/                  contract build, testnet demo, copy of the demo run into web/
web/                      static page: recorded rehearsals, live read of a fleet
action.yml                GitHub Action
```

## License

Apache-2.0
