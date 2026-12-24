# Rehearsal on 32 of Aquarius's mainnet pools

Aquarius's pools can be upgraded in place, and StellarIndex [recorded](https://github.com/Stellar-Index/StellarIndex/blob/main/docs/operations/wasm-audits/aquarius.md) such an upgrade in early December 2026. This directory holds a read-only rehearsal of three builds on 32 of its constant product pools, with state from public RPC. Aquarius is not a user or partner of Drydock.

`pools.txt` lists the 32 pools: those on Aquarius's current constant product build that appear in the fork in `examples/soroswap/recorded/`, because Soroswap's recorded transactions went through them.

`recorded/` holds the gzipped report and the job summary of each run from [run 51658497107](https://github.com/zzunkie/drydock/actions/runs/51658497107), forked at mainnet ledgers 66,170,285 (`current`), 66,170,334 (`previous`) and 66,170,395 (`key-rename`), and the fork of the last one. `txs.txt` lists the 200 transactions, from ledger 66,169,234 to 66,170,309. They reach 23 of the pools: 57 call a pool directly, and the others enter through 16 other contracts, most of them routers and trading contracts.

| Run | Candidate Wasm | Pools pass / warn / block | Transactions pass / block | Calls matching `simulateTransaction` | Transactions matching the chain on the current code |
|---|---|---|---|---|---|
| `current` | `ba2e2579…`, the code the pools run now | 23 / 9 / 0 | 200 / 0 | 881 of 896 | 186 of 200 |
| `previous` | `d691135a…`, the build they ran before the early December upgrade | 24 / 8 / 0 | 200 / 0 | 870 of 896 | 186 of 200 |
| `key-rename` | `7d7f7020…`, our test: `ba2e2579…` with the storage key `ReserveA` renamed to `ReserveX` | 0 / 0 / 32 | 0 / 200 | 878 of 896 | 185 of 200 |

On `key-rename`, `get_reserves()` fails on every pool. Of the 200 transactions, 192 fail and the other 8 succeed with a different result.

In `current`, 15 of the 896 calls did not match the network. Five read an entry that changed on the network after the fork. Nine are `get_total_accumulated_reward()`, which grows with time, and the network answered a few ledgers later; for one more the RPC returned an error. Those ten calls are on the nine pools that carry a warning in the table. The other runs differ for the same reasons.

`scripts/verify.sh` makes the `key-rename` candidate from the pools' own Wasm in the saved fork and rehearses it offline:

```sh
./scripts/verify.sh
```

To run all three builds again on today's state, start the `aquarius` workflow. It fetches the two published builds from the ledger by hash and stops if a pool no longer runs the current one.
