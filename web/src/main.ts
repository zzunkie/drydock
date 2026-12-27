import './style.css';
import { readFleet, readEvents, sha256Hex, type LiveFleet, type FleetEvent } from './live';

type Severity = 'info' | 'warn' | 'block';
type Outcome = { Ok: string } | { Err: string };

interface Finding {
  severity: Severity;
  call: string;
  what: string;
  before: string;
  after: string;
  note?: string;
}
interface Cost {
  instructions: number;
  fee: number;
}
interface CallResult {
  call: string;
  current: { outcome: Outcome; cost?: Cost };
  candidate: { outcome: Outcome; cost?: Cost };
}
interface MemberReport {
  address: string;
  verdict: Severity;
  verified?: { calls: number; matched: number; moved?: number };
  findings: Finding[];
  calls: CallResult[];
}
interface Report {
  lifetime?: Finding[];
  ledger: number;
  state_source: string;
  current_wasm: string;
  candidate_wasm: string;
  spec_identical: boolean;
  calls: string[];
  members: MemberReport[];
  verdict: Severity;
}
interface Demo {
  at: string;
  manager: string;
  tag: string;
  admin: string;
  checker: string;
  v1: string;
  vaults: string[];
  passing_candidate: string;
  refused: { wasm: string; error: string };
  approve_tx: string;
  upgrade_tx: string;
  /** The GitHub Actions run that recorded it, when it ran there. */
  run?: string;
}

interface PairFinding {
  s: Severity;
  c: string;
  w: string;
  b: string;
  x: string;
}
interface Spread {
  min: number;
  median: number;
  max: number;
}

const signed = (n: number, digits = 0) => {
  const r = Number(n.toFixed(digits));
  return (r > 0 ? '+' : r < 0 ? '−' : '') + Math.abs(r).toLocaleString('en-US', { maximumFractionDigits: digits });
};
const count = (n: number) => n.toLocaleString('en-US');

interface TxItem {
  h: string;
  l: number;
  c: string;
  fn: string;
  v: Severity;
  r: boolean;
  d: string[];
  m: string[];
  f: { s: Severity; w: string; b: string; x: string }[];
  n: number;
}

interface TxRun {
  n: number;
  reproduced: number;
  first_ledger: number;
  last_ledger: number;
  counts: { pass: number; warn: number; block: number };
  cost: { calls: number; pct: Spread; fee: Spread } | null;
  list: TxItem[];
}

interface MainnetRun {
  id: string;
  label: string;
  change: string;
  ledger: number;
  state_source: string;
  candidate_wasm: string;
  spec_identical: boolean;
  calls: string[];
  verdict: Severity;
  counts: { pass: number; warn: number; block: number };
  fidelity: { calls: number | null; matched: number | null; moved: number | null };
  cost: { calls: number; pct: Spread; fee: Spread } | null;
  members: { a: string; v: Severity; f: PairFinding[]; n: number }[];
  transactions: TxRun | null;
}

const CANDIDATES: { id: string; change: string }[] = [
  { id: 'v2-compatible', change: 'Fee math refactored, same results' },
  { id: 'v2-enum-reorder', change: 'Storage key enum variants reordered' },
  { id: 'v2-key-rename', change: 'Storage key Position renamed to Account' },
  { id: 'v2-required-field', change: 'Required field added to the stored Position' },
  { id: 'v2-fee-regression', change: '3% fee for vaults holding 1,000 or more' },
  { id: 'v2-auth-regression', change: 'Owner check skipped below 100' },
];

const EXPLORER = 'https://stellar.expert/explorer/testnet';

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

function esc(s: string): string {
  return s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}
const short = (s: string, n = 6) => (s.length > 2 * n + 1 ? `${s.slice(0, n)}…${s.slice(-n)}` : s);
const word = (s: Severity) => (s === 'block' ? 'BLOCK' : s === 'warn' ? 'WARN' : 'PASS');
const link = (path: string, text: string) =>
  `<a href="${EXPLORER}/${path}" target="_blank" rel="noopener">${esc(text)}</a>`;

function balanceOf(m: MemberReport): string {
  const call = m.calls.find((c) => c.call === 'balance()');
  const out = call?.current.outcome;
  return out && 'Ok' in out ? out.Ok : '?';
}

