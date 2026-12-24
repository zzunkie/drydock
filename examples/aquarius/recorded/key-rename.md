### Drydock: BLOCK (32 of 32 members blocked, 200 of 200 replayed transactions blocked)

Candidate `7d7f7020263a3975` rehearsed against `ba2e2579b70bb3bf` on 32 member(s). State forked from https://mainnet.sorobanrpc.com at ledger 66170395.
The two contract specs are identical, so a spec diff would report no change.
Calls: `backfill_plane_data()`, `contract_name()`, `gauges_get_reward_configs()`, `get_emergency_mode()`, `get_fee_fraction()`, `get_gauges()`, `get_info()`, `get_is_killed_claim()`, `get_is_killed_deposit()`, `get_is_killed_swap()`, `get_pools_plane()`, `get_privileged_addrs()`, `get_protocol_fee_fraction()`, `get_protocol_fees()`, `get_reserved_other_rid_balance()`, `get_reserves()`, `get_reward_destination()`, `get_tokens()`, `get_total_accumulated_reward()`, `get_total_claimed_reward()`, `get_total_configured_reward()`, `get_total_excluded_shares()`, `get_total_outstanding_reward()`, `get_total_shares()`, `get_unused_reward()`, `pool_type()`, `share_id()`, `version()`
Fidelity: 878 of 896 calls on the current code match the network's own `simulateTransaction`; 4 more read entries that changed on the network after the fork; 14 disagree, see the warnings.
Cost: over 810 calls that succeed on both, the candidate's CPU instructions change by 0.0% to +0.1% each and its estimated fee without rent by 0 to +1 stroops.
Transactions: 200 transaction(s) from the fleet's traffic, each replayed on the ledger state it saw; on the current code 185 of 200 give the result, events and ledger entries the chain recorded.
Cost: over 8 replayed transactions that succeed on both, the candidate's CPU instructions change by -53.1% to -10.6% each and its estimated fee without rent by -106509 to -20593 stroops.


| Member | Verdict | Findings |
|---|---|---|
| `CA5RME…C7VI` | BLOCK | 2 |
| `CA6GAF…SC4O` | BLOCK | 4 |
| `CA6PUJ…CJBE` | BLOCK | 3 |
| `CAB6MI…QVYE` | BLOCK | 4 |
| `CAC3AU…NGZB` | BLOCK | 3 |
| `CAEG2C…E544` | BLOCK | 2 |
| `CAF63C…M5WT` | BLOCK | 5 |
| `CAMPG4…PQCL` | BLOCK | 4 |
| `CAQENB…UJGU` | BLOCK | 5 |
| `CAUCGD…WWWB` | BLOCK | 4 |
| `CAVQB5…SZV2` | BLOCK | 4 |
| `CAZNEW…P5IE` | BLOCK | 2 |
| `CB37QM…OK4E` | BLOCK | 3 |
| `CB6R77…MOWB` | BLOCK | 2 |
| `CB7FKG…E2YV` | BLOCK | 2 |
| `CBDRLP…QRZ6` | BLOCK | 2 |
| `CBTJFB…ES3O` | BLOCK | 2 |
| `CBW7MX…I2O6` | BLOCK | 4 |
| `CBXCEL…OJYP` | BLOCK | 2 |
| `CCGYZE…YH73` | BLOCK | 2 |
| `CCKGQS…L2AD` | BLOCK | 3 |
| `CCLGEO…ITCQ` | BLOCK | 3 |
| `CCX2TY…2MIA` | BLOCK | 2 |
| `CCX7MK…XUL2` | BLOCK | 4 |
| `CCY2PX…IFWV` | BLOCK | 5 |
| `CD2O2B…P5F6` | BLOCK | 5 |
| `CD3XIX…UKWL` | BLOCK | 2 |
| `CD65ER…KGIY` | BLOCK | 3 |
| `CDE57N…X2HC` | BLOCK | 5 |
| `CDFNPM…GV2V` | BLOCK | 2 |
| `CDPBOI…3W54` | BLOCK | 3 |
| `CDTBY6…IVUR` | BLOCK | 2 |

