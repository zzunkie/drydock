# Stress test on Soroswap's mainnet pairs

The deployed pairs have no upgrade function, and neither does the factory that created them, so no candidate here can be deployed to them. They serve as 232 live states on one Wasm with a day of real transactions. Soroswap is not a user or partner of Drydock.

Soroswap's factory on mainnet (`CA4HEQTL2WPEUYKYKCDOHCDNIV4QHNJ7EL4J4NQ6VADP7SYHVRYZ7AW2`) has created 232 pair contracts, and all of them run the same Wasm. The scripts in this directory rehearse upgrade candidates of that pair contract against all 232 pairs over a public mainnet RPC, and replay the pairs' transactions from the day before the fork.

| File | What it is |
|---|---|
| `pairs.txt` | the 232 pair addresses, from `list-pairs.sh` |
| `list-pairs.sh` | reads `all_pairs_length` and every `all_pairs(n)` from the factory through `simulateTransaction` |
| `rehearse.sh` | rehearses a candidate (default: the Wasm the pairs run now) against all 232 pairs with `--verify`, and replays every successful transaction that touched a pair in the last day |
| `build-candidates.sh` | builds two candidates from Soroswap's public source with the two patches below |
| `port-sdk30.patch` | the pair ported from soroban-sdk 20.2 to 30.1 with its storage layout unchanged, plus `overflow-checks = true` in the release profile, which Stellar CLI 30 requires |
| `contracttype-keys.patch` | on top of the port, the pair's `DataKey` rewritten as a `#[contracttype]` enum |
| `publish.sh` | summarizes the recorded runs for the web page (`web/public/mainnet/soroswap.json`) |

`recorded/` holds the gzipped report, the gzipped fork and the job-summary Markdown of each run from [run 50555106205](https://github.com/zzunkie/drydock/actions/runs/50555106205), forked at mainnet ledgers 66,086,486 (`current`), 66,086,652 (`sdk30`) and 66,086,815 (`sdk30-contracttype`). `txs.txt` lists the 334 transactions the `current` run found, from ledger 66,069,410 to 66,086,091; the other two runs replay the same list. `pair-sdk30.wasm` and `pair-sdk30-contracttype.wasm` are the two candidates that run built with `build-candidates.sh` from Soroswap's source at commit `2adfed2e30cdc37a9d783509be3f89c84b7a1186` (Apache-2.0).

| Run | Candidate Wasm | Verdict | Pairs pass / warn / block | Calls matching `simulateTransaction` | Transactions pass / block | Transactions matching the chain on the deployed code |
|---|---|---|---|---|---|---|
| `current` | `18051456…` (deployed) | WARN | 198 / 34 / 0 | 2,320 of 2,320 | 334 / 0 | 297 of 334 |
| `sdk30` | `ac8aabb5…` | WARN | 198 / 34 / 0 | 2,320 of 2,320 | 334 / 0 | 299 of 334 |
| `sdk30-contracttype` | `5738f659…` | BLOCK | 0 / 0 / 232 | 2,320 of 2,320 | 0 / 334 | 299 of 334 |

The 34 warnings in `current` and `sdk30` are archival warnings on pairs whose calls read an archived entry, which adds a restoration fee to the transaction that touches it.

The transactions called 21 contracts: Soroswap's router (`swap_exact_tokens_for_tokens`, `add_liquidity`), routing contracts (`execute_route`, `swap_exact_in`) and trading contracts such as `CD5D72…NFAVG`, whose `t` function 216 of them called. Together they touched 54 pairs, and 61 transactions touched more than one pair. Each transaction is replayed at its original ledger sequence and close time, with the entries it changed restored from its metadata and the signatures it carried. Every run also replays each transaction on the deployed code against its own fork, which is why the last column reads 297 in `current` and 299 in the two runs forked later. When that replay does not match the chain, the report lists the entries that differ. Entries a transaction only read come from the fork, and in 21 of the 37 transactions in `current` the differing entries include ticks of `CBBMQB…IBUCV`, a pool outside Soroswap.

On `sdk30-contracttype`, 309 transactions fail inside a pair's `get_reserves()` (`VM call trapped: UnreachableCodeReached`), 7 inside `token_0()`, 4 end with the called contract's own error code, and 14 calls to two trading contracts (`ss`) still succeed but return a different result.

Any run replays offline from its saved fork:

```sh
REPLAY=examples/soroswap/recorded/sdk30.fork.json.gz TX_FILE=examples/soroswap/recorded/txs.txt \
  CANDIDATE=examples/soroswap/recorded/pair-sdk30.wasm NAME=sdk30-replay ./examples/soroswap/rehearse.sh
```

The `replay` workflow does this for all three runs and compares every verdict with the recorded one.

Candidates built on another machine can have a different Wasm hash and slightly different instruction counts; with candidates built on macOS, an offline replay of all 232 pairs gave the same verdicts and findings as the recorded runs.

## Reproduce

```sh
./examples/soroswap/rehearse.sh                     # the current code against itself
jq -r '.transactions[].hash' .drydock/soroswap/current.json > .drydock/soroswap/txs.txt
./examples/soroswap/build-candidates.sh             # needs git and the wasm32v1-none target
CANDIDATE=.drydock/soroswap/pair-sdk30.wasm TX_FILE=.drydock/soroswap/txs.txt ./examples/soroswap/rehearse.sh
CANDIDATE=.drydock/soroswap/pair-sdk30-contracttype.wasm TX_FILE=.drydock/soroswap/txs.txt ./examples/soroswap/rehearse.sh
```

`TX_FILE` replays the transactions listed in a file (one hash per line) instead of looking up the last day's, so every candidate runs on the same traffic; the `jq` line above writes that file from the first run. `TXS=0` skips the replay, and `RPC=<url>` sets another endpoint. In December 2026, https://mainnet.sorobanrpc.com, https://soroban-rpc.mainnet.stellar.gateway.fm and https://rpc.lightsail.network accepted requests without a key; public RPC keeps about seven days of transactions, so the ones in `recorded/txs.txt` have to be replayed from a saved fork with `REPLAY`; a live run warns that it could not find them.
