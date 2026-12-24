### Drydock: WARN (0 of 5 members blocked, 0 of 4 replayed transactions blocked)

Candidate `67c0f4819a9044d3` rehearsed against `67c0f4819a9044d3` on 5 member(s). State forked from https://mainnet.sorobanrpc.com at ledger 66170963.
The two contract specs are identical, so a spec diff would report no change.
Calls: `decimals()`, `get_admin()`, `get_borrow_index()`, `get_borrowed_asset()`, `get_incentives_contract()`, `get_incentives_history()`, `get_pending_admin()`, `get_pool_address()`, `name()`, `scaled_total_supply()`, `symbol()`, `total_supply()`, `version()`
Fidelity: 59 of 65 calls on the current code match the network's own `simulateTransaction`; 6 disagree, see the warnings.
Cost: over 60 calls that succeed on both, the candidate needs the same CPU instructions and estimated fees.
Transactions: 4 transaction(s) from the fleet's traffic, each replayed on the ledger state it saw; on the current code 2 of 4 give the result, events and ledger entries the chain recorded.
Cost: over 2 replayed transactions that succeed on both, the candidate needs the same CPU instructions and estimated fees.


| Member | Verdict | Findings |
|---|---|---|
| `CADGKV…CSNH` | WARN | 1 |
| `CAVFE3…IHXV` | WARN | 3 |
| `CBN4GD…UQG6` | WARN | 2 |
| `CC3OKG…H7QG` | WARN | 3 |
| `CDXC53…J66X` | WARN | 2 |

<details><summary><code>CADGKVZKBNLPKFIWDWTRSQAPBWH77H2OPJIF3WGVL7VADVLCXDZ5CSNH</code> WARN</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| WARN | `get_pending_admin()` | call fails on the current code too, so it says nothing about the candidate | `Error(Contract, #7)` | `Error(Contract, #7)` |

</details>

<details><summary><code>CAVFE34MWBIXT4AOFXPTI7U7JTLPHKG4YWDDMRXVJOIZKG6HFJW3IHXV</code> WARN</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| WARN | `get_borrow_index()` | the fork and the network's own simulation (ledger 66170964) disagree on the current code | `1192833839450290408155750603` | `1192833992639574254276037312` |
| WARN | `get_pending_admin()` | call fails on the current code too, so it says nothing about the candidate | `Error(Contract, #7)` | `Error(Contract, #7)` |
| WARN | `total_supply()` | the fork and the network's own simulation (ledger 66170964) disagree on the current code | `47613133` | `47613139` |

</details>

<details><summary><code>CBN4GDHRJN7AIARTSTUD3OK7IOCU5V6HTSOTVARFUA5KVE7XSNBZUQG6</code> WARN</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| WARN | `get_borrow_index()` | the fork and the network's own simulation (ledger 66170965) disagree on the current code | `1003799825351457270009182065` | `1003799828978700735751816905` |
| WARN | `get_pending_admin()` | call fails on the current code too, so it says nothing about the candidate | `Error(Contract, #7)` | `Error(Contract, #7)` |

</details>

<details><summary><code>CC3OKG4VDLGFBS7V6UTSJVP3YL3A4OLV63EMTNUU3MQ2AOAU4M65H7QG</code> WARN</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| WARN | `get_borrow_index()` | the fork and the network's own simulation (ledger 66170966) disagree on the current code | `1002868537506450227818475499` | `1002868539914096108118720220` |
| WARN | `get_pending_admin()` | call fails on the current code too, so it says nothing about the candidate | `Error(Contract, #7)` | `Error(Contract, #7)` |
| WARN | `total_supply()` | the fork and the network's own simulation (ledger 66170967) disagree on the current code | `414997247` | `414997248` |

</details>

<details><summary><code>CDXC537SKWWUTOFOPP53IF6K55AEEJQYXWSVJLK222BDO2YDNKILJ66X</code> WARN</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| WARN | `get_borrow_index()` | the fork and the network's own simulation (ledger 66170969) disagree on the current code | `1006225695249253765400355079` | `1006225714393261463762398532` |
| WARN | `get_pending_admin()` | call fails on the current code too, so it says nothing about the candidate | `Error(Contract, #7)` | `Error(Contract, #7)` |

</details>