async function loadDemo(): Promise<{ demo: Demo; reports: Map<string, Report> }> {
  const demo: Demo = await fetch('demo/demo.json').then((r) => r.json());
  const reports = new Map<string, Report>();
  await Promise.all(
    CANDIDATES.map(async (c) => {
      reports.set(c.id, await fetch(`demo/${c.id}.json`).then((r) => r.json()));
    }),
  );
  return { demo, reports };
}

function renderFacts(demo: Demo, any: Report) {
  $('facts').innerHTML = [
    `Testnet run recorded ${esc(demo.at.slice(0, 10))} at ledger ${any.ledger.toLocaleString('en-US')}`,
    ...(demo.run ? [`<a href="${esc(demo.run)}">by GitHub Actions</a>`] : []),
  ]
    .map((f) => `<span>${f}</span>`)
    .join('');
}

function findingRows(m: MemberReport): string {
  const shown = m.findings.filter((f) => f.severity !== 'info');
  if (!shown.length) {
    const allowed = m.findings.filter((f) => f.severity === 'info').map((f) => f.call);
    return `<p class="muted">Every call matched${
      allowed.length ? ` (allowed to change: ${esc(allowed.join(', '))})` : ''
    }.</p>`;
  }
  return `<table class="findings"><tbody>${shown
    .map(
      (f) => `<tr>
        <td class="sev sev-${f.severity}">${word(f.severity)}</td>
        <td class="mono">${esc(f.call)}</td>
        <td>${esc(f.what)}${f.note ? `<div class="note">${esc(f.note)}</div>` : ''}</td>
        <td class="mono change"><span>${esc(f.before)}</span><span class="arrow">→</span><span>${esc(f.after)}</span></td>
      </tr>`,
    )
    .join('')}</tbody></table>`;
}

function renderMatrix(demo: Demo, reports: Map<string, Report>) {
  const first = reports.get(CANDIDATES[0].id)!;
  const order = demo.vaults;
  const memberOf = (r: Report, addr: string) => r.members.find((m) => m.address === addr);
  const head = order
    .map((addr) => {
      const m = memberOf(first, addr);
      return `<th class="vault">Vault ${link(`contract/${addr}`, short(addr, 4))}<span>balance ${
        m ? esc(balanceOf(m)) : '?'
      }</span></th>`;
    })
    .join('');
  const rows = CANDIDATES.map((c, i) => {
    const r = reports.get(c.id)!;
    const blocked = r.members.filter((m) => m.verdict === 'block').length;
    const cells = order
      .map((addr) => {
        const v = memberOf(r, addr)?.verdict ?? 'block';
        return `<td class="cell cell-${v}">${word(v)}</td>`;
      })
      .join('');
    const verdict =
      r.verdict === 'block'
        ? `<td class="verdict v-block">Blocked on ${blocked} of ${r.members.length}</td>`
        : `<td class="verdict v-pass">No differences found</td>`;
    const details = order
      .map((addr) => {
        const m = memberOf(r, addr);
        if (!m) return '';
        return `<div class="member"><h4>Vault ${esc(short(addr, 4))} <span class="muted">balance ${esc(
          balanceOf(m),
        )}</span></h4>${findingRows(m)}</div>`;
      })
      .join('');
    return `<tbody class="cand" data-i="${i}">
      <tr class="row">
        <th scope="row"><button class="toggle" aria-expanded="false" aria-controls="d-${i}">
          <span class="mono">${esc(c.id)}</span><span class="change-text">${esc(c.change)}</span>
        </button></th>
        <td class="spec">${r.spec_identical ? 'no change' : 'changed'}</td>
        ${cells}
        ${verdict}
      </tr>
      <tr class="detail" id="d-${i}" hidden><td colspan="${order.length + 3}">
        ${(() => {
          const v = r.members.flatMap((m) => (m.verified ? [m.verified] : []));
          if (!v.length) return '';
          const calls = v.reduce((a, x) => a + x.calls, 0);
          const matched = v.reduce((a, x) => a + x.matched, 0);
          return `<p class="meta">${fidelityText({ calls, matched, moved: v.reduce((a, x) => a + (x.moved ?? 0), 0) })}</p>`;
        })()}
        ${costText(r)}
        <p class="meta">Candidate Wasm <span class="mono">${esc(short(r.candidate_wasm, 8))}</span> ·
        ${esc(r.state_source)} · calls: <span class="mono">${esc(r.calls.join(', '))}</span> ·
        <a href="demo/${c.id}.json" target="_blank">report JSON</a> ·
        <a href="demo/${c.id}.fork.json" target="_blank">saved fork</a></p>
        ${(r.lifetime ?? [])
          .map((f) => `<p class="note">${word(f.severity)} ${esc(f.call)}: ${esc(f.what)}</p>`)
          .join('')}
        ${details}
      </td></tr>
    </tbody>`;
  }).join('');

  $('matrix').innerHTML = `<table class="matrix">
    <thead><tr><th>Candidate</th><th>Spec diff</th>${head}<th>Drydock</th></tr></thead>
    ${rows}
  </table>`;
  $('matrix')
    .querySelectorAll<HTMLButtonElement>('button.toggle')
    .forEach((b) =>
      b.addEventListener('click', () => {
        const open = b.getAttribute('aria-expanded') !== 'true';
        b.setAttribute('aria-expanded', String(open));
        ($(b.getAttribute('aria-controls')!) as HTMLTableRowElement).hidden = !open;
      }),
    );
}

