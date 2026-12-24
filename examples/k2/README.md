# Rolling back K2's debt tokens

K2 is a lending protocol on Stellar mainnet. Each asset has a debt token contract that asks K2's lending pool for the asset's borrow index. This directory holds a read-only rehearsal of rolling five of those tokens back to the build they ran before December 19, 2026, while their pool stays on its upgraded code. The state comes from public RPC. Drydock is not affiliated with K2.

On December 19, 2026, K2 upgraded the lending pool `CCTUJZLYFAW7ZNQD2SXMUZIHBUUJJICYRKWLZJ6SK6TGNAWNXOJIV6J7` and its five debt tokens in two transactions:

| Ledger | Time (UTC) | Transaction | Contracts upgraded |
|---|---|---|---|
| 66,073,128 | 05:10:02 | [`0cbddd5f…`](https://stellar.expert/explorer/public/tx/0cbddd5f9c9fff1d79fe7e0cb92408f995dc94e7d2d436604b84c8c68c1b296a) | the pool and one debt token |
| 66,073,133 | 05:10:27 | [`c7229335…`](https://stellar.expert/explorer/public/tx/c72293357b6076fa60fbcf7f9dc3e41d8cb54adb4c7f411cf421f518c0e64512) | the other four debt tokens |

`tokens.txt` lists the five tokens. `recorded/` holds the gzipped reports and job summaries from [run 51666535178](https://github.com/zzunkie/drydock/actions/runs/51666535178), forked at ledger 66,170,963 (`current`) and ledger 66,170,971 (`previous`), and the saved fork of `previous`. `txs.txt` lists the four transactions found through the tokens' events in the days that public RPC keeps.

| Run | Candidate Wasm | Tokens blocked | Transactions blocked | Calls matching `simulateTransaction` | Transactions matching the chain on the current code |
|---|---|---|---|---|---|
| `current` | `67c0f481…`, the code the tokens run now, as a control | 0 of 5 | 0 of 4 | 59 of 65 | 2 of 4 |
| `previous` | `b4f4256c…`, the build they ran before the December 19 upgrade | 5 of 5 | 2 of 4 | 58 of 65 | 2 of 4 |

On `previous`, `get_borrow_index()` and `total_supply()` fail on every token with `Error(Contract, #10)`. That build calls `get_reserve_indices` on the pool, and the pool's current code, `bbf14195…`, has no such function. The current token build calls `get_debt_token_borrow_index` instead. The two token builds have the same 34 functions with the same signatures, so the report lists no interface change.

From ledger 66,073,128 to 66,073,133, the four tokens in the second transaction ran `b4f4256c…` with the upgraded pool, the pair of builds that `previous` rehearses. The pool and the five tokens emitted no events other than those of the two upgrades between ledgers 66,071,000 and 66,075,000.

The two blocked transactions are repayments, which succeed on the previous build but store a different value in the token. In the replay, the other two (a borrow and a liquidation) fail on the current code as well, with the pool's `PriceOracleInvocationFailed`, so Drydock does not count them against the candidate. The calls that did not match the network are `get_borrow_index()` and `total_supply()`. Their values grow with time, and RPC simulated them a few ledgers later.

`scripts/verify.sh` downloads the previous build, checks its hash and rehearses it again offline from the saved fork. To run both builds on today's state, start the `k2-rollback` workflow.
