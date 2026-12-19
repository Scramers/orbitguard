import { useCallback, useEffect, useState } from "react";
import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  ExternalLink,
  RefreshCw,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Vault,
  Zap,
} from "lucide-react";
import {
  ASSETS,
  AssetCode,
  CONTRACTS,
  EXPLORER_BASE,
  VERIFIED_PROOFS,
} from "./config";
import {
  GuardStatus,
  VaultState,
  fetchGuardStatus,
  fetchVaultState,
  formatAge,
  formatUsdE8,
  runZeroWalletOnChainCheck,
  simulateAttackOverride,
} from "./stellar";

export function App() {
  const [asset, setAsset] = useState<AssetCode>("BTC");
  const [status, setStatus] = useState<GuardStatus | null>(null);
  const [vault, setVault] = useState<VaultState | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [simMode, setSimMode] = useState<string | null>(null);

  const [txRunning, setTxRunning] = useState(false);
  const [txProgress, setTxProgress] = useState<string>("");
  const [lastLiveTx, setLastLiveTx] = useState<{
    txHash: string;
    publicKey: string;
  } | null>(null);

  const loadLive = useCallback(async (target: AssetCode) => {
    setLoading(true);
    setError(null);
    setSimMode(null);
    try {
      const [g, v] = await Promise.all([
        fetchGuardStatus(target),
        fetchVaultState(target),
      ]);
      setStatus(g);
      setVault(v);
    } catch (e: any) {
      setError(e?.message || String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    loadLive(asset);
  }, [asset, loadLive]);

  const runSimulation = async (
    label: string,
    mode: "spike" | "crash" | "stale"
  ) => {
    if (!status || status.feeds.length === 0) return;
    setLoading(true);
    setError(null);
    try {
      const targetFeed = status.feeds[status.feeds.length - 1];
      const basePrice = targetFeed.price > 0n ? targetFeed.price : status.median;
      const now = status.evaluated_at;
      let nextPrice = basePrice;
      let nextTs = now;

      if (mode === "spike") {
        nextPrice = (basePrice * 128n) / 100n; // +28% rogue spike
      } else if (mode === "crash") {
        nextPrice = (basePrice * 75n) / 100n; // -25% flash crash
      } else if (mode === "stale") {
        nextTs = now > 172800n ? now - 172800n : 1n; // 48h stale
      }

      const simStatus = await simulateAttackOverride(
        asset,
        targetFeed.feed_id,
        nextPrice,
        nextTs
      );
      setStatus(simStatus);
      setSimMode(label);
    } catch (e: any) {
      setError(e?.message || String(e));
    } finally {
      setLoading(false);
    }
  };

  const handleZeroWalletTx = async () => {
    setTxRunning(true);
    setError(null);
    setLastLiveTx(null);
    try {
      const res = await runZeroWalletOnChainCheck(asset, setTxProgress);
      setLastLiveTx({ txHash: res.txHash, publicKey: res.publicKey });
      setStatus(res.status);
      setSimMode(null);
      setTxProgress("Confirmed on Stellar Testnet!");
    } catch (e: any) {
      setError(e?.message || String(e));
      setTxProgress("");
    } finally {
      setTxRunning(false);
    }
  };

  const spreadPct = status
    ? Math.min(100, (status.spread_bps / Math.max(1, status.max_deviation_bps)) * 100)
    : 0;

  return (
    <div className="page">
      <header className="topbar">
        <div className="brand">
          <div className="logo">
            <Shield size={22} />
          </div>
          <div>
            <h1>OrbitGuard</h1>
            <p className="subtitle">
              Multi-Oracle Median &amp; Circuit Breaker on Stellar Soroban (Protocol 30)
            </p>
          </div>
        </div>
        <div className="top-actions">
          <span className="pill live">
            <span className="dot" /> Stellar Testnet RPC
          </span>
          <a
            className="btn ghost"
            href={`${EXPLORER_BASE}/contract/${CONTRACTS.orbitGuard}`}
            target="_blank"
            rel="noreferrer"
          >
            Contract <ExternalLink size={14} />
          </a>
          <button
            className="btn ghost"
            onClick={() => loadLive(asset)}
            disabled={loading}
          >
            <RefreshCw size={14} className={loading ? "spin" : ""} /> Refresh
          </button>
        </div>
      </header>

      <main className="container">
        <section className="asset-bar">
          <div className="tabs">
            {ASSETS.map((a) => (
              <button
                key={a}
                className={`tab ${asset === a ? "active" : ""}`}
                onClick={() => setAsset(a)}
              >
                {a} / USD
              </button>
            ))}
          </div>
          {simMode && (
            <div className="sim-banner">
              <AlertTriangle size={15} />
              <span>
                Live RPC What-If Simulation: <strong>{simMode}</strong>
              </span>
              <button className="link-btn" onClick={() => loadLive(asset)}>
                Reset to Live
              </button>
            </div>
          )}
        </section>

        {error && (
          <div className="alert error">
            <AlertTriangle size={16} />
            <span>{error}</span>
          </div>
        )}

        {status && (
          <>
            <section className="grid-hero">
              <div className={`card hero ${status.healthy ? "ok" : "tripped"}`}>
                <div className="card-head">
                  <span className="eyebrow">{status.asset}/USD GUARDED MEDIAN</span>
                  <span className={`badge ${status.healthy ? "ok" : "bad"}`}>
                    {status.healthy ? (
                      <>
                        <ShieldCheck size={14} /> HEALTHY
                      </>
                    ) : (
                      <>
                        <ShieldAlert size={14} /> BREAKER TRIPPED ({status.trip_reason})
                      </>
                    )}
                  </span>
                </div>
                <div className="big-price">
                  {status.median > 0n ? formatUsdE8(status.median) : "BLOCKED"}
                </div>
                <div className="meta-row">
                  <span>
                    Active Fresh Feeds:{" "}
                    <strong>
                      {status.active_feeds} / {status.min_quorum} quorum
                    </strong>
                  </span>
                  <span>
                    Max Staleness:{" "}
                    <strong>{Number(status.max_staleness_secs) / 3600}h</strong>
                  </span>
                  <span>
                    Ledger Time:{" "}
                    <strong>
                      {new Date(Number(status.evaluated_at) * 1000).toLocaleTimeString()}
                    </strong>
                  </span>
                </div>
              </div>

              <div className="card gauge-card">
                <div className="card-head">
                  <span className="eyebrow">DEVIATION SPREAD</span>
                  <Activity size={16} className="muted" />
                </div>
                <div className="spread-num">
                  <span className={status.spread_bps > status.max_deviation_bps ? "text-bad" : "text-ok"}>
                    {status.spread_bps} bps
                  </span>
                  <span className="muted small">
                    {" "}
                    / {status.max_deviation_bps} bps max ({(status.max_deviation_bps / 100).toFixed(1)}%)
                  </span>
                </div>
                <div className="bar-track">
                  <div
                    className={`bar-fill ${status.spread_bps > status.max_deviation_bps ? "bad" : "ok"}`}
                    style={{ width: `${spreadPct}%` }}
                  />
                </div>
                <p className="muted small">
                  Computes exact on-chain median across independent oracle providers
                  (Reflector SEP-40 + RedStone) and atomically halts downstream DeFi if
                  any fresh feed deviates beyond threshold.
                </p>
              </div>
            </section>

            <section className="card">
              <div className="card-head">
                <h2>Live On-Chain Oracle Feeds ({status.asset})</h2>
                <span className="muted small">Normalized to 8 decimals (USD)</span>
              </div>
              <div className="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th>Feed</th>
                      <th>Adapter</th>
                      <th>Price (USD)</th>
                      <th>Freshness</th>
                      <th>Deviation</th>
                      <th>Status</th>
                    </tr>
                  </thead>
                  <tbody>
                    {status.feeds.map((f) => (
                      <tr key={f.feed_id}>
                        <td>
                          <strong>{f.label}</strong>{" "}
                          <code className="dim">{f.feed_id}</code>
                        </td>
                        <td>
                          <span className="tag">{f.kind}</span>
                        </td>
                        <td className="mono">{formatUsdE8(f.price)}</td>
                        <td className="mono">
                          {formatAge(f.age_secs)}{" "}
                          {!f.fresh && <span className="text-bad">(STALE)</span>}
                        </td>
                        <td className="mono">{f.deviation_bps} bps</td>
                        <td>
                          {f.ok ? (
                            <span className="badge ok">OK</span>
                          ) : !f.fresh ? (
                            <span className="badge bad">STALE</span>
                          ) : (
                            <span className="badge bad">OUTLIER</span>
                          )}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </section>

            <section className="grid-two">
              <div className="card">
                <div className="card-head">
                  <h2>
                    <Zap size={17} /> Interactive Attack Simulator
                  </h2>
                  <span className="muted small">Zero-Wallet Soroban RPC</span>
                </div>
                <p className="muted small">
                  Test <code>orbit_guard.simulate_with_override()</code> directly against
                  live Reflector &amp; RedStone testnet feeds—no wallet extension needed:
                </p>
                <div className="btn-grid">
                  <button
                    className="btn danger"
                    disabled={loading}
                    onClick={() => runSimulation("+28% Rogue Oracle Spike", "spike")}
                  >
                    Simulate +28% Spike
                  </button>
                  <button
                    className="btn danger"
                    disabled={loading}
                    onClick={() => runSimulation("-25% Flash Crash", "crash")}
                  >
                    Simulate -25% Crash
                  </button>
                  <button
                    className="btn warn"
                    disabled={loading}
                    onClick={() => runSimulation("48h Stale Oracle Feed", "stale")}
                  >
                    Simulate Stale Feed
                  </button>
                  <button
                    className="btn ghost"
                    disabled={loading}
                    onClick={() => loadLive(asset)}
                  >
                    Reset Live Feeds
                  </button>
                </div>

                <hr className="divider" />

                <div className="zero-wallet">
                  <div>
                    <h3>
                      <Sparkles size={15} /> 1-Click Live Testnet Transaction
                    </h3>
                    <p className="muted small">
                      Generates an ephemeral keypair, funds it via Friendbot, and submits
                      a real <code>check_and_record({asset})</code> tx on Stellar Testnet.
                    </p>
                  </div>
                  <button
                    className="btn primary"
                    disabled={txRunning}
                    onClick={handleZeroWalletTx}
                  >
                    {txRunning ? "Running on Testnet..." : `Verify ${asset} On-Chain Now`}
                  </button>
                  {txProgress && <div className="progress-note">{txProgress}</div>}
                  {lastLiveTx && (
                    <div className="tx-result">
                      <CheckCircle2 size={15} />
                      <span>Tx Confirmed: </span>
                      <a
                        href={`${EXPLORER_BASE}/tx/${lastLiveTx.txHash}`}
                        target="_blank"
                        rel="noreferrer"
                      >
                        {lastLiveTx.txHash.slice(0, 16)}... <ExternalLink size={12} />
                      </a>
                    </div>
                  )}
                </div>
              </div>

              <div className="card">
                <div className="card-head">
                  <h2>
                    <Vault size={17} /> GuardedTreasury Consumer Vault
                  </h2>
                  <a
                    className="muted small link"
                    href={`${EXPLORER_BASE}/contract/${CONTRACTS.guardedTreasury}`}
                    target="_blank"
                    rel="noreferrer"
                  >
                    Explorer <ExternalLink size={12} />
                  </a>
                </div>
                <p className="muted small">
                  A live DeFi consumer contract that calls{" "}
                  <code>orbit_guard.get_safe_price()</code> cross-contract before
                  releasing any transfer.
                </p>
                {vault && (
                  <div className="vault-stats">
                    <div className="stat">
                      <span className="muted small">Vault Balance ({vault.asset})</span>
                      <strong>{(Number(vault.balance_e8) / 1e8).toFixed(4)} {vault.asset}</strong>
                    </div>
                    <div className="stat">
                      <span className="muted small">Executed Transfers</span>
                      <strong>{vault.executed_count}</strong>
                    </div>
                    <div className="stat">
                      <span className="muted small">Max Single Transfer</span>
                      <strong>{formatUsdE8(vault.max_single_usd_e8)}</strong>
                    </div>
                  </div>
                )}
                <div className={`gate-box ${status.healthy ? "ok" : "bad"}`}>
                  {status.healthy ? (
                    <>
                      <ShieldCheck size={18} />
                      <div>
                        <strong>Execution Gate: OPEN</strong>
                        <p>
                          Cross-contract <code>get_safe_price({asset})</code> passes.
                          Collateralized transfers execute atomically.
                        </p>
                      </div>
                    </>
                  ) : (
                    <>
                      <ShieldAlert size={18} />
                      <div>
                        <strong>Execution Gate: BLOCKED (Error #5 GuardBlocked)</strong>
                        <p>
                          Circuit breaker tripped ({status.trip_reason}). Any{" "}
                          <code>execute_guarded_transfer()</code> call reverts on-chain,
                          protecting vault funds from bad-oracle drains.
                        </p>
                      </div>
                    </>
                  )}
                </div>
              </div>
            </section>
          </>
        )}

        <section className="card">
          <div className="card-head">
            <h2>Verified Stellar Testnet Proof Ledger</h2>
            <span className="muted small">Real on-chain transactions on Stellar Expert</span>
          </div>
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th>Milestone</th>
                  <th>On-Chain Evidence</th>
                  <th>Result</th>
                  <th>Explorer</th>
                </tr>
              </thead>
              <tbody>
                {VERIFIED_PROOFS.map((p) => (
                  <tr key={p.url}>
                    <td><strong>{p.label}</strong></td>
                    <td className="muted">{p.description}</td>
                    <td>
                      <span
                        className={`badge ${
                          p.outcome === "PASS"
                            ? "ok"
                            : p.outcome === "TRIPPED"
                            ? "bad"
                            : "info"
                        }`}
                      >
                        {p.outcome}
                      </span>
                    </td>
                    <td>
                      <a
                        className="link"
                        href={p.url}
                        target="_blank"
                        rel="noreferrer"
                      >
                        View Tx <ExternalLink size={12} />
                      </a>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      </main>
    </div>
  );
}
