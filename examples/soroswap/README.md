# Soroswap pairs on mainnet

Soroswap's factory on mainnet (`CA4HEQTL2WPEUYKYKCDOHCDNIV4QHNJ7EL4J4NQ6VADP7SYHVRYZ7AW2`) has created 232 pair contracts, and all of them run the same Wasm. This directory rehearses upgrade candidates of that pair contract against every one of them. Nothing is signed or sent: Drydock only reads mainnet through a public RPC.

| File | What it is |
|---|---|
| `pairs.txt` | the 232 pair addresses, from `list-pairs.sh` |
| `list-pairs.sh` | asks the factory for `all_pairs_length` and every `all_pairs(n)`, simulated |
| `rehearse.sh` | rehearses a candidate (default: the Wasm the pairs run now) against all 232 pairs with `--verify` |
| `build-candidates.sh` | builds two candidates from Soroswap's public source with the two patches below |
| `port-sdk30.patch` | the pair ported from soroban-sdk 20.2 to 30.1 with its storage layout unchanged, plus `overflow-checks = true` in the release profile, which Stellar CLI 30 requires |
| `contracttype-keys.patch` | on top of the port, the pair's `DataKey` rewritten as a `#[contracttype]` enum |

TODO-RESULTS

## Reproduce

```sh
./examples/soroswap/rehearse.sh                     # the current code against itself
./examples/soroswap/build-candidates.sh             # needs git and the wasm32v1-none target
CANDIDATE=.drydock/soroswap/pair-sdk30.wasm ./examples/soroswap/rehearse.sh
CANDIDATE=.drydock/soroswap/pair-sdk30-contracttype.wasm ./examples/soroswap/rehearse.sh
```

`RPC` sets another endpoint. https://mainnet.sorobanrpc.com, https://soroban-rpc.mainnet.stellar.gateway.fm and https://rpc.lightsail.network answered without a key when we ran this.