<details><summary><code>CA5RMECXLL2QUL5VHYHLYZNDYZ5QOWU5JS6VFJE6636YOX6ADZOWC7VI</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[32816301879, 1776595435761]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CA6GAFOJCW4MGQQBUCQUSA3CLIH25G4SNKB2JHYKZCVWZTNW5VXMSC4O</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[9354937193601697, 1803677060270]` | `Error(Contract, #501)` |
| BLOCK | `get_total_outstanding_reward()` | call fails on the candidate. the candidate read Persistent:[RewardInvDataV2, 0, 281], Persistent:[RewardInvDataV2, 1, 2], Persistent:[RewardInvDataV2, 2, 0], Persistent:[RewardInvDataV2, 3, 0] and then failed | `0` | `Error(Contract, #501)` |
| BLOCK | `get_unused_reward()` | call fails on the candidate. the candidate read Persistent:[RewardInvDataV2, 0, 281], Persistent:[RewardInvDataV2, 1, 2], Persistent:[RewardInvDataV2, 2, 0], Persistent:[RewardInvDataV2, 3, 0] and then failed | `0` | `Error(Contract, #501)` |

</details>

<details><summary><code>CA6PUJLBYKZKUEKLZJMKBZLEKP2OTHANDEOWSFF44FTSYLKQPIICCJBE</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[70196699100572, 8211010624363]` | `Error(Contract, #501)` |
| WARN | `get_total_accumulated_reward()` | the fork and the network's own simulation (ledger 66170398) disagree on the current code | `2215620188818694` | `2215620238215974` |

</details>

<details><summary><code>CAB6MICC2WKRT372U3FRPKGGVB5R3FDJSMWSLPF2UJNJPYMBZ76RQVYE</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[306381085983472, 8146183569312]` | `Error(Contract, #501)` |
| BLOCK | `get_total_outstanding_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |
| BLOCK | `get_unused_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |

</details>

<details><summary><code>CAC3AUH3A3ZCABCOPDCXVJXSIL57WHAPGUPTKAOMSNFLAVE7CPPGNGZB</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[2926768305049, 346366705076]` | `Error(Contract, #501)` |
| WARN | `get_total_accumulated_reward()` | the fork and the network's own simulation (ledger 66170401) disagree on the current code | `565472632953734` | `565472643655364` |

</details>

<details><summary><code>CAEG2CDYEDSSZKJS7MWNINVBC4CQZGIJQ36OKSGE3A65VRSBDCFSE544</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[61578702851, 2109756214273497]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CAF63CNDJBATL376WDN5KUNN32JQKNYC26SQ62OLXYMAWBYE23P6M5WT</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[2325095759281759, 452460596488]` | `Error(Contract, #501)` |
| WARN | `get_total_accumulated_reward()` | the fork and the network's own simulation (ledger 66170404) disagree on the current code | `2374763695748226` | `2374763755258791` |
| BLOCK | `get_total_outstanding_reward()` | call fails on the candidate. the candidate read Persistent:[RewardInvDataV2, 0, 211], Persistent:[RewardInvDataV2, 1, 2], Persistent:[RewardInvDataV2, 2, 0], Persistent:[RewardInvDataV2, 3, 0] and then failed | `0` | `Error(Contract, #501)` |
| BLOCK | `get_unused_reward()` | call fails on the candidate. the candidate read Persistent:[RewardInvDataV2, 0, 211], Persistent:[RewardInvDataV2, 1, 2], Persistent:[RewardInvDataV2, 2, 0], Persistent:[RewardInvDataV2, 3, 0] and then failed | `0` | `Error(Contract, #501)` |

</details>

<details><summary><code>CAMPG46IY3FCD3QEXOFAX4ZGF435HM42L3EOR32PZGNQUZL4OJBGPQCL</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[8862684979519, 1007549430578]` | `Error(Contract, #501)` |
| BLOCK | `get_total_outstanding_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |
| BLOCK | `get_unused_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |

</details>

<details><summary><code>CAQENB7J57NTUWKTPDJ6CRIMI734US7Q2U2VXRWTNMMFSVXDTPWEUJGU</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| WARN | `get_fee_fraction()` | could not simulate the call on the network | `RPC simulateTransaction failed: {"code":-32004,"message":"preflight queue full; retry later"}` | `-` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[502478892959389, 34008295899505]` | `Error(Contract, #501)` |
| BLOCK | `get_total_outstanding_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |
| BLOCK | `get_unused_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |

</details>

<details><summary><code>CAUCGDPDPQL4EPMPPFST63VBDVN6H5LMDYM3OTBGJQZTCTM3DE4IWWWB</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[14271089254093, 117260886008495]` | `Error(Contract, #501)` |
| BLOCK | `get_total_outstanding_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |
| BLOCK | `get_unused_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |

</details>

<details><summary><code>CAVQB5HD7XN47YJA5WU7N4XQOWPBIMINLD332QXWZJTMIUSV4NYESZV2</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[5821194896125, 17394609276000]` | `Error(Contract, #501)` |
| BLOCK | `get_total_outstanding_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |
| BLOCK | `get_unused_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |

</details>

<details><summary><code>CAZNEWIDGTZB6IJW32RVOG2J3AYYQMNVVIDM7AB2IOZKLVVFHHQSP5IE</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[705570148282, 1521591272]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CB37QM6EHVBDDNK7MAVQESV7WPLKV6G36TR7MHAOYWPZXLPQUWSDOK4E</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[2632414759668, 2467235210697]` | `Error(Contract, #501)` |
| WARN | `get_total_accumulated_reward()` | the fork and the network's own simulation (ledger 66170416) disagree on the current code | `125523104756293` | `125523153931993` |

</details>

<details><summary><code>CB6R77BOKO24UOQNZSB4UOMAJ4M2I5T6LKEDXS4TQZLJXD6MNA5WMOWB</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[15466125748847, 44460550479]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CB7FKGSTHP75ORTIZGGMVUTQLEMVTSEOI4QORQPCABJSGTAATDFCE2YV</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[1053419980975, 75156490244]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CBDRLPPJBF2LQNGEEGRBHNLFL5QCMKLKP5BUCQVX3HKRTXODHTXEQRZ6</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[69412817019, 10234768762854]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CBTJFBRZDAG6SJFJHPUIGCCC3F2KKCXC3G3H2BTG6B7GBOPTPSI4ES3O</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[986251961114, 71016960446]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CBW7MXDIGZMY6UZN6T7P6J2AFGOVZQ6ZMF7IPHUAPJBD2S7J735UI2O6</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[100680618994430, 5655999023723311]` | `Error(Contract, #501)` |
| BLOCK | `get_total_outstanding_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |
| BLOCK | `get_unused_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |

</details>

<details><summary><code>CBXCELPGAJPHC4XXYBOYLWNLH2IZBUNNXCR4IIBNJXL6BSVTHSLAOJYP</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[3482005224412, 2788585280]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CCGYZEVHBYZVUD2C2VPREQRIBBV7Q46CKIP375VZTWQU7553Z3X5YH73</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[2557392768, 834120507762]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CCKGQSQG5JLZBMYMB4HT6M4H7FUC3NK5C75MIHN6627LRAY5B2SYL2AD</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[184506434524050, 11151380334026]` | `Error(Contract, #501)` |
| WARN | `get_total_accumulated_reward()` | the fork and the network's own simulation (ledger 66170428) disagree on the current code | `37858302443533` | `37858824857953` |

</details>

<details><summary><code>CCLGEOD6PIQQNYFIU4PQXNGM4455HHBD4MGINN46M2KTIVOWOWDTITCQ</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[6902460533, 283783770251]` | `Error(Contract, #501)` |
| WARN | `get_total_accumulated_reward()` | the fork and the network's own simulation (ledger 66170429) disagree on the current code | `21531184122` | `21531581752` |

</details>

<details><summary><code>CCX2TYR4AQTPPMTZOIMP3YIBHAYLLSTXVP47PAGTL753PCQFSKV32MIA</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[10151116143711, 10996081100798]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CCX7MKVYN5LZENM53VJOQT7ZE477RAIE3FIKEP76OHEWGNKC5TSCXUL2</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[8493360824524, 1456986435]` | `Error(Contract, #501)` |
| BLOCK | `get_total_outstanding_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |
| BLOCK | `get_unused_reward()` | call fails on the candidate | `0` | `Error(Contract, #501)` |

</details>

<details><summary><code>CCY2PXGMKNQHO7WNYXEWX76L2C5BH3JUW3RCATGUYKY7QQTRILBZIFWV</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[38779672969753, 23660183571204156]` | `Error(Contract, #501)` |
| WARN | `get_total_accumulated_reward()` | the fork and the network's own simulation (ledger 66170435) disagree on the current code | `2273663300119358` | `2273664034179158` |
| BLOCK | `get_total_outstanding_reward()` | call fails on the candidate. the candidate read Persistent:[RewardInvDataV2, 0, 425], Persistent:[RewardInvDataV2, 1, 4], Persistent:[RewardInvDataV2, 2, 0], Persistent:[RewardInvDataV2, 3, 0] and then failed | `0` | `Error(Contract, #501)` |
| BLOCK | `get_unused_reward()` | call fails on the candidate. the candidate read Persistent:[RewardInvDataV2, 0, 425], Persistent:[RewardInvDataV2, 1, 4], Persistent:[RewardInvDataV2, 2, 0], Persistent:[RewardInvDataV2, 3, 0] and then failed | `0` | `Error(Contract, #501)` |

</details>

<details><summary><code>CD2O2B6PWKXDVFXMHXHQMF25C4TWOSQAENA7DNFR5G27F5CHJ7AJP5F6</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| WARN | `get_is_killed_swap()` | could not simulate the call on the network | `RPC simulateTransaction failed: {"code":-32004,"message":"preflight queue full; retry later"}` | `-` |
| WARN | `get_reserved_other_rid_balance()` | could not simulate the call on the network | `RPC simulateTransaction failed: {"code":-32004,"message":"preflight queue full; retry later"}` | `-` |
| WARN | `get_reserves()` | could not simulate the call on the network | `RPC simulateTransaction failed: {"code":-32004,"message":"preflight queue full; retry later"}` | `-` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[210341635198817, 5132409985]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CD3XIX65YUNZTEWOBPFWTTJE6TXDXLXE5THMW3HYBZXCQU4TWK2DUKWL</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[8639028971, 901983143]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CD65EROVLTDU2DWM4ZUJF4NHK4A46DX2UAOGCV7YDFPCSLFYNH57KGIY</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[4037064001117, 166194064078153]` | `Error(Contract, #501)` |
| WARN | `get_total_accumulated_reward()` | the fork and the network's own simulation (ledger 66170441) disagree on the current code | `642454734897385` | `642455049528185` |

</details>

<details><summary><code>CDE57N6XTUPBKYYDGQMXX7E7SLNOLFY3JEQB4MULSMR2AKTSAENGX2HC</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[250788247296, 152743788955609]` | `Error(Contract, #501)` |
| WARN | `get_total_accumulated_reward()` | the fork and the network's own simulation (ledger 66170442) disagree on the current code | `21934732600283` | `21934738187173` |
| BLOCK | `get_total_outstanding_reward()` | call fails on the candidate. the candidate read Persistent:[RewardInvDataV2, 0, 76], Persistent:[RewardInvDataV2, 1, 0], Persistent:[RewardInvDataV2, 2, 0] and then failed | `0` | `Error(Contract, #501)` |
| BLOCK | `get_unused_reward()` | call fails on the candidate. the candidate read Persistent:[RewardInvDataV2, 0, 76], Persistent:[RewardInvDataV2, 1, 0], Persistent:[RewardInvDataV2, 2, 0] and then failed | `0` | `Error(Contract, #501)` |

</details>

<details><summary><code>CDFNPMDIWKCTVCDP2K75RI5J4FIKLTSZBWBNLS4BQVT6AS67MRD5GV2V</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[4203353184, 24754453809994]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CDPBOIGPIMZW7ZUHXHDEIE5FN4GXC5T7HCAHT6NKAIXMNNZWPBHC3W54</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| WARN | `get_is_killed_swap()` | could not simulate the call on the network | `RPC simulateTransaction failed: {"code":-32004,"message":"preflight queue full; retry later"}` | `-` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[564450097805, 931382727023]` | `Error(Contract, #501)` |

</details>

<details><summary><code>CDTBY6MZUQADODPZWRF2TO5RSWOJHZGYJFF4IKSXZUPTGBCQIGI5IVUR</code> BLOCK</summary>

| | Call | Finding | Current code | Candidate |
|---|---|---|---|---|
| BLOCK | `backfill_plane_data()` | call fails on the candidate | `()` | `Error(Contract, #501)` |
| BLOCK | `get_reserves()` | call fails on the candidate | `[1496403086721, 706420066782]` | `Error(Contract, #501)` |

</details>

| Transaction | Ledger | Call | Verdict | Findings |
|---|---|---|---|---|
| `7731d6…eec4` | 66169234 | `CBQDHN…6QUK` swap_chained | BLOCK | call fails on the candidate: `1483722306` -> `Error(Contract, #501)` |
| `7aef52…56bb` | 66169237 | `CBQDHN…6QUK` swap_chained | BLOCK | call fails on the candidate: `15218321` -> `Error(Contract, #501)` |
| `1bc96c…3cda` | 66169241 | `CBQDHN…6QUK` swap_chained | BLOCK | call fails on the candidate: `98646245` -> `Error(Contract, #501)` |
| `0cc36d…deea` | 66169242 | `CD5D72…FAVG` t | BLOCK | current code differs from the chain: leaves 3 ledger entries different from the chain's (CA4HTZNY2RBZWEQE5GBMNREZMFRPAZSVJ6OGPC7T3VM7NHRJYFAVID2S Persistent:[TickChunk, 65], CA4HTZNY2RBZWEQE5GBMNREZMFRPAZSVJ6OGPC7T3VM7NHRJYFAVID2S Persistent:[TickRewardPlaneChunk, 65], CA4HTZNY2RBZWEQE5GBMNREZMFRPAZSVJ6OGPC7T3VM7NHRJYFAVID2S Persistent:[TickRewardPlaneChunk, 66])<br>call fails on the candidate: `597864146` -> `Error(Contract, #501)` |
| `8134ac…ca7b` | 66169242 | `CCEO3L…UG4Q` gswap | BLOCK | call fails on the candidate: `97335903` -> `Error(Contract, #501)` |
| `92c0c5…7413` | 66169242 | `CBQDHN…6QUK` swap_split | BLOCK | call fails on the candidate: `7823916921` -> `Error(Contract, #501)` |
| `989403…b097` | 66169270 | `CA6PUJ…CJBE` swap | BLOCK | call fails on the candidate: `6784382148` -> `Error(Contract, #501)` |
| `76d961…099c` | 66169271 | `CA6PUJ…CJBE` swap | BLOCK | call fails on the candidate: `9255776139` -> `Error(Contract, #501)` |
| `4011bf…4b22` | 66169273 | `CA6PUJ…CJBE` swap | BLOCK | call fails on the candidate: `8144823789` -> `Error(Contract, #501)` |
| `73a9fa…ba68` | 66169295 | `CBZV3H…UDFZ` exec | BLOCK | call fails on the candidate: `[(), [250000000, 16497691]]` -> `Error(Contract, #501)` |
| `9d41c4…c46f` | 66169296 | `CBZV3H…UDFZ` exec | BLOCK | call fails on the candidate: `[(), [150000000, 2212]]` -> `Error(Contract, #501)` |
| `353806…49dc` | 66169297 | `CBZV3H…UDFZ` exec | BLOCK | call fails on the candidate: `[(), [100000000, 60422742]]` -> `Error(Contract, #501)` |
| `cd472b…fd0d` | 66169303 | `CCPGFQ…6V6B` swap_chained | BLOCK | call fails on the candidate: `152677243` -> `Error(Contract, #501)` |
| `cf0951…de68` | 66169304 | `CDFBC7…QX4X` ss | BLOCK | call fails on the candidate: `1143400173` -> `Error(Contract, #501)` |
| `5dfdee…4c9c` | 66169306 | `CCEO3L…UG4Q` gswap | BLOCK | call fails on the candidate: `29616916` -> `Error(Contract, #501)` |
| `1e931a…5782` | 66169318 | `CA6PUJ…CJBE` swap | BLOCK | call fails on the candidate: `8199826024` -> `Error(Contract, #501)` |
| `946b2a…c642` | 66169320 | `CD5D72…FAVG` t | BLOCK | current code differs from the chain: leaves 3 ledger entries different from the chain's (CA4HTZNY2RBZWEQE5GBMNREZMFRPAZSVJ6OGPC7T3VM7NHRJYFAVID2S Persistent:[TickChunk, 65], CA4HTZNY2RBZWEQE5GBMNREZMFRPAZSVJ6OGPC7T3VM7NHRJYFAVID2S Persistent:[TickRewardPlaneChunk, 65], CA4HTZNY2RBZWEQE5GBMNREZMFRPAZSVJ6OGPC7T3VM7NHRJYFAVID2S Persistent:[TickRewardPlaneChunk, 66])<br>call fails on the candidate: `1215324537` -> `Error(Contract, #501)` |
| `a0af48…3277` | 66169320 | `CA6PUJ…CJBE` swap | BLOCK | call fails on the candidate: `3292980834` -> `Error(Contract, #501)` |
| `a30210…f85c` | 66169320 | `CA6XIZ…2ZRF` sm | BLOCK | current code differs from the chain: leaves 1 ledger entry different from the chain's (CA4HTZNY2RBZWEQE5GBMNREZMFRPAZSVJ6OGPC7T3VM7NHRJYFAVID2S Persistent:[TickRewardPlaneChunk, 66])<br>call fails on the candidate: `()` -> `Error(Contract, #501)` |
| `4ab7ac…bdf2` | 66169321 | `CBQDHN…6QUK` swap_split | BLOCK | call fails on the candidate: `472406447` -> `Error(Contract, #501)` |

180 more transactions in the report.