| Transaction | Ledger | Call | Verdict | Findings |
|---|---|---|---|---|
| `227c7e…ae7b` | 66141219 | `CCTUJZ…V6J7` borrow | WARN | current code differs from the chain: fails on the current code: Error(Contract, #17); emits 0 event(s) that differ from the 5 the chain recorded; leaves 7 ledger entries different from the chain's (GASFO7SBIOJ2CZK6FC24NV5NPY4NRZXHFO24BNCLWIJUZ262OQGPOWRA account, CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA Persistent:[Balance, CDTHJR27QWKAPCFTZWKP7GTX3RZO7HACVAC2KLCW2RENCMOCI35ORU5K], CCHRZE2K5TCERZLDO5IXDUWUKLRPVE72DI3TDF2RP6EQKEW6BNOMQRMU Persistent:[ValidatedPriceData, [Stellar, CCCRWH6Q3FNP3I2I57BDLM5AFAT7O6OF6GKQOC6SSJNDAVRZ57SPHGU2]], CCTUJZLYFAW7ZNQD2SXMUZIHBUUJJICYRKWLZJ6SK6TGNAWNXOJIV6J7 Persistent:[RDATA, CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA], CCTUJZLYFAW7ZNQD2SXMUZIHBUUJJICYRKWLZJ6SK6TGNAWNXOJIV6J7 Persistent:[UCONFIG, GASFO7SBIOJ2CZK6FC24NV5NPY4NRZXHFO24BNCLWIJUZ262OQGPOWRA], CC3OKG4VDLGFBS7V6UTSJVP3YL3A4OLV63EMTNUU3MQ2AOAU4M65H7QG Persistent:[Debt, GASFO7SBIOJ2CZK6FC24NV5NPY4NRZXHFO24BNCLWIJUZ262OQGPOWRA], CC3OKG4VDLGFBS7V6UTSJVP3YL3A4OLV63EMTNUU3MQ2AOAU4M65H7QG instance)<br>call fails on the current code too, so it says nothing about the candidate: `Error(Contract, #17)` -> `Error(Contract, #17)` |
| `4253f9…97d8` | 66142048 | `CCTUJZ…V6J7` liquidation_call | WARN | current code differs from the chain: fails on the current code: Error(Contract, #17); emits 0 event(s) that differ from the 13 the chain recorded; leaves 16 ledger entries different from the chain's (GCYSGRXUID6P5DVVQ2WX4R5XGBWTENY3YLGQIYAWDF6TKQ3XI33PCMAL account, GCYSGRXUID6P5DVVQ2WX4R5XGBWTENY3YLGQIYAWDF6TKQ3XI33PCMAL trustline PYUSD:GDQE7IXJ4HUHV6RQHIUPRJSEZE4DRS5WY577O2FY6YQ5LVWZ7JZTU2V5, CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA Temporary:[Allowance, {from: GCYSGRXUID6P5DVVQ2WX4R5XGBWTENY3YLGQIYAWDF6TKQ3XI33PCMAL, spender: CCTUJZLYFAW7ZNQD2SXMUZIHBUUJJICYRKWLZJ6SK6TGNAWNXOJIV6J7}], CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA Persistent:[Balance, CDTHJR27QWKAPCFTZWKP7GTX3RZO7HACVAC2KLCW2RENCMOCI35ORU5K], CA7ELGRS4FNCYJPRZSNLF7NDD6VVOFZKFKMY56VVSG3RMNYTFQNNFUTD Persistent:[Balance, GASFO7SBIOJ2CZK6FC24NV5NPY4NRZXHFO24BNCLWIJUZ262OQGPOWRA], CA7ELGRS4FNCYJPRZSNLF7NDD6VVOFZKFKMY56VVSG3RMNYTFQNNFUTD instance, CCCRWH6Q3FNP3I2I57BDLM5AFAT7O6OF6GKQOC6SSJNDAVRZ57SPHGU2 Persistent:[Balance, CA7ELGRS4FNCYJPRZSNLF7NDD6VVOFZKFKMY56VVSG3RMNYTFQNNFUTD], CCCRWH6Q3FNP3I2I57BDLM5AFAT7O6OF6GKQOC6SSJNDAVRZ57SPHGU2 Persistent:[Balance, CCQ4J5VLQHM2ORP4K7GBVAJJPK5SGG23DH4RD7QEHAZDHTN7JNESNXKZ], CCHRZE2K5TCERZLDO5IXDUWUKLRPVE72DI3TDF2RP6EQKEW6BNOMQRMU Persistent:[ValidatedPriceData, [Stellar, CCCRWH6Q3FNP3I2I57BDLM5AFAT7O6OF6GKQOC6SSJNDAVRZ57SPHGU2]], CCTUJZLYFAW7ZNQD2SXMUZIHBUUJJICYRKWLZJ6SK6TGNAWNXOJIV6J7 Temporary:[LIQMINCF, GASFO7SBIOJ2CZK6FC24NV5NPY4NRZXHFO24BNCLWIJUZ262OQGPOWRA, CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA], CCTUJZLYFAW7ZNQD2SXMUZIHBUUJJICYRKWLZJ6SK6TGNAWNXOJIV6J7 Persistent:[RDATA, CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA], CCTUJZLYFAW7ZNQD2SXMUZIHBUUJJICYRKWLZJ6SK6TGNAWNXOJIV6J7 Persistent:[RDATA, CCCRWH6Q3FNP3I2I57BDLM5AFAT7O6OF6GKQOC6SSJNDAVRZ57SPHGU2], CCTUJZLYFAW7ZNQD2SXMUZIHBUUJJICYRKWLZJ6SK6TGNAWNXOJIV6J7 Temporary:[RLQTX, GASFO7SBIOJ2CZK6FC24NV5NPY4NRZXHFO24BNCLWIJUZ262OQGPOWRA, CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA], CCTUJZLYFAW7ZNQD2SXMUZIHBUUJJICYRKWLZJ6SK6TGNAWNXOJIV6J7 Persistent:[UCONFIG, GASFO7SBIOJ2CZK6FC24NV5NPY4NRZXHFO24BNCLWIJUZ262OQGPOWRA], CC3OKG4VDLGFBS7V6UTSJVP3YL3A4OLV63EMTNUU3MQ2AOAU4M65H7QG Persistent:[Debt, GASFO7SBIOJ2CZK6FC24NV5NPY4NRZXHFO24BNCLWIJUZ262OQGPOWRA], CC3OKG4VDLGFBS7V6UTSJVP3YL3A4OLV63EMTNUU3MQ2AOAU4M65H7QG instance)<br>call fails on the current code too, so it says nothing about the candidate: `Error(Contract, #17)` -> `Error(Contract, #17)` |
