# Rolling back K2's debt tokens

K2 is a lending protocol on Stellar mainnet. Each asset it lends has a debt token contract, and the token asks K2's lending pool for the asset's borrow index. This directory holds a read-only rehearsal of returning five of those tokens to the build they ran before, with state from public RPC. K2 is not a user or partner of Drydock.

On December 19, 2026, K2 moved the pool of these five tokens, `CCTUJZLYFAW7ZNQD2SXMUZIHBUUJJICYRKWLZJ6SK6TGNAWNXOJIV6J7`, and the tokens to new builds in two transactions:

| Ledger | Time (UTC) | Transaction | Moved to new code |
|---|---|---|---|
| 66,073,128 | 05:10:02 | [`0cbddd5f…`](https://stellar.expert/explorer/public/tx/0cbddd5f9c9fff1d79fe7e0cb92408f995dc94e7d2d436604b84c8c68c1b296a) | the pool and one debt token |
| 66,073,133 | 05:10:27 | [`c7229335…`](https://stellar.expert/explorer/public/tx/c72293357b6076fa60fbcf7f9dc3e41d8cb54adb4c7f411cf421f518c0e64512) | the other four debt tokens |

`tokens.txt` lists the five tokens. `recorded/` holds the gzipped reports and job summaries of [run 51666535178](https://github.com/zzunkie/drydock/actions/runs/51666535178), forked at ledgers 66,170,963 (`current`) and 66,170,971 (`previous`), and the fork of the second one. `txs.txt` lists the four transactions found through the tokens' events, as far back as public RPC kept them.

| Run | Candidate Wasm | Tokens blocked | Transactions blocked | Calls matching `simulateTransaction` | Transactions matching the chain on the current code |
|---|---|---|---|---|---|
| `current` | `67c0f481…`, the code the tokens run now, as a control | 0 of 5 | 0 of 4 | 59 of 65 | 2 of 4 |
| `previous` | `b4f4256c…`, the build they ran until December 19 | 5 of 5 | 2 of 4 | 58 of 65 | 2 of 4 |

On `previous`, `get_borrow_index()` and `total_supply()` fail on every token with `Error(Contract, #10)`. That build calls `get_reserve_indices` on the pool, and the pool's current code, `bbf14195…`, has no such function. The current token build calls `get_debt_token_borrow_index` instead. The two token builds have the same 34 functions with the same signatures, so the report lists no interface change.

The four tokens in the second transaction ran the previous build against the new pool from ledger 66,073,128 to 66,073,133. That is the combination `previous` rehearses. From ledger 66,071,000 to 66,075,000 the pool and the five tokens emitted no events other than those of the two upgrade transactions.

The two blocked transactions are repayments. They succeed on the previous build but store a different value in the token. The other two, a borrow and a liquidation, fail on the current code too, with the pool's `PriceOracleInvocationFailed`, so they say nothing about the candidate. The calls that did not match the network are `get_borrow_index()` and `total_supply()`, which grow with time, and the network answered a few ledgers later.

`scripts/verify.sh` downloads the previous build, checks its hash and rehearses it again offline from the saved fork. To run both builds on today's state, start the `k2-rollback` workflow.
