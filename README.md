# Drydock

Drydock rehearses a Soroban contract upgrade against the live state of every contract that will run it, and blocks the upgrade if any of them would fail, return something different, skip an authorization or store different data. A fleet manager contract on Stellar then refuses to publish the new code until a checker has approved that exact rehearsal report.

It is for teams that run many instances of one contract: AMM pairs, lending pools, vaults, smart accounts. Soroswap, for example, runs 232 pair contracts on one Wasm on mainnet. Since Protocol 28, [CAP-85](https://github.com/stellar/stellar-protocol/blob/master/core/cap-0085.md) lets a fleet like that share one executable through a tag, so a single transaction upgrades every instance at once.

Live page: https://drydock-nu.vercel.app reads the testnet demo fleet in your browser.

## What a spec diff misses

The usual check before an upgrade is a diff of the two contract specs. With soroban-sdk 30.0.0 and Stellar CLI 30.0.1 the build drops every type that no public function uses, so storage keys and stored structs are not in the spec at all. We built six upgrade candidates of one demo vault. All six have a byte-for-byte identical spec. Drydock rehearsed each of them against three vaults on testnet holding 100, 250 and 1,000:

| Candidate | Change | Drydock on the 100 / 250 / 1,000 vaults | Why |
|---|---|---|---|
| `v2-compatible` | fee math refactored | PASS / PASS / PASS | |
| `v2-enum-reorder` | storage key enum reordered | PASS / PASS / PASS | enum variants are stored by name |
| `v2-key-rename` | `DataKey::Position` renamed | BLOCK / BLOCK / BLOCK | every call that reads the position fails |
| `v2-required-field` | required field added to `Position` | BLOCK / BLOCK / BLOCK | the stored position no longer decodes |
| `v2-fee-regression` | 3% fee for vaults holding 1,000 or more | PASS / PASS / BLOCK | `quote(100)` returns less, and `withdraw` stores a different position |
| `v2-auth-regression` | owner check skipped below 100 | BLOCK / BLOCK / BLOCK | `withdraw(50)` no longer needs the owner's signature |

`v2-fee-regression` shows why every member is rehearsed on its own state: it changes nothing for the vaults holding 100 and 250, so a check on fresh test state, or on one canary vault that holds less than 1,000, passes it.

The fleet manager then refused to move the tag to a candidate nobody had approved (`Error(Contract, #3)`), accepted the approval of the `v2-compatible` report and upgraded all three vaults in one transaction. Every call Drydock made on the current code also matched the network's own `simulateTransaction` (24 of 24).

## A real fleet on mainnet

To see whether the fork holds up on contracts we did not write, Drydock rehearsed three candidates of Soroswap's pair contract against all 232 Soroswap pairs on mainnet, read-only, with `--verify`. Every pair gets the ten public functions that take no arguments, 2,320 calls per candidate. The `soroswap` workflow runs this on a GitHub-hosted runner in about 12 minutes per candidate ([run 50541484249](https://github.com/zzunkie/drydock/actions/runs/50541484249)); the reports and saved forks are in `examples/soroswap/recorded/`.

| Candidate | Change | Pairs blocked | What Drydock found |
|---|---|---|---|
| the deployed Wasm | none, as a control | 0 of 232 | identical results, stored data and metered cost on every pair |
| `port-sdk30.patch` | Soroswap's pair source moved from soroban-sdk 20.2 to 30.1, storage layout unchanged | 0 of 232 | `transfer` now takes a `MuxedAddress`, which every existing caller still satisfies; CPU instructions change by -1.1% to +0.3% per call |
| `contracttype-keys.patch` | the same port with the pair's `DataKey` written as a `#[contracttype]` enum | 232 of 232 | `factory()`, `get_reserves()`, `sync()`, `token_0()` and `token_1()` fail on every pair, and on the 18 pairs that store a `KLast` value `k_last()` returns 0 instead |

The pairs store their keys as `u32` numbers, so the modern enum looks for every value under a different key. A spec diff of the two ports shows the same single change (`transfer`), because the build leaves storage types out of the spec.

Of the 6,960 calls made on the deployed code across the three runs, 6,957 matched mainnet's own `simulateTransaction`; the other 3 read a pool whose reserves changed on mainnet after the fork. The report also warns about 34 pairs that need a restore before anyone can call them: 27 whose own instance is archived, 4 whose token contract is archived and 3 whose token balance entry is archived.

## How it works

`drydock check` reads the fleet, forks its state and runs the same calls twice on every member: once on the code the member runs now and once on the candidate.

With `--manager` and `--tag`, the members are the contracts the fleet manager has spawned on that tag. With `--member`, any contract can be rehearsed: one that follows a tag (`ExternalRef`) or one that runs its own Wasm.

State is read lazily from Stellar RPC. The first time the Soroban host asks for a ledger entry, Drydock fetches it with `getLedgerEntries` and caches it, so both runs see identical state. The cache is saved and any rehearsal replays later with `--offline`; a file from `stellar snapshot create` works there as well. Drydock runs the Soroban host from soroban-sdk 30 at the forked ledger's sequence, timestamp, protocol version and network ID.

Every public function without arguments is called, plus the calls listed in a scenario file (`examples/demo-vault.toml`). Per call, Drydock compares the result or error, the addresses that had to authorize it, the events the member emitted, and the storage entries it wrote. A call that fails only on the candidate, a changed result, a dropped authorization or different stored data blocks the upgrade. Results you expect to change, such as `version`, are allowed in the scenario file.

The host enforces mainnet's per-transaction CPU and memory limits, so a candidate that runs out of budget on some member's state fails there like any other error. Drydock also records the metered CPU instructions and the fee soroban-sdk estimates for every call (without rent, which depends on how close each entry is to archival), warns when the candidate needs more than 1.5 times the instructions of the current code, and prints the range of changes over the whole fleet.

With `--verify`, every call on the current code is also sent to the RPC's `simulateTransaction`, so the report says how far the fork can be trusted. When the two disagree, Drydock reads the entries the call used again: if they changed on the network after the fork (a pool that traded in the meantime, for example), the call is counted as moved; otherwise the mismatch is a warning.

The report also warns about lifetime: the tag, the code it points at, or a member instance that will be archived within about seven days or already is, and any archived entry a call reads, which the network restores first for a fee.

The fleet manager contract (`contracts/fleet-manager`) owns the tag. It moves the tag only when a separate checker key has approved that exact move: the current code hash, the candidate hash, the SHA-256 of the Drydock report and a hash of the member list. An approval expires after at most one day, is used once, and is void if a member joins or the tag moves in the meantime. After an upgrade the manager keeps a release record (from, to, report hash, ledger) in contract storage, so anyone can check later which report approved the code a fleet runs. The web page does that check: it reads the release record from testnet and compares the stored hash with the SHA-256 of the report file it serves.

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

It builds the contracts and Drydock, creates two throwaway testnet identities funded by friendbot in `.demo-keys/`, deploys a fleet manager and three vaults, extends their entries, rehearses all six candidates with `--verify`, shows the manager refusing an unapproved upgrade, approves the passing candidate with `drydock approve`, upgrades the three vaults in one transaction and prints their state. Reports, saved forks and transaction hashes go to `.drydock/demo/`. The first run takes a few minutes, mostly compiling.

Without sending any transaction:

```sh
rustup target add wasm32v1-none
./scripts/build-contracts.sh     # fleet manager and the seven vault builds into artifacts/
cargo test                       # engine, and every candidate rehearsed on a local fleet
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

The unapproved upgrade to `v2-fee-regression` fails in simulation with `Error(Contract, #3)`, so it never becomes a transaction. The manager's `release` function returns the report hash it stored with the upgrade; the web page compares it with the SHA-256 of `web/public/demo/v2-compatible.json`.

## Use it on your own contracts

Install the CLI with `cargo install --locked --path crates/drydock` from a clone (or `cargo install --locked --git https://github.com/zzunkie/drydock drydock`).

```sh
drydock check --manager <fleet manager> --tag stable --candidate target/new.wasm --scenarios drydock.toml --verify
drydock check --member <contract> --member <contract> --candidate target/new.wasm
```

Exit code 0 means pass (or warnings only), 1 means blocked, 2 means the check could not run. When the report passes, the checker approves it on the fleet manager. `drydock approve` refuses a blocked report, hashes the report file and signs through Stellar CLI, so the key stays in the CLI keystore:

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
```

`.github/workflows/rehearse.yml` runs it against the testnet demo fleet with three candidates and checks the verdicts.

## Status

Everything in this repository was written for Stellar Hacks: Full Orbit, starting with the first commit on 2026-12-19.

Working now and covered by CI:

- rehearsal of fleet members and standalone contracts against state forked from RPC, offline replay
- comparison of results, authorizations, events, stored data and metered cost; fidelity check against `simulateTransaction`; lifetime warnings
- the fleet manager with checker approvals, release records, rollback and TTL extension; `drydock approve`
- the GitHub Action, the testnet demo script (the `demo` workflow runs it on a clean runner) and the web page

Limits to know about:

- Drydock only exercises the calls it makes: zero-argument functions and the calls in the scenario file. A break in a code path no call reaches is not found.
- Authorizations are mocked and recorded. The report compares which addresses had to sign, but signatures and custom account checks (`__check_auth`) are not run.
- Fees are estimated with the fee settings soroban-sdk 30 ships with (a mainnet snapshot), not read from the forked ledger, so they are approximate.
- The fleet manager runs on testnet only. Drydock reads mainnet and sends nothing there.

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