function renderGate(demo: Demo, reports: Map<string, Report>) {
  const names = hashNames(demo, reports);
  $('gate-out').innerHTML = `<ol class="steps">
    <li>
      <div class="step-what">The admin tries to upgrade to <span class="mono">v2-fee-regression</span> with no approval.</div>
      <div class="step-result bad">Refused by the manager in simulation: <span class="mono">${esc(demo.refused.error)}</span>, NoApproval</div>
    </li>
    <li>
      <div class="step-what">The checker runs <span class="mono">drydock approve</span> on the passing report for
      <span class="mono">${esc(names.get(demo.v1) ?? short(demo.v1))}</span> →
      <span class="mono">${esc(names.get(demo.passing_candidate) ?? short(demo.passing_candidate))}</span>.
      It refuses blocked reports and signs through Stellar CLI.</div>
      <div class="step-result">Approval stored on chain · ${link(`tx/${demo.approve_tx}`, `tx ${short(demo.approve_tx, 8)}`)}</div>
    </li>
    <li>
      <div class="step-what">The admin calls <span class="mono">upgrade</span>. The manager checks the approval and moves the tag.</div>
      <div class="step-result good">All ${demo.vaults.length} vaults run the new code with their balances intact · ${link(
        `tx/${demo.upgrade_tx}`,
        `tx ${short(demo.upgrade_tx, 8)}`,
      )}</div>
    </li>
  </ol>`;
}

function hashNames(demo: Demo, reports: Map<string, Report>): Map<string, string> {
  const names = new Map<string, string>([[demo.v1, 'v1']]);
  for (const [id, r] of reports) names.set(r.candidate_wasm, id);
  return names;
}

