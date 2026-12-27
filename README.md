# Drydock

Drydock is a command-line tool and GitHub Action that rehearses a Soroban contract upgrade against the live state of every contract that will run it. It makes the same calls on the current code and on the candidate, and can replay the contracts' recent transactions on both. It exits with an error if one of those calls or transactions fails on the candidate, returns a different value, no longer requires an authorization or writes different storage.

An upgrade replaces a contract's code and keeps its stored data. If the new build renames a storage key or adds a field to a stored struct, it can no longer read what the old build wrote. Unit tests that start from fresh storage miss this, and [a diff of the two contract specs](#six-candidates-with-one-contract-spec) can miss it too. A build can also fail because it calls a function that another contract on chain no longer has, even when its own interface is unchanged, as in [rolling back K2's debt tokens](#rolling-back-k2s-debt-tokens).

For contracts that share one executable through a [CAP-85](https://github.com/stellar/stellar-protocol/blob/master/core/cap-0085.md) tag, the repository also has a fleet manager contract. It moves the tag only after a separate checker key has approved the SHA-256 of a rehearsal report.

Drydock is for teams that run many upgradeable instances of one contract, such as AMM pools, vaults and smart wallets. Most contract upgrades on Stellar mainnet happen in such fleets: of the 1,870 contracts we found whose code had been replaced, 1,418 moved between the same two builds in groups of ten or more ([count](#fleet-upgrades-on-mainnet)). `drydock check` takes existing contracts by address and does not need the fleet manager.

The live page at https://drydock-nu.vercel.app reads the testnet demo fleet from your browser. A 2:44 demo video is at https://youtu.be/hPxup4_JpgM.

| To check | Where to look |
|---|---|
| It runs and does what this page says | [`./scripts/verify.sh`](#check-the-recorded-results), the [upgrade of three vaults on testnet](#the-testnet-run), the [live page](https://drydock-nu.vercel.app) |
| Transaction replay and the on-chain gate | [334 mainnet transactions replayed](#stress-test-on-soroswaps-232-mainnet-pairs) on a candidate build, [approvals bound to the rehearsal report](#how-it-works) |
| Who upgrades fleets today | [16 fleets upgraded on mainnet](#fleet-upgrades-on-mainnet), [rehearsal on 32 Aquarius pools](#rehearsal-on-32-upgradeable-aquarius-pools), [rolling back K2's five debt tokens](#rolling-back-k2s-debt-tokens) |
| Tests | [attempts to get past the gate](crates/drydock/tests/adversarial.rs), [fleet manager tests](contracts/fleet-manager/src/test.rs), [CI](https://github.com/zzunkie/drydock/actions/workflows/ci.yml) |

## How to run

### Check the recorded results

From a clone, on Linux x86_64 (glibc 2.34 or newer) or macOS on Apple silicon, with `curl`, `jq` and `python3`:

```sh
git clone https://github.com/zzunkie/drydock && cd drydock
./scripts/verify.sh
```

The script downloads the CLI from the latest release and needs no Rust toolchain or keys. It prints one line per check and exits 1 if any of them fails. The testnet checks need the public RPC and Horizon, and the K2 check downloads one Wasm file; the others run on files in the repository.

| Claim | How the script checks it |
|---|---|
| Drydock tells six upgrades with identical specs apart | rehearses each one offline on the recorded state of the three testnet vaults and compares the verdicts with the table below |
| A fleet member cannot be left out, and a rehearsal without calls gives no verdict | tries four things that have to be refused: rehearsing only one vault that passes, rehearsing without any call, approving a blocked report, and approving a report with two members removed |
| The upgrade on testnet used an approval that names the report | finds the report's SHA-256 in the approval transaction and in the fleet manager's release record, and the candidate's hash in the upgrade transaction |
| The web page serves that same report | downloads the file and compares its SHA-256 |
| Calls on the fork return what the network returns | rehearses the live vaults and matches 24 of 24 calls with `simulateTransaction` |
| One renamed storage key breaks 32 upgradeable Aquarius pools | takes the pools' Wasm from the saved mainnet fork, changes one byte of a key name and rehearses it offline; the spec stays identical and all 32 pools are blocked |
| Rolling five K2 debt tokens back to the build they ran before their December 19, 2026 upgrade fails on all of them | downloads that build, checks its hash and rehearses it offline on the saved mainnet fork; both builds have the same function signatures and all five tokens are blocked |
| The Soroswap results match the tables in this README | counts the verdicts for 232 Soroswap pairs and 334 transactions in the recorded reports, then reruns two pairs and three transactions from the saved forks with both ports |

To look without running anything, open [`web/public/demo/demo.json`](web/public/demo/demo.json) for the addresses and transaction hashes, and the [live page](https://drydock-nu.vercel.app/#fleet), which reads the release record from testnet and compares the hashes in your browser.

Two checks take longer because they compile. The first tries to get past the gate with the compiled contracts: an admin acting alone, a member that joins after the rehearsal, a stored value that changes only its type, and others. The [`ci` workflow](https://github.com/zzunkie/drydock/actions/workflows/ci.yml) runs it on every push to `main`.

```sh
# needs Rust 1.91 with the wasm32v1-none target, and Stellar CLI 30.0.1
./scripts/build-contracts.sh && cargo test --test adversarial

# all 232 pairs and 334 transactions again, offline; needs Rust
REPLAY=examples/soroswap/recorded/sdk30.fork.json.gz TX_FILE=examples/soroswap/recorded/txs.txt \
  CANDIDATE=examples/soroswap/recorded/pair-sdk30.wasm NAME=sdk30-replay ./examples/soroswap/rehearse.sh
```

### Rehearse one upgrade without Rust

The [latest release](https://github.com/zzunkie/drydock/releases/latest) has the CLI for Linux x86_64 and macOS on Apple silicon, and the six demo candidates. This rehearses one of them against the three live vaults on testnet:

```sh
base=https://github.com/zzunkie/drydock/releases/latest/download
curl -fsSL "$base/drydock-$(uname -s)-$(uname -m).tar.gz" | tar -xz
curl -fsSL "$base/demo-vault-candidates.tar.gz" | tar -xz
./drydock check --manager CDH2GGQDVTDCIITUTKK6QXXBMCEWRC2PLORVS6FWETW7CAQGJMCNLDF7 --tag stable \
  --candidate demo-vault/v2-fee-regression.wasm --scenarios demo-vault/demo-vault.toml --verify
```

It exits 1 with a BLOCK on the vault holding 1,000. Swap in any other file from `demo-vault/` to compare with the table in the next section.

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
cargo test                       # engine, every candidate on a local fleet, attempts to get past the gate,
                                 # three Soroswap transactions replayed
(cd contracts && cargo test)     # fleet manager rules

# replay a recorded testnet rehearsal from its saved fork, no network needed
cargo run --release -p drydock -- check --offline web/public/demo/v2-fee-regression.fork.json \
  --manager "$(jq -r .manager web/public/demo/demo.json)" --tag stable \
  --candidate artifacts/demo-vault/v2-fee-regression.wasm --scenarios examples/demo-vault.toml

# rehearse against Soroswap's 232 pairs on mainnet, read-only (about 14 minutes on a GitHub runner)
./examples/soroswap/rehearse.sh
```

## Fleet upgrades on mainnet

We counted the contracts on Stellar mainnet whose code has been replaced, from the daily downloads in [stellar-experimental/contract-wasms](https://github.com/stellar-experimental/contract-wasms) as of December 24, 2026. The repository lists every contract seen running each Wasm, so a contract listed under two hashes was upgraded. There are 1,870 of them, and 1,418 moved between the same two builds in groups of ten or more. Those groups are 16 fleets:

| Contracts | Fleets | Contracts upgraded |
|---|---|---|
| Aquarius pools: constant product, stable swap and concentrated | 3 | 484 |
| Pool share tokens | 1 | 384 |
| Smart wallets | 3 | 220 |
| Tokenized investment deals: offers, payouts and tokens | 4 | 136 |
| Contract registry | 1 | 62 |
| SushiSwap V3 pools | 1 | 54 |
| Reward gauges | 1 | 38 |
| Fund vaults | 1 | 30 |
| Multisig wallets | 1 | 10 |

StellarIndex recorded two of these upgrades pool by pool: [SushiSwap's 54 pools](https://github.com/Stellar-Index/StellarIndex/blob/main/docs/operations/wasm-audits/sushiswap_v3.md) moved within 147 ledgers, and [Aquarius's pools](https://github.com/Stellar-Index/StellarIndex/blob/main/docs/operations/wasm-audits/aquarius.md) within 1,355 ledgers in early December 2026. Each pool holds its own reserves and settings, so a build that works on the first can still fail on a later one.

One of these fleets has already dealt with an old storage layout. The build that 56 of the smart wallets moved to, [`c079d3a4…`](https://github.com/stellar-experimental/contract-wasms/blob/78a595f46a94c36010e5c4860e80db66d2f50adb/specs/c079d3a4136eb6ca68eb724acd3d8af11b0be4a0ed82605925a6dfd4dd83a97c.json), has a `migrate_signers` function that rewrites signer entries stored in an older layout. The doc comment in its spec says the function exists so that a wallet can later move to a stricter build "without decode failures".

`python3 examples/fleets/count.py` downloads the same commit of that repository and prints the counts in a few seconds. We named the fleets in the first column from their public functions and the two records above.

## Six candidates with one contract spec

A diff of two contract specs can miss a change to stored data. With soroban-sdk 30.0.0 and Stellar CLI 30.0.1, a `#[contracttype]` that no public function takes or returns is left out of the spec, so storage keys and stored structs do not appear there. We built six upgrade candidates of one demo vault, and all six have a byte-for-byte identical spec. Drydock rehearsed each of them against three testnet vaults with balances of 100, 250 and 1,000.

| Candidate | Change | Drydock on the 100 / 250 / 1,000 vaults | Why |
|---|---|---|---|
| `v2-compatible` | fee math refactored | PASS / PASS / PASS | |
| `v2-enum-reorder` | storage key enum reordered | PASS / PASS / PASS | `#[contracttype]` stores enum variants by name, so their order does not matter |
| `v2-key-rename` | `DataKey::Position` renamed | BLOCK / BLOCK / BLOCK | every call that reads the position fails |
| `v2-required-field` | required field added to `Position` | BLOCK / BLOCK / BLOCK | the stored position no longer decodes |
| `v2-fee-regression` | 3% fee for vaults holding 1,000 or more | PASS / PASS / BLOCK | `quote(100)` returns less, and `withdraw` stores a different position |
| `v2-auth-regression` | owner check skipped below 100 | BLOCK / BLOCK / BLOCK | `withdraw(50)` no longer needs the owner's authorization |

`v2-fee-regression` is the reason every member is rehearsed on its own state. It changes nothing for the vaults holding 100 and 250, so a check on fresh test state, or on a single canary vault below 1,000, would let it through.

The fleet manager then rejected an upgrade that had no approval (`Error(Contract, #3)`), accepted the checker's approval of the `v2-compatible` report and upgraded all three vaults in one transaction. In each of the six rehearsals, all 24 calls on the current code (8 per vault) matched the network's own `simulateTransaction`.

## Rehearsal on 32 upgradeable Aquarius pools

We ran Drydock on 32 of Aquarius's constant product pools on mainnet, read-only, with 200 of their latest transactions. They are the pools on Aquarius's current constant product build that appear in our saved Soroswap fork.

| Build | Pools blocked | Transactions blocked |
|---|---|---|
| the code the pools run now, as a control | 0 of 32 | 0 of 200 |
| the build they ran before the early December upgrade | 0 of 32 | 0 of 200 |
| the current code with one storage key renamed | 32 of 32 | 200 of 200 |

The previous build is Aquarius's own, taken from the ledger, so the second row tests what a rollback would do today. For the third row we changed one byte in the current Wasm, which renames the storage key `ReserveA` to `ReserveX`. The contract spec stays byte-for-byte identical, so a spec diff shows nothing.

The `aquarius` workflow ran all three builds in 15 minutes ([run 51658497107](https://github.com/zzunkie/drydock/actions/runs/51658497107)). The reports, and how far each run matched the network, are in [`examples/aquarius`](examples/aquarius/README.md).

## Rolling back K2's debt tokens

In K2, a lending protocol on mainnet, each asset has a debt token contract that asks the lending pool for the asset's borrow index. On December 19, 2026, K2 upgraded one of its pools and that pool's five debt tokens in two transactions 25 seconds apart: [the first](https://stellar.expert/explorer/public/tx/0cbddd5f9c9fff1d79fe7e0cb92408f995dc94e7d2d436604b84c8c68c1b296a) moved the pool and one token, and [the second](https://stellar.expert/explorer/public/tx/c72293357b6076fa60fbcf7f9dc3e41d8cb54adb4c7f411cf421f518c0e64512) the other four tokens.

We rehearsed rolling back only the five tokens while the pool stays on its upgraded code. Both token builds are K2's own, taken from the ledger.

| Build | Tokens blocked |
|---|---|
| the code the tokens run now, as a control | 0 of 5 |
| the build they ran before the December 19 upgrade | 5 of 5 |

On the earlier build, `get_borrow_index()` and `total_supply()` fail on every token, because it calls `get_reserve_indices` on the pool and the upgraded pool no longer has that function. Both token builds have the same 34 functions with identical signatures, so comparing those does not show the problem.

The reports are in [`examples/k2`](examples/k2/README.md) ([run 51666535178](https://github.com/zzunkie/drydock/actions/runs/51666535178)). Drydock is not affiliated with Aquarius, K2, Soroswap or SushiSwap.

## Stress test on Soroswap's 232 mainnet pairs

Soroswap's 232 mainnet pairs all run one Wasm and carry real traffic. They have no upgrade function, so we used them to test Drydock at that size, and no candidate here can be deployed to them.

We rehearsed three candidates of the pair contract, two of which we built for this test, with `--verify`. Drydock calls the ten zero-argument public functions on each pair, for 2,320 calls per candidate. Each run also replays the 334 successful transactions that touched a pair in the day before the forked ledger. They enter through 21 other contracts, among them Soroswap's router and one trading contract that 216 of them call, and reach 54 of the pairs. The ten calls cover all 232. The `soroswap` workflow runs each candidate in about 14 minutes on a GitHub-hosted runner ([run 50555106205](https://github.com/zzunkie/drydock/actions/runs/50555106205)), and the reports and saved forks, recorded with v0.2.0, are in `examples/soroswap/recorded/`. The `replay` workflow reruns them with the current CLI.

| Candidate | Change | Pairs blocked | Transactions blocked | What Drydock found |
|---|---|---|---|---|
| the deployed Wasm | none, as a control | 0 of 232 | 0 of 334 | identical results, stored data and metered cost on every pair and in every transaction |
| `port-sdk30.patch` | Soroswap's pair source ported from soroban-sdk 20.2 to 30.1, storage layout unchanged | 0 of 232 | 0 of 334 | `transfer` now takes a `MuxedAddress`, which every existing caller still satisfies; CPU instructions change by -1.1% to +0.3% per call and by -0.6% to +0.1% per transaction |
| `contracttype-keys.patch` | the same port with the pair's `DataKey` written as a `#[contracttype]` enum | 232 of 232 | 334 of 334 | `factory()`, `get_reserves()`, `sync()`, `token_0()` and `token_1()` fail on every pair, and on the 18 pairs that store a `KLast` value `k_last()` returns 0 instead; 309 of the transactions fail inside a pair's `get_reserves()` |

The pairs store their keys as raw `u32` values, while a `#[contracttype]` enum encodes each key by its variant name, so the new build looks for every value under a different key. A spec diff of the two ports shows the same single change (`transfer`), because storage types are not in the spec.

All 6,960 calls made on the deployed code across the three runs matched mainnet's own `simulateTransaction`. The replays are checked against the chain itself: in the control run, 297 of the 334 transactions reproduced the recorded return value, events and ledger entries exactly, and the two candidate runs, which forked later, reproduced 299 each. Stellar RPC serves only current state, so an entry that a transaction only read can be newer than the one it saw. In 21 of the 37 transactions that differ, for example, the difference includes ticks of a busy pool outside Soroswap. The report lists every difference, and both runs of a transaction start from the same state, so the candidate and the deployed code are still compared on equal inputs.

Of the 334 transactions, 224 carry signed authorization entries, and the host verified those signatures again. The other 110 authorize through the transaction's source account, whose signature the network checks before the contract runs.

## How it works

`drydock check` reads the fleet, forks its state and runs the same calls twice on every member, once on the code the member runs now and once on the candidate.

With `--manager` and `--tag`, the members are the contracts the fleet manager has spawned on that tag. `--member` adds any other contract that follows the same tag or runs its own Wasm; it never takes a contract off the manager's list. Existing contracts can be rehearsed with `--member` alone, without a fleet manager.

State is read lazily from Stellar RPC. The first time the Soroban host asks for a ledger entry, Drydock fetches it with `getLedgerEntries` and caches it, so both runs see identical state. The cache is saved to a file, and `--offline` replays the rehearsal from it later with the same candidate (it also accepts a snapshot from `stellar snapshot create`). Drydock runs the Soroban host from soroban-sdk 30 at the forked ledger's sequence, timestamp, protocol version and network ID.

Drydock calls every public function that takes no arguments, plus the calls listed in a scenario file (`examples/demo-vault.toml`). For each call it compares the result or error, the addresses that had to authorize it, the events the member emitted and the storage entries it wrote. A call that fails only on the candidate, a changed result, a dropped authorization or different stored data blocks the upgrade. Changed events, a new authorization or a call that needs more than 1.5 times the CPU instructions is a warning. A report that has only warnings can be approved. Values are compared with their types, so an `i128` rewritten as a `u128` with the same number is a difference. A call that fails on the current code too is a warning, as is a member on which nothing could be compared, and if nothing could be compared on any member the check stops with exit code 2. The scenario file can name functions whose result is expected to change, such as `version`; for those, a different result does not block. Effects on other contracts, such as token balances, are compared in replayed transactions.

With `--replay <n>`, Drydock also replays up to n of the fleet's latest successful transactions, found through the events its members emitted over the last day (`--replay-window` sets how many ledgers back), and `--tx <hash>` adds any transaction by hash. The report warns about requested transactions it could not replay, for example because RPC no longer has them. Stellar RPC serves only the current ledger state, but each transaction's metadata records the pre-transaction value of every entry the transaction modified. Drydock overlays those values onto the fork, sets the transaction's original ledger sequence and close time, and runs the recorded call with its real arguments twice: once on the current code, to check that the return value, events and written entries match what the chain recorded, and once with every member the transaction touched running the candidate. Both runs enforce Soroban authorization: the host verifies the signed authorization entries and consumes their nonces, so a candidate that demands a different authorization fails the transaction. Drydock compares the two runs like the calls above and reports where a failure started (for example `VM call trapped: UnreachableCodeReached, get_reserves` when a router swap fails inside a pair). When a replay on the current code does not match the chain, for example because an entry the transaction only read has changed since, the report lists what differs next to its verdict.

The host enforces mainnet's per-transaction CPU and memory limits, so a candidate that runs out of budget on some member's state is blocked on that member like any other failure. Drydock also records the metered CPU instructions and the fee soroban-sdk estimates for every call (without rent, which depends on how close each entry is to archival), and prints the range of changes over the whole fleet.

With `--verify`, every call on the current code is also sent to the RPC's `simulateTransaction`, and the report counts how many results match. When the two disagree, Drydock fetches the entries that call read once more. If they changed on the network after the fork (a pool that traded in the meantime, for example), the call is counted as moved; otherwise the mismatch is a warning.

The report also warns when the tag, its code or a member instance is archived or will be within about seven days, and when a call reads an archived entry that the network would restore for a fee.

The fleet manager contract (`contracts/fleet-manager`) deploys the members, owns their tag and upgrades it only after a separate checker key has approved that exact move. The approval covers the current code hash, the candidate hash, the SHA-256 of the Drydock report and a hash of the members the report rehearsed. The manager refuses it if those are not exactly the members on its list. An approval expires within one day of being signed, can be used once, and becomes void if a member joins or the tag moves first. The admin and the checker must be different addresses, and replacing the checker needs both of them to sign.

The manager stores the report's hash, and the verdict is read off chain: `drydock approve` refuses a blocked report before the checker signs. The report lists every call it made and the ledger it forked, so anyone with the saved fork, the scenario file and the candidate can run the rehearsal again.

Rolling a fleet back to earlier code follows the same path as any upgrade: rehearse the earlier Wasm against current state, approve the report and upgrade. An earlier build can fail once stored data or another contract has changed, as in our rollback rehearsal on [K2's debt tokens](#rolling-back-k2s-debt-tokens).

After an upgrade the manager keeps a release record (from, to, report hash, ledger) in contract storage, so anyone can look up which report was approved for the code a fleet runs. The web page reads that record from testnet and compares the stored hash with the SHA-256 of the report file it serves.

## The testnet run

The recorded run behind the web page is in `web/public/demo/`: `demo.json` with the addresses and transaction hashes, and one report and one saved fork per candidate. It was recorded by the `demo` workflow, which runs `./scripts/demo-testnet.sh` on a clean GitHub-hosted runner ([run 51668009952](https://github.com/zzunkie/drydock/actions/runs/51668009952), about four minutes).

| | On testnet |
|---|---|
| Fleet manager | [`CDH2GGQDVTDCIITUTKK6QXXBMCEWRC2PLORVS6FWETW7CAQGJMCNLDF7`](https://stellar.expert/explorer/testnet/contract/CDH2GGQDVTDCIITUTKK6QXXBMCEWRC2PLORVS6FWETW7CAQGJMCNLDF7) |
| Vault holding 100 | [`CCTJAGSTAA56BAGJRSHHXDRYBJLEKQAIIGNKYIG3UEBJBSGQBRGKGCL6`](https://stellar.expert/explorer/testnet/contract/CCTJAGSTAA56BAGJRSHHXDRYBJLEKQAIIGNKYIG3UEBJBSGQBRGKGCL6) |
| Vault holding 250 | [`CDJDDRTX76N7PPMJQSZM3J3KVSR63YDGQENSXUHZWLL4TGT3EIF4ZNIV`](https://stellar.expert/explorer/testnet/contract/CDJDDRTX76N7PPMJQSZM3J3KVSR63YDGQENSXUHZWLL4TGT3EIF4ZNIV) |
| Vault holding 1,000 | [`CBQDUL3EW2LRBDIKHMVN66ZMTNJXHU3QIVWAWGQFRLWRQOW7RHGGSH37`](https://stellar.expert/explorer/testnet/contract/CBQDUL3EW2LRBDIKHMVN66ZMTNJXHU3QIVWAWGQFRLWRQOW7RHGGSH37) |
| Approval of the `v2-compatible` report | [`69907953643504084f8d51547a595fc227d096cbcdd801e7f7dcec926816ba95`](https://stellar.expert/explorer/testnet/tx/69907953643504084f8d51547a595fc227d096cbcdd801e7f7dcec926816ba95) |
| Upgrade of all three vaults | [`46326a77c8e08f06e5971fa3937f9852d66bea12129f5cc1ff5ea1205fe537b3`](https://stellar.expert/explorer/testnet/tx/46326a77c8e08f06e5971fa3937f9852d66bea12129f5cc1ff5ea1205fe537b3) |

The unapproved upgrade to `v2-fee-regression` fails in simulation with `Error(Contract, #3)` and is never submitted. The manager's `release` function returns the report hash it stored with the upgrade; the web page compares it with the SHA-256 of `web/public/demo/v2-compatible.json`.

## Checking your own contracts

Install the CLI with `cargo install --locked --path crates/drydock` from a clone (or `cargo install --locked --git https://github.com/zzunkie/drydock drydock`).

```sh
# pass --rpc for mainnet; the default is testnet
drydock check --rpc https://mainnet.sorobanrpc.com --member <contract> --member <contract> --candidate target/new.wasm
drydock check --rpc https://mainnet.sorobanrpc.com --manager <fleet manager> --tag stable --candidate target/new.wasm --scenarios drydock.toml --verify
```

Exit code 0 means pass (or warnings only), 1 means blocked, 2 means the check could not run or compared nothing. When the report passes, the checker approves it on the fleet manager. `drydock approve` refuses a blocked report or one that did not cover the manager's member list, hashes the report file and submits the approval through Stellar CLI:

```sh
drydock approve --network <network> --report drydock-report.json --source <checker identity>
stellar contract invoke --network <network> --id <fleet manager> --source <admin> -- upgrade --tag stable --to <candidate hash>
```

The same check runs on pull requests as a GitHub Action. It writes the verdict and a findings table to the job summary, uploads the report and the fork, and fails the job on a blocked report:

```yaml
- uses: zzunkie/drydock@v0.3.1
  with:
    candidate: target/wasm32v1-none/release/pool.wasm
    manager: C...        # members: C... C... adds contracts, or works without a manager
    tag: stable
    rpc: https://mainnet.sorobanrpc.com   # the default is testnet
    scenarios: drydock.toml
    replay: 200          # also replay the fleet's latest 200 transactions
```

`.github/workflows/rehearse.yml` runs it against the testnet demo fleet with three candidates and checks the verdicts.

## Status

All code in this repository was written during Stellar Hacks: Full Orbit, except Soroswap's pair source, which the two patches in `examples/soroswap` modify.

Tested by the `ci` workflow on every push, without a network:

- rehearsal of fleet members and standalone contracts, comparing results, authorizations, events, stored data and metered cost; archival warnings
- replay of three mainnet transactions, one of them with a signed authorization entry
- the fleet manager's approvals, checker replacement, release records and TTL extension, and that returning to earlier code needs an approval
- a report that leaves members out, a rehearsal that compares nothing and a stored value that changes only its type

Run on GitHub-hosted runners by separate workflows:

- `rehearse`, on pull requests and when the code changes: the GitHub Action against the live testnet fleet, with `--verify`
- `demo`, by hand: the whole testnet flow, including `drydock approve` and the fleet upgrade
- `soroswap`, by hand: the mainnet rehearsal of all 232 pairs with its transactions
- `aquarius`, by hand: the mainnet rehearsal of 32 Aquarius pools
- `k2-rollback`, by hand: the mainnet rehearsal of five K2 debt tokens
- `replay`, on pull requests that change the CLI: the recorded Soroswap rehearsals again, from their saved forks

Mocked or approximated:

- Calls Drydock makes itself (the zero-argument functions and scenario calls) run with mocked authorizations, recorded to compare which addresses had to sign. `--replay` and `--tx` verify signed authorization entries.
- Replay covers transactions that call a contract; uploads and deployments are skipped. Entries that a transaction only read come from the fork, and a long run reads them from several ledgers.
- Fee estimates use the mainnet fee settings built into soroban-sdk 30 and exclude rent.

## Layout

```
crates/drydock            the CLI and rehearsal engine
contracts/fleet-manager   CAP-85 tag owner with checker-gated upgrades and release records
contracts/demo-vault      vault with six upgrade candidates behind cargo features
examples/                 scenario file for the demo vault, mainnet rehearsals of Soroswap, Aquarius and K2, count of mainnet fleets
scripts/                  contract build, testnet demo, copy of the demo run into web/, verify.sh
web/                      static page: recorded rehearsals, live read of a fleet
action.yml                GitHub Action
```

## License

Drydock's own code is under Apache-2.0. The two pair builds in `examples/soroswap/recorded/` are modified from [soroswap/core](https://github.com/soroswap/core) (Apache-2.0), and the two patches in `examples/soroswap/` contain all the changes. The saved forks and the test fixture hold public mainnet ledger entries, including the deployed code of other projects' contracts; that code stays under each project's terms.
