import {
  Account,
  Contract,
  Keypair,
  TransactionBuilder,
  nativeToScVal,
  rpc,
  scValToNative,
} from "@stellar/stellar-sdk";
import {
  CONTRACTS,
  FRIENDBOT_URL,
  NETWORK_PASSPHRASE,
  RPC_URL,
  SIM_SOURCE_ACCOUNT,
} from "./config";

const server = new rpc.Server(RPC_URL);

export interface FeedReading {
  feed_id: string;
  label: string;
  kind: string;
  price: bigint;
  timestamp: bigint;
  age_secs: bigint;
  fresh: boolean;
  deviation_bps: number;
  ok: boolean;
}

export interface GuardStatus {
  asset: string;
  healthy: boolean;
  breaker_tripped: boolean;
  trip_reason: string;
  median: bigint;
  decimals: number;
  spread_bps: number;
  active_feeds: number;
  min_quorum: number;
  max_staleness_secs: bigint;
  max_deviation_bps: number;
  evaluated_at: bigint;
  feeds: FeedReading[];
}

export interface VaultState {
  asset: string;
  balance_e8: bigint;
  executed_count: number;
  guard_address: string;
  max_single_usd_e8: bigint;
}

function normalizeKind(k: unknown): string {
  if (typeof k === "string") return k;
  if (Array.isArray(k) && k.length > 0) return String(k[0]);
  if (k && typeof k === "object") {
    const tag = (k as Record<string, unknown>).tag;
    if (tag) return String(tag);
  }
  return "Unknown";
}

function parseGuardStatus(raw: any): GuardStatus {
  return {
    asset: String(raw.asset),
    healthy: Boolean(raw.healthy),
    breaker_tripped: Boolean(raw.breaker_tripped),
    trip_reason: String(raw.trip_reason),
    median: BigInt(raw.median ?? 0),
    decimals: Number(raw.decimals ?? 8),
    spread_bps: Number(raw.spread_bps ?? 0),
    active_feeds: Number(raw.active_feeds ?? 0),
    min_quorum: Number(raw.min_quorum ?? 0),
    max_staleness_secs: BigInt(raw.max_staleness_secs ?? 0),
    max_deviation_bps: Number(raw.max_deviation_bps ?? 0),
    evaluated_at: BigInt(raw.evaluated_at ?? 0),
    feeds: (raw.feeds || []).map((f: any) => ({
      feed_id: String(f.feed_id),
      label: String(f.label),
      kind: normalizeKind(f.kind),
      price: BigInt(f.price ?? 0),
      timestamp: BigInt(f.timestamp ?? 0),
      age_secs: BigInt(f.age_secs ?? 0),
      fresh: Boolean(f.fresh),
      deviation_bps: Number(f.deviation_bps ?? 0),
      ok: Boolean(f.ok),
    })),
  };
}