async function renderFleet(
  manager: string,
  tag: string,
  demo: Demo,
  reports: Map<string, Report>,
) {
  const out = $('fleet-out');
  out.innerHTML = `<p class="muted">Reading testnet…</p>`;
  let fleet: LiveFleet;
  try {
    fleet = await readFleet(manager.trim(), tag.trim());
  } catch (e) {
    out.innerHTML = `<p class="error">Could not read this fleet: ${esc(String((e as Error)?.message ?? e))}</p>`;
    return;
  }
  const names = hashNames(demo, reports);
  const named = (h: string) =>
    names.has(h)
      ? `<span class="mono">${esc(names.get(h)!)}</span> <span class="hash">${esc(short(h, 8))}</span>`
      : `<span class="mono">${esc(short(h, 8))}</span>`;

  let release = '<p class="muted">No release record: the current code did not come from an approved upgrade.</p>';
  if (fleet.release) {
    const rel = fleet.release;
    const match = [...reports.entries()].find(([, r]) => r.candidate_wasm === rel.to);
    let check = '';
    if (match) {
      const fileHash = await sha256Hex(`demo/${match[0]}.json`).catch(() => '');
      check =
        fileHash === rel.report
          ? `<span class="ok">matches the SHA-256 of <a href="demo/${match[0]}.json" target="_blank">${esc(
              match[0],
            )}.json</a> served with this page</span>`
          : `<span class="bad">does not match ${esc(match[0])}.json (${esc(short(fileHash, 8))})</span>`;
    }
    release = `<dl class="kv">
      <dt>Last release</dt><dd>${named(rel.from)} → ${named(rel.to)} at ledger ${rel.ledger.toLocaleString('en-US')}</dd>
      <dt>Approved report</dt><dd><span class="mono">${esc(short(rel.report, 10))}</span> ${check}</dd>
    </dl>`;
  }

  // Ledgers close about every five seconds.
  const days = (until?: number) =>
    until === undefined ? '–' : `${Math.max(0, Math.floor(((until - fleet.latestLedger) * 5) / 86400))} days`;
  const rows = fleet.members
    .map(
      (m) => `<tr>
      <td class="mono">${link(`contract/${m.address}`, short(m.address, 6))}</td>
      <td>${esc(m.executable)}</td>
      <td class="num">${m.balance ?? '–'}</td>
      <td class="num">${m.withdrawn ?? '–'}</td>
      <td class="num">${days(m.liveUntil)}</td>
    </tr>`,
    )
    .join('');

  out.innerHTML = `<dl class="kv">
      <dt>Network</dt><dd>Stellar testnet, ledger ${fleet.latestLedger.toLocaleString('en-US')}</dd>
      <dt>Tag</dt><dd><span class="mono">${esc(fleet.tag)}</span> owned by ${link(
        `contract/${fleet.manager}`,
        short(fleet.manager, 6),
      )}; the tag entry archives in ${days(fleet.tagLiveUntil)} (ledger ${
        fleet.tagLiveUntil?.toLocaleString('en-US') ?? '?'
      })</dd>
      <dt>Runs</dt><dd>${named(fleet.wasm)}</dd>
    </dl>
    ${release}
    <table class="members">
      <thead><tr><th>Member</th><th>Executable</th><th class="num">Balance</th><th class="num">Withdrawn</th><th class="num">Instance archives in</th></tr></thead>
      <tbody>${rows || '<tr><td colspan="5" class="muted">No members on this tag.</td></tr>'}</tbody>
    </table>
    <div id="events"><p class="muted">Reading manager events…</p></div>`;

  let events: FleetEvent[] = [];
  try {
    const known = [fleet.release?.ledger, ...fleet.members.map((m) => m.since)].filter(
      (l): l is number => typeof l === 'number',
    );
    events = await readEvents(fleet.manager, known.length ? Math.min(...known) - 200 : 0);
  } catch {
    /* shown below as unavailable */
  }
  $('events').innerHTML = events.length
    ? `<h3>Manager events still held by RPC</h3><table class="events"><tbody>${events
        .map(
          (e) => `<tr><td class="mono">${esc(e.name)}</td><td>${esc(e.summary)}</td>
          <td class="num">ledger ${e.ledger.toLocaleString('en-US')}</td>
          <td>${link(`tx/${e.txHash}`, short(e.txHash, 6))}</td></tr>`,
        )
        .join('')}</tbody></table>`
    : `<p class="muted">RPC serves events for about seven days, and none from this manager are left in
       that window. The release record above is contract storage, so it stays readable.</p>`;
}

/** The candidate's metered cost against the current code, over calls that succeed on both. */
function costText(r: Report): string {
  const pairs = r.members
    .flatMap((m) => m.calls)
    .filter((c) => 'Ok' in c.current.outcome && 'Ok' in c.candidate.outcome && c.current.cost && c.candidate.cost)
    .map((c) => ({ a: c.current.cost!, b: c.candidate.cost! }))
    .filter((p) => p.a.instructions > 0);
  if (!pairs.length) return '';
  const pct = pairs.map((p) => ((p.b.instructions - p.a.instructions) * 100) / p.a.instructions);
  const fee = pairs.map((p) => p.b.fee - p.a.fee);
  const range = (xs: number[], digits: number, unit: string) => {
    const lo = signed(Math.min(...xs), digits) + unit;
    const hi = signed(Math.max(...xs), digits) + unit;
    return lo === hi ? lo : `${lo} to ${hi}`;
  };
  return `<p class="meta">Metered cost over ${pairs.length} calls that succeed on both: CPU instructions ${range(
    pct,
    1,
    '%',
  )} per call, estimated fee without rent ${range(fee, 0, ' stroops')}</p>`;
}

