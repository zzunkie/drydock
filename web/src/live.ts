// Reads a CAP-85 fleet straight from Stellar testnet RPC.
import { Address, Contract, rpc, scValToNative, xdr } from '@stellar/stellar-sdk';

const RPC_URL = 'https://soroban-testnet.stellar.org';
const server = new rpc.Server(RPC_URL);
const persistent = rpc.Durability.Persistent;

export interface LiveMember {
  address: string;
  executable: string;
  /** Ledger the member's instance was last written, which for these vaults is when it was spawned. */
  since?: number;
  /** Last ledger before the instance entry is archived. */
  liveUntil?: number;
  balance?: string;
  withdrawn?: string;
}

export interface Release {
  from: string;
  to: string;
  report: string;
  ledger: number;
}

export interface LiveFleet {
  manager: string;
  tag: string;
  wasm: string;
  tagLiveUntil?: number;
  latestLedger: number;
  release?: Release;
  members: LiveMember[];
}

export interface FleetEvent {
  name: string;
  summary: string;
  ledger: number;
  txHash: string;
}

const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
const key = (...parts: xdr.ScVal[]) => xdr.ScVal.scvVec(parts);
const sym = (s: string) => xdr.ScVal.scvSymbol(s);

async function data(contract: string, k: xdr.ScVal) {
  try {
    const entry = await server.getContractData(contract, k, persistent);
    if (entry.val.type !== 'contractData') return undefined;
    return { val: scValToNative(entry.val.value.val), liveUntil: entry.liveUntilLedgerSeq };
  } catch {
    return undefined;
  }
}

async function member(address: string): Promise<LiveMember> {
  let executable = 'unknown';
  let since: number | undefined;
  let liveUntil: number | undefined;
  try {
    const res = await server.getLedgerEntries(new Contract(address).getFootprint());
    const entry = res.entries[0];
    if (!entry || entry.val.type !== 'contractData' || entry.val.value.val.type !== 'scvContractInstance') {
      throw new Error('no instance');
    }
    since = entry.lastModifiedLedgerSeq;
    liveUntil = entry.liveUntilLedgerSeq;
    const ex = entry.val.value.val.value.executable;
    if (ex.type === 'contractExecutableExternalRef') {
      const owner = Address.fromScAddress(ex.externalRef.executableOwner).toString();
      executable = `follows tag "${ex.externalRef.tag.toString()}" of ${owner.slice(0, 6)}…`;
    } else if (ex.type === 'contractExecutableWasm') {
      executable = 'own Wasm';
    } else {
      executable = 'Stellar asset';
    }
  } catch {
    executable = 'instance not found';
  }
  const position = await data(address, key(sym('Position')));
  const p = position?.val as { balance?: bigint; withdrawn?: bigint } | undefined;
  return {
    address,
    executable,
    since,
    liveUntil,
    balance: p?.balance?.toString(),
    withdrawn: p?.withdrawn?.toString(),
  };
}

export async function readFleet(manager: string, tag: string): Promise<LiveFleet> {
  if (!manager.startsWith('C')) throw new Error('the manager must be a contract address (C…)');
  const [latest, tagEntry, members, release] = await Promise.all([
    server.getLatestLedger(),
    data(manager, xdr.ScVal.scvExecutableTag(tag)),
    data(manager, key(sym('Members'), xdr.ScVal.scvString(tag))),
    data(manager, key(sym('Release'), xdr.ScVal.scvString(tag))),
  ]);
  if (!tagEntry || !(tagEntry.val instanceof Uint8Array)) {
    throw new Error(`no executable tag "${tag}" on ${manager}`);
  }
  const addresses: string[] = Array.isArray(members?.val) ? (members!.val as string[]) : [];
  const r = release?.val as
    | { from: Uint8Array; to: Uint8Array; report: Uint8Array; ledger: number }
    | undefined;
  return {
    manager,
    tag,
    wasm: hex(tagEntry.val),
    tagLiveUntil: tagEntry.liveUntil,
    latestLedger: latest.sequence,
    release: r
      ? { from: hex(r.from), to: hex(r.to), report: hex(r.report), ledger: Number(r.ledger) }
      : undefined,
    members: await Promise.all(addresses.map(member)),
  };
}

function summarize(name: string, v: Record<string, unknown>): string {
  const h = (x: unknown) => (x instanceof Uint8Array ? hex(x).slice(0, 8) : String(x));
  switch (name) {
    case 'spawned':
      return `member ${String(v.member).slice(0, 6)}… joined`;
    case 'approved':
      return `${h(v.from)} → ${h(v.to)} approved for report ${h(v.report)}, until ledger ${v.expires}`;
    case 'upgraded':
      return `${h(v.from)} → ${h(v.to)} published to ${v.members} members, report ${h(v.report)}`;
    case 'rolled_back':
      return `${h(v.from)} → ${h(v.to)}`;
    default:
      return '';
  }
}

/** Ledger a getEvents cursor points at (the cursor starts with a TOID: ledger << 32). */
function cursorLedger(cursor: string): number {
  return Number(BigInt(cursor.split('-')[0]) >> 32n);
}

/**
 * Manager events from `from` on. RPC scans a bounded ledger range per request, so this
 * follows the cursor until it reaches the latest ledger.
 */
export async function readEvents(manager: string, from: number): Promise<FleetEvent[]> {
  const health = await server.getHealth();
  const filters: rpc.Api.EventFilter[] = [{ type: 'contract', contractIds: [manager] }];
  const events: rpc.Api.EventResponse[] = [];
  let request: rpc.Api.GetEventsRequest = {
    startLedger: Math.max(health.oldestLedger + 10, from),
    filters,
    limit: 50,
  };
  for (let page = 0; page < 14 && events.length < 50; page++) {
    const res = await server.getEvents(request);
    events.push(...res.events);
    if (!res.cursor || cursorLedger(res.cursor) >= res.latestLedger) break;
    request = { cursor: res.cursor, filters, limit: 50 };
  }
  return events.map((e) => {
    const name = String(scValToNative(e.topic[0]));
    const value = scValToNative(e.value) as Record<string, unknown>;
    return { name, summary: summarize(name, value ?? {}), ledger: e.ledger, txHash: e.txHash };
  });
}

export async function sha256Hex(url: string): Promise<string> {
  const bytes = await fetch(url, { cache: 'no-store' }).then((r) => r.arrayBuffer());
  return hex(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)));
}
