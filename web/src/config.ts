export const NETWORK_PASSPHRASE = "Test SDF Network ; September 2015";
export const RPC_URL = "https://soroban-testnet.stellar.org";
export const FRIENDBOT_URL = "https://friendbot.stellar.org";
export const EXPLORER_BASE = "https://stellar.expert/explorer/testnet";

export const CONTRACTS = {
  orbitGuard: "CCO72KV5MLQZR54HLKWA5GNB2EWSYNFW4TCYG7FPZJPHUMEQM225LFEU",
  guardedTreasury: "CAAEKQXCAFG2QUA2NX5ZXAIRQ2PQVQG2E4OO23XUECBNI5HIQM4TQH7X",
  reflectorCexDex: "CCYOZJCOPG34LLQQ7N24YXBM7LL62R7ONMZ3G6WZAAYPB5OYKOMJRN63",
  redstoneBtcUsd: "CA4ANRUJLWRNEY6JT46LP2O7YM2R7HJWYWWIQUPW3WQEYXTV7GHIPC3L",
  redstoneEthUsd: "CBCT7A5D5SBYUNXYD223N7ODZGENYJPEK32XNVWM3DJ4YFIWQGZUHWIM",
};

// Public read-only simulation source (no secret key; only used for RPC simulateTransaction)
export const SIM_SOURCE_ACCOUNT = "GCCNCMD3INRZ6BSYRPPRFD73X3WDH3KK4WV2HORC4BGB7U3KX7CXTLUF";

export const ASSETS = ["BTC", "ETH", "XLM"] as const;
export type AssetCode = (typeof ASSETS)[number];

export interface ProofTx {
  label: string;
  description: string;
  outcome: "PASS" | "TRIPPED" | "DEPLOY";
  url: string;
}

export const VERIFIED_PROOFS: ProofTx[] = [
  {
    label: "Deploy OrbitGuard",
    description: "Soroban multi-oracle median & circuit-breaker contract deployed on Testnet",
    outcome: "DEPLOY",
    url: "https://stellar.expert/explorer/testnet/tx/82eb0665ccd0b775fa92b6489e0a82c925d09d84e498ce5facae06ba952187ee",
  },
  {
    label: "Deploy GuardedTreasury",
    description: "Cross-contract DeFi consumer vault linked to OrbitGuard",
    outcome: "DEPLOY",
    url: "https://stellar.expert/explorer/testnet/tx/498e6a95817e7a7787bd18575df3ed9f362db72393c30d319741ae7d691426bb",
  },
  {
    label: "Healthy Multi-Oracle Check (BTC)",
    description: "Live Reflector + RedStone + Sentinel agree within 17 bps -> PriceVerified event",
    outcome: "PASS",
    url: "https://stellar.expert/explorer/testnet/tx/9b9891eb6d3110b832107963ca9f60e0cb18e466f01ee9c2e0db53014201a48e",
  },
  {
    label: "GuardedTreasury Transfer (0.25 BTC)",
    description: "Cross-contract get_safe_price() passed -> $11,732.50 transfer executed atomically",
    outcome: "PASS",
    url: "https://stellar.expert/explorer/testnet/tx/622a7dac7745ef4165a5f1603944521df5d9171983b0bee2ebc9b9264e6d8a30",
  },
  {
    label: "Rogue Oracle Attack (+30% Spike)",
    description: "Spread hit 3,187 bps (>500 bps cap) -> CircuitBreakerTripped(DEVIATION) & Treasury blocked (#5)",
    outcome: "TRIPPED",
    url: "https://stellar.expert/explorer/testnet/tx/6d6f2ad651dd7755d554e4b71daaa6f852be07725bc962bc95497a3f0800515a",
  },
  {
    label: "Pure Live Recovery (BTC & ETH)",
    description: "Live Reflector + RedStone consensus restored (BTC 11 bps, ETH 4 bps)",
    outcome: "PASS",
    url: "https://stellar.expert/explorer/testnet/tx/8b0c3d4c9299d5e878f02ca750fa3806cb8766708350e5ae7f6aacbb59cd57ee",
  },
];