function fidelityText(v: { calls: number; matched: number; moved: number }): string {
  let s = `Fidelity: ${v.matched} of ${v.calls} calls on the current code gave the same result in the fork and in the network's own <span class="mono">simulateTransaction</span>`;
  if (v.moved) s += `; ${v.moved} more read entries that changed on the network after the fork`;
  return `${s}.`;
}

const MAINNET_EXPLORER = 'https://stellar.expert/explorer/public';

/** The metered cost line for a recorded run, over `what` ("calls" or "transactions"). */
function costLine(k: { calls: number; pct: Spread; fee: Spread } | null, what: string): string {
  if (!k) return '';
  const same = [k.pct.min, k.pct.max, k.fee.min, k.fee.max].every((x) => signed(x, 1) === '0');
  if (same)
    return `<p class="meta">Metered cost over ${count(k.calls)} ${what} that succeed on both: identical CPU instructions and estimated fees</p>`;
  return `<p class="meta">Metered cost over ${count(k.calls)} ${what} that succeed on both: CPU instructions ${signed(
    k.pct.median,
    1,
  )}% at the median (${signed(k.pct.min, 1)}% to ${signed(k.pct.max, 1)}%), estimated fee without rent ${signed(
    k.fee.min,
  )} to ${signed(k.fee.max)} stroops</p>`;
}

function contractLink(id: string): string {
  return `<a href="${MAINNET_EXPLORER}/contract/${id}" target="_blank" rel="noopener" class="mono">${esc(short(id, 6))}</a>`;
}

function txDetail(run: MainnetRun, j: number): string {
  const x = run.transactions!.list[j];
  const head = `<h4><a href="${MAINNET_EXPLORER}/tx/${x.h}" target="_blank" rel="noopener" class="mono">${esc(
    short(x.h, 6),
  )}</a> <span class="sev sev-${x.v}">${word(x.v)}</span></h4>
    <p class="meta">Ledger ${count(x.l)} · called ${contractLink(x.c)} <span class="mono">${esc(x.fn)}</span> · touched ${x.m
      .map(contractLink)
      .join(', ')}</p>`;
  const chain = x.r
    ? ''
    : `<p class="meta">On the current code this replay differs from the chain: ${esc(x.d.join('; '))}</p>`;
  if (!x.f.length)
    return `${head}${chain}<p class="muted">Same result, authorizations, events and ledger writes on both runs.</p>`;
  const more = x.n > x.f.length ? `<p class="muted">${x.n - x.f.length} more in the report.</p>` : '';
  return `${head}${chain}<table class="findings"><tbody>${x.f
    .map(
      (f) => `<tr>
        <td class="sev sev-${f.s}">${word(f.s)}</td>
        <td>${esc(f.w)}</td>
        <td class="mono change"><span>${esc(f.b)}</span><span class="arrow">→</span><span>${esc(f.x)}</span></td>
      </tr>`,
    )
    .join('')}</tbody></table>${more}`;
}

function pairDetail(run: MainnetRun, i: number): string {
  const m = run.members[i];
  const head = `<h4><a href="${MAINNET_EXPLORER}/contract/${m.a}" target="_blank" rel="noopener" class="mono">${esc(
    short(m.a, 6),
  )}</a> <span class="sev sev-${m.v}">${word(m.v)}</span></h4>`;
  if (!m.f.length) return `${head}<p class="muted">Every call matched.</p>`;
  const more = m.n > m.f.length ? `<p class="muted">${m.n - m.f.length} more in the report.</p>` : '';
  return `${head}<table class="findings"><tbody>${m.f
    .map(
      (f) => `<tr>
        <td class="sev sev-${f.s}">${word(f.s)}</td>
        <td class="mono">${esc(f.c)}</td>
        <td>${esc(f.w)}</td>
        <td class="mono change"><span>${esc(f.b)}</span><span class="arrow">→</span><span>${esc(f.x)}</span></td>
      </tr>`,
    )
    .join('')}</tbody></table>${more}`;
}

