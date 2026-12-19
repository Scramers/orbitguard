# AGENTS.md — Quick Verification Commands for OrbitGuard

## Prerequisites
- Rust toolchain >= 1.91 with `wasm32v1-none` target (for WASM builds)
- Node.js >= 20 & npm (for frontend)
- No environment variables or secrets are required to run tests or the live Testnet dashboard.

## 1-Command Contract Tests
```bash
cargo test
```

## 1-Command Live Dashboard
```bash
cd web && npm install && npm run dev
```

## Production Build Check
```bash
stellar contract build && cd web && npm run build
```
