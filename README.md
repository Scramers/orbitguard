# OrbitGuard — Multi-Oracle Price Guard & Circuit Breaker on Stellar Soroban

> Built for **Stellar Hacks: Full Orbit** (Protocol 30 "Bell" / Soroban Rust SDK 30.1).

OrbitGuard is a reusable on-chain **multi-oracle medianizer and circuit breaker** for Stellar DeFi. Instead of trusting a single price feed, any lending market, stablecoin vault, or payment router calls `orbit_guard.get_safe_price(asset)` cross-contract. OrbitGuard queries multiple independent on-chain oracles (**live Reflector SEP-40** + **live RedStone** on Stellar Testnet, plus configurable secondary/push feeds), normalizes decimals to canonical 8-decimal USD, computes the exact **median**, and **atomically halts execution** if feeds go stale, fail quorum, breach price bounds, or diverge beyond the configured basis-point threshold.

---

## Why Stellar DeFi Needs OrbitGuard

- **Single-oracle risk:** With $5B+ in real-world assets and rapidly growing lending/DEX volume on Stellar (Blend, Templar, XOXNO, Curve), a single stale feed or flash manipulation can drain a vault in one ledger.
- **Drop-in safety primitive:** OrbitGuard acts as a single audited-pattern guard contract that wraps Reflector (14 decimals, seconds) and RedStone (8 decimals, milliseconds) behind one clean `SafePrice` interface.
- **Verifiable protection:** Includes `GuardedTreasury`, a real cross-contract DeFi consumer that proves healthy transfers execute cleanly while rogue oracle spikes are blocked atomically on-chain.

---

## Architecture

```mermaid
flowchart LR
    R1["Reflector CEX/DEX Oracle<br/>(Live Testnet SEP-40, 14 dec)"] --> OG
    R2["RedStone Price Feeds<br/>(Live Testnet BTC/ETH, 8 dec)"] --> OG
    R3["Secondary / Sentinel Feed<br/>(Push Adapter for Quorum & Demo)"] --> OG

    OG["OrbitGuard Contract<br/>(Soroban Rust)<br/>• Normalize to 8 dec USD<br/>• Freshness & Quorum check<br/>• Exact Median & Spread bps<br/>• Bounds & Circuit Breaker"]

    OG -- "get_safe_price(asset)<br/>Ok(SafePrice) / Err(GuardError)" --> GT["GuardedTreasury Contract<br/>(DeFi Consumer Vault)<br/>• Cross-contract check<br/>• USD notional cap<br/>• Atomic revert on trip"]

    OG -- "get_guard_status() /<br/>simulate_with_override()" --> UI["OrbitGuard Live Dashboard<br/>(Vite + React + Stellar SDK)<br/>• Live RPC telemetry<br/>• Zero-wallet attack simulator<br/>• 1-click Friendbot tx demo"]
```

---

## Live Stellar Testnet Deployments & On-Chain Proofs

All contracts are live on **Stellar Testnet** (`Test SDF Network ; September 2015`, RPC `https://soroban-testnet.stellar.org`). Full machine-readable manifest: [`deployments.testnet.json`](./deployments.testnet.json).

### Deployed Contracts