/** The first screen: two builds over the same pairs, and one pair's results on each. */
function renderTrial(runs: MainnetRun[]) {
  const good = runs.find((r) => r.id === 'sdk30');
  const bad = runs.find((r) => r.id === 'sdk30-contracttype');
  if (!good || !bad) return;
  const trial = $('trial');
  for (const run of [good, bad]) {
    trial.querySelector(`[data-run="${run.id}"]`)!.innerHTML = run.members
      .map((m) => `<i class="dot-${m.v}" data-pair="${m.a}"></i>`)
      .join('');
  }

  const FAILS = 'call fails on the candidate';
  const cell = (v: Severity) =>
    v === 'block' ? '<td class="bad">Call fails</td>' : '<td class="ok">Same result</td>';
  const show = (pair: string) => {
    const onGood = good.members.find((m) => m.a === pair);
    const onBad = bad.members.find((m) => m.a === pair);
    const read = onBad?.f.find((f) => f.c === 'get_reserves()' && f.w === FAILS);
    if (!onGood || !read) return;
    // A replayed transaction through this pair that matched the chain on the deployed code, a named swap if there is one.
    const txs = (bad.transactions?.list ?? []).filter(
      (t) => t.r && t.m.includes(pair) && t.f.some((f) => f.w === FAILS),
    );
    const tx = txs.find((t) => t.fn.startsWith('swap')) ?? txs[0];
    const sameTx = good.transactions?.list.find((t) => t.h === tx?.h);
    const txRow =
      tx && sameTx
        ? `<tr><th scope="row">Transaction <a href="${MAINNET_EXPLORER}/tx/${tx.h}" target="_blank" rel="noopener" class="mono">${esc(
            short(tx.h, 4),
          )}</a> <span class="mono">${esc(tx.fn)}</span></th>
          <td class="mono">${esc(tx.f.find((f) => f.w === FAILS)!.b)}</td>${cell(sameTx.v)}${cell(tx.v)}</tr>`
        : '';
    $('trial-pair').innerHTML = `<table class="trial-table">
      <thead><tr><th>Pair ${contractLink(pair)}</th><th>Deployed code</th><th>Ported</th><th>Rewritten keys</th></tr></thead>
      <tbody><tr><th scope="row"><span class="mono">get_reserves()</span></th>
        <td class="mono">${esc(read.b)}</td>${cell(onGood.v)}${cell(onBad!.v)}</tr>${txRow}</tbody></table>`;
    trial.querySelectorAll('.picked').forEach((d) => d.classList.remove('picked'));
    trial.querySelectorAll(`[data-pair="${pair}"]`).forEach((d) => d.classList.add('picked'));
  };

  // Start on a pair that a Soroswap router swap went through, then step through the other traded pairs.
  const traded = [...new Set(bad.transactions?.list.filter((t) => t.r).flatMap((t) => t.m) ?? [])];
  const swap = bad.transactions?.list.find((t) => t.r && t.fn === 'swap_exact_tokens_for_tokens');
  let at = Math.max(0, traded.indexOf(swap?.m[0] ?? ''));
  show(traded[at] ?? bad.members[0].a);
  trial.addEventListener('click', (ev) => {
    const pair = (ev.target as HTMLElement).dataset.pair;
    if (pair) show(pair);
  });
  const next = $<HTMLButtonElement>('trial-next');
  next.hidden = traded.length < 2;
  next.addEventListener('click', () => {
    at = (at + 1) % traded.length;
    show(traded[at]);
  });
}

