# Soroswap pairs on mainnet

Soroswap's factory on mainnet (`CA4HEQTL2WPEUYKYKCDOHCDNIV4QHNJ7EL4J4NQ6VADP7SYHVRYZ7AW2`) has created 232 pair contracts, and all of them run the same Wasm. The scripts here rehearse upgrade candidates of that pair contract against every one of them, reading mainnet through a public RPC.

| File | What it is |
|---|---|
| `pairs.txt` | the 232 pair addresses, from `list-pairs.sh` |
| `list-pairs.sh` | reads `all_pairs_length` and every `all_pairs(n)` from the factory through `simulateTransaction` |
| `rehearse.sh` | rehearses a candidate (default: the Wasm the pairs run now) against all 232 pairs with `--verify` |
| `build-candidates.sh` | builds two candidates from Soroswap's public source with the two patches below |
| `port-sdk30.patch` | the pair ported from soroban-sdk 20.2 to 30.1 with its storage layout unchanged, plus `overflow-checks = true` in the release profile, which Stellar CLI 30 requires |
| `contracttype-keys.patch` | on top of the port, the pair's `DataKey` rewritten as a `#[contracttype]` enum |

`recorded/` holds the report, the saved fork and the job-summary Markdown of each run from [run 50541484249](https://github.com/zzunkie/drydock/actions/runs/50541484249), forked at mainnet ledgers 66,084,827 to 66,085,113:

| Run | Candidate Wasm | Verdict | Pairs pass / warn / block | Calls matching `simulateTransaction` |
|---|---|---|---|---|
| `current` | `18051456…` (deployed) | WARN | 198 / 34 / 0 | 2,320 of 2,320 |
| `sdk30` | `ac8aabb5…` | WARN | 198 / 34 / 0 | 2,317 of 2,320 (3 read reserves that changed after the fork) |
| `sdk30-contracttype` | `5738f659…` | BLOCK | 0 / 0 / 232 | 2,320 of 2,320 |

The 34 warnings in every run are archival warnings. Those pairs read an archived entry, which the network restores as part of the transaction for an extra fee. Any run replays offline from its saved fork.

```sh
./examples/soroswap/build-candidates.sh
REPLAY=examples/soroswap/recorded/sdk30.fork.json CANDIDATE=.drydock/soroswap/pair-sdk30.wasm \
  NAME=sdk30-replay ./examples/soroswap/rehearse.sh
```

A build on another machine can produce a Wasm with a different hash and slightly different instruction counts. The candidates built on macOS have different hashes, and replaying all 232 pairs with them gave the same verdict and findings on every pair as the recorded runs, apart from the three `--verify` notes that need the network.

## Reproduce

```sh
./examples/soroswap/rehearse.sh                     # the current code against itself
./examples/soroswap/build-candidates.sh             # needs git and the wasm32v1-none target
CANDIDATE=.drydock/soroswap/pair-sdk30.wasm ./examples/soroswap/rehearse.sh
CANDIDATE=.drydock/soroswap/pair-sdk30-contracttype.wasm ./examples/soroswap/rehearse.sh
```

`RPC=<url>` makes `rehearse.sh` use another endpoint. https://mainnet.sorobanrpc.com, https://soroban-rpc.mainnet.stellar.gateway.fm and https://rpc.lightsail.network accepted requests without a key when we ran this.