async function simulateRead(contractId: string, method: string, args: any[]): Promise<any> {
  const contract = new Contract(contractId);
  const dummyAccount = new Account(SIM_SOURCE_ACCOUNT, "0");
  const tx = new TransactionBuilder(dummyAccount, {
    fee: "100",
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(contract.call(method, ...args))
    .setTimeout(30)
    .build();

  const sim = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(sim)) {
    throw new Error(sim.error);
  }
  if (!sim.result) {
    throw new Error("Empty simulation result");
  }
  return scValToNative(sim.result.retval);
}

export async function fetchGuardStatus(asset: string): Promise<GuardStatus> {
  const raw = await simulateRead(CONTRACTS.orbitGuard, "get_guard_status", [
    nativeToScVal(asset, { type: "symbol" }),
  ]);
  return parseGuardStatus(raw);
}

export async function simulateAttackOverride(
  asset: string,
  feedId: string,
  overridePriceE8: bigint,
  overrideTsSecs: bigint
): Promise<GuardStatus> {
  const raw = await simulateRead(CONTRACTS.orbitGuard, "simulate_with_override", [
    nativeToScVal(asset, { type: "symbol" }),
    nativeToScVal(feedId, { type: "symbol" }),
    nativeToScVal(overridePriceE8, { type: "i128" }),
    nativeToScVal(overrideTsSecs, { type: "u64" }),
  ]);
  return parseGuardStatus(raw);
}

export async function fetchVaultState(asset: string): Promise<VaultState> {
  const raw = await simulateRead(CONTRACTS.guardedTreasury, "get_vault_state", [
    nativeToScVal(asset, { type: "symbol" }),
  ]);
  return {
    asset: String(raw.asset),
    balance_e8: BigInt(raw.balance_e8 ?? 0),
    executed_count: Number(raw.executed_count ?? 0),
    guard_address: String(raw.guard_address),
    max_single_usd_e8: BigInt(raw.max_single_usd_e8 ?? 0),
  };
}

/**
 * 1-Click Zero-Wallet Demo:
 * Generates an ephemeral testnet keypair in-browser, funds it via Friendbot,
 * and submits a real on-chain check_and_record(asset) transaction to Stellar Testnet!
 */
export async function runZeroWalletOnChainCheck(
  asset: string,
  onProgress: (msg: string) => void
): Promise<{ txHash: string; publicKey: string; status: GuardStatus }> {
  onProgress("Generating ephemeral Stellar Testnet keypair...");
  const kp = Keypair.random();

  onProgress("Funding ephemeral keypair via Friendbot (free test XLM)...");
  const fb = await fetch(`${FRIENDBOT_URL}?addr=${encodeURIComponent(kp.publicKey())}`);
  if (!fb.ok) {
    throw new Error(`Friendbot failed (${fb.status})`);
  }

  onProgress("Loading account sequence & preparing Soroban transaction...");
  const account = await server.getAccount(kp.publicKey());
  const contract = new Contract(CONTRACTS.orbitGuard);
  const tx = new TransactionBuilder(account, {
    fee: "100000",
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(
      contract.call("check_and_record", nativeToScVal(asset, { type: "symbol" }))
    )
    .setTimeout(60)
    .build();

  const prepared = await server.prepareTransaction(tx);
  prepared.sign(kp);

  onProgress("Submitting signed transaction to Stellar Testnet RPC...");
  const sendRes = await server.sendTransaction(prepared);
  if (sendRes.status === "ERROR") {
    throw new Error(`Transaction rejected: ${JSON.stringify(sendRes.errorResult)}`);
  }

  onProgress("Waiting for ledger finality (~5s)...");
  const hash = sendRes.hash;
  for (let i = 0; i < 20; i++) {
    await new Promise((r) => setTimeout(r, 1500));
    const got = await server.getTransaction(hash);
    if (got.status === "SUCCESS") {
      const retval = got.returnValue ? scValToNative(got.returnValue) : null;
      const status = retval ? parseGuardStatus(retval) : await fetchGuardStatus(asset);
      return { txHash: hash, publicKey: kp.publicKey(), status };
    }
    if (got.status === "FAILED") {
      throw new Error(`Transaction failed on-chain: ${hash}`);
    }
  }
  throw new Error(`Timed out waiting for tx ${hash}`);
}

export function formatUsdE8(val: bigint): string {
  const num = Number(val) / 1e8;
  if (num >= 100) {
    return num.toLocaleString("en-US", {
      style: "currency",
      currency: "USD",
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    });
  }
  return num.toLocaleString("en-US", {
    style: "currency",
    currency: "USD",
    minimumFractionDigits: 4,
    maximumFractionDigits: 6,
  });
}

export function formatAge(secs: bigint): string {
  const n = Number(secs);
  if (n > 1e12) return "N/A";
  if (n < 60) return `${n}s ago`;
  if (n < 3600) return `${Math.floor(n / 60)}m ${n % 60}s ago`;
  return `${(n / 3600).toFixed(1)}h ago`;
}