| Contract | Testnet Contract ID | Explorer |
| --- | --- | --- |
| **OrbitGuard** | `CCO72KV5MLQZR54HLKWA5GNB2EWSYNFW4TCYG7FPZJPHUMEQM225LFEU` | [View on Stellar Expert](https://stellar.expert/explorer/testnet/contract/CCO72KV5MLQZR54HLKWA5GNB2EWSYNFW4TCYG7FPZJPHUMEQM225LFEU) |
| **GuardedTreasury** | `CAAEKQXCAFG2QUA2NX5ZXAIRQ2PQVQG2E4OO23XUECBNI5HIQM4TQH7X` | [View on Stellar Expert](https://stellar.expert/explorer/testnet/contract/CAAEKQXCAFG2QUA2NX5ZXAIRQ2PQVQG2E4OO23XUECBNI5HIQM4TQH7X) |

### Connected Live Testnet Oracles

| Oracle | Testnet Contract ID | Assets |
| --- | --- | --- |
| **Reflector CEX/DEX (SEP-40)** | `CCYOZJCOPG34LLQQ7N24YXBM7LL62R7ONMZ3G6WZAAYPB5OYKOMJRN63` | BTC, ETH, XLM |
| **RedStone BTC/USD** | `CA4ANRUJLWRNEY6JT46LP2O7YM2R7HJWYWWIQUPW3WQEYXTV7GHIPC3L` | BTC |
| **RedStone ETH/USD** | `CBCT7A5D5SBYUNXYD223N7ODZGENYJPEK32XNVWM3DJ4YFIWQGZUHWIM` | ETH |

### Verified On-Chain Transaction Proofs

| Scenario | Verified Result | Stellar Expert Proof |
| --- | --- | --- |
| Deploy `OrbitGuard` | Deployed & initialized | [`82eb0665...`](https://stellar.expert/explorer/testnet/tx/82eb0665ccd0b775fa92b6489e0a82c925d09d84e498ce5facae06ba952187ee) |
| Deploy `GuardedTreasury` | Deployed & linked to OrbitGuard | [`498e6a95...`](https://stellar.expert/explorer/testnet/tx/498e6a95817e7a7787bd18575df3ed9f362db72393c30d319741ae7d691426bb) |
| Healthy Multi-Oracle Check (BTC) | Live Reflector + RedStone + Sentinel agree within **17 bps** (`PriceVerified`) | [`9b9891eb...`](https://stellar.expert/explorer/testnet/tx/9b9891eb6d3110b832107963ca9f60e0cb18e466f01ee9c2e0db53014201a48e) |
| GuardedTreasury Transfer (0.25 BTC) | Cross-contract `get_safe_price()` passed -> **$11,732.50** transfer executed | [`622a7dac...`](https://stellar.expert/explorer/testnet/tx/622a7dac7745ef4165a5f1603944521df5d9171983b0bee2ebc9b9264e6d8a30) |
| Rogue Oracle Attack (+30% Spike) | Spread hit **3,187 bps** (>500 bps cap) -> `CircuitBreakerTripped(DEVIATION)` & Treasury blocked (`Error(Contract, #5) GuardBlocked`) | [`6d6f2ad6...`](https://stellar.expert/explorer/testnet/tx/6d6f2ad651dd7755d554e4b71daaa6f852be07725bc962bc95497a3f0800515a) |
| Recovery (Pure Live Oracles, BTC) | Live Reflector + RedStone consensus restored (**11 bps** spread) | [`8b0c3d4c...`](https://stellar.expert/explorer/testnet/tx/8b0c3d4c9299d5e878f02ca750fa3806cb8766708350e5ae7f6aacbb59cd57ee) |
| Live Multi-Oracle Check (ETH) | Live Reflector + RedStone consensus (**4 bps** spread) | [`9e3f2ef6...`](https://stellar.expert/explorer/testnet/tx/9e3f2ef6ded70431481563ec077c735317839ba882cc8100d6729af695061f98) |

---

## How to Run & Verify (1 Command)

### 1. Run all Rust / Soroban unit & cross-contract tests (9 tests)
```bash
cargo test
```

### 2. Run the Live Dashboard locally (connects directly to Stellar Testnet RPC, no wallet or env vars required)
```bash
cd web && npm install && npm run dev
```
Open `http://localhost:5173`. You can inspect live Reflector + RedStone prices on **BTC / ETH / XLM**, run zero-wallet **What-If Attack Simulations** (`simulate_with_override`), or click **Verify On-Chain Now** to generate an ephemeral Friendbot-funded testnet keypair and submit a real `check_and_record` transaction.

### 3. Build production WASM contracts & frontend
```bash
stellar contract build
cd web && npm run build
```

---

## Honest Status & Scope Note

- **Live on-chain oracle feeds:** `BTC` and `ETH` query the **real, live Stellar Testnet Reflector SEP-40** and **RedStone** contracts cross-contract on every call.
- **Secondary / Demo push feed (`sentinel`):** Included as an admin-pushable `FeedKind::Push` adapter so we can demonstrate rogue-oracle manipulation and staleness attacks deterministically on Testnet without waiting for a real oracle outage. For `BTC`, the `sentinel` feed is disabled after the attack demo so `BTC` and `ETH` run 100% on live Reflector + RedStone feeds. `XLM` pairs live Reflector with a `sentinel` feed because RedStone does not currently expose a standalone XLM per-asset feed on Testnet.
- **GuardedTreasury balances:** Tracked as internal vault accounting (`deposit_vault`) rather than wrapping a real SAC token transfer so judges can test the cross-contract price guard flow without needing test token trustlines.

## License

MIT