async function renderMainnet() {
  const out = $('mainnet-out');
  let runs: MainnetRun[];
  try {
    runs = (await fetch('mainnet/soroswap.json').then((r) => r.json())).runs;
  } catch (e) {
    out.innerHTML = `<p class="error">Could not load the recorded mainnet runs: ${esc(String(e))}</p>`;
    return;
  }
  renderTrial(runs);
  out.innerHTML = runs
    .map((run, r) => {
      const c = run.counts;
      const f = run.fidelity;
      const fid = f.calls
        ? ` · ${count(f.matched ?? 0)} of ${count(f.calls)} calls on the current code matched mainnet's <span class="mono">simulateTransaction</span>${
            f.moved ? `, ${f.moved} more read state that changed on mainnet after the fork` : ''
          }`
        : '';
      const cost = costLine(run.cost, 'calls');
      const t = run.transactions;
      const traffic = !t
        ? ''
        : `<p class="tally traffic"><span class="strip">Transactions</span><span class="key key-info"></span>${
            t.counts.pass
          } pass <span class="key key-warn"></span>${t.counts.warn} warn <span class="key key-block"></span>${t.counts.block} block</p>
          <p class="meta">${count(t.n)} mainnet transactions from ledgers ${count(t.first_ledger)} to ${count(
            t.last_ledger,
          )}, each replayed with the entries it changed restored from its metadata. On the current code, ${count(t.reproduced)} of ${count(
            t.n,
          )} gave the result, events and ledger entries the chain recorded${
            t.n > t.reproduced ? `; the faded squares are the other ${count(t.n - t.reproduced)}` : ''
          }.</p>
          ${costLine(t.cost, 'transactions')}
          <div class="dots txdots">${t.list
            .map(
              (x, j) =>
                `<button class="dot dot-${x.v}${x.r ? '' : ' off'}" data-r="${r}" data-t="${j}" data-fn="${esc(x.fn)}" title="${esc(x.h)} ${word(
                  x.v,
                )}${x.r ? '' : ', differs from the chain'}" aria-label="transaction ${esc(x.h)} ${word(x.v)}"></button>`,
            )
            .join('')}</div>
          <div class="dot-detail" id="td-${r}" hidden></div>`;
      const dots = run.members
        .map(
          (m, i) =>
            `<button class="dot dot-${m.v}" data-r="${r}" data-i="${i}" title="${esc(m.a)} ${word(m.v)}" aria-label="${esc(
              m.a,
            )} ${word(m.v)}"></button>`,
        )
        .join('');
      return `<div class="run">
        <h3>${esc(run.label)}</h3>
        <p class="meta">${esc(run.change)} · candidate <span class="mono">${esc(short(run.candidate_wasm, 8))}</span> ·
          spec diff: ${run.spec_identical ? 'no change' : 'changed'}</p>
        <p class="tally"><span class="strip">Pairs</span><span class="key key-info"></span>${c.pass} pass <span class="key key-warn"></span>${c.warn} warn
          <span class="key key-block"></span>${c.block} block${fid}</p>${cost}
        <div class="dots">${dots}</div>
        <div class="dot-detail" id="dd-${r}" hidden></div>
        ${traffic}
      </div>`;
    })
    .join('');
  const first = runs[0];
  out.insertAdjacentHTML(
    'beforeend',
    `<p class="meta">Forked at mainnet ledger ${first.ledger.toLocaleString('en-US')} · calls on every pair:
      <span class="mono">${esc(first.calls.join(', '))}</span> ·
      <a href="https://github.com/zzunkie/drydock/tree/main/examples/soroswap">reports, saved forks and scripts</a></p>`,
  );
  out.querySelectorAll<HTMLButtonElement>('button.dot').forEach((b) =>
    b.addEventListener('click', () => {
      const r = Number(b.dataset.r);
      const tx = b.dataset.t !== undefined;
      const panel = $(tx ? `td-${r}` : `dd-${r}`);
      const group = tx ? `button.dot[data-r="${r}"][data-t]` : `button.dot[data-r="${r}"][data-i]`;
      out.querySelectorAll(group).forEach((d) => d.classList.remove('picked'));
      b.classList.add('picked');
      panel.innerHTML = tx ? txDetail(runs[r], Number(b.dataset.t)) : pairDetail(runs[r], Number(b.dataset.i));
      panel.hidden = false;
    }),
  );
}

async function main() {
  void renderMainnet();
  let data: { demo: Demo; reports: Map<string, Report> };
  try {
    data = await loadDemo();
  } catch (e) {
    $('matrix').innerHTML = `<p class="error">Could not load the recorded reports: ${esc(String(e))}</p>`;
    return;
  }
  const { demo, reports } = data;
  renderFacts(demo, reports.get(CANDIDATES[0].id)!);
  renderMatrix(demo, reports);
  renderGate(demo, reports);

  const manager = $<HTMLInputElement>('manager');
  const tag = $<HTMLInputElement>('tag');
  manager.value = demo.manager;
  tag.value = demo.tag;
  $('fleet-form').addEventListener('submit', (ev) => {
    ev.preventDefault();
    void renderFleet(manager.value, tag.value, demo, reports);
  });
  void renderFleet(demo.manager, demo.tag, demo, reports);
}

void main();
