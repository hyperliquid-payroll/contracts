# Hyper-Liquid Payroll — contracts

Soroban (Rust) contracts for *Autonomous Cross-Border Treasury & Yield-Streaming Protocol*.

## Overview

Employers deposit USDC into a Soroban vault that routes idle treasury capital into Stellar-native yield sources (Blend lending pools, tokenized T-bills). Employee balances accrue per ledger close (~5s). On withdrawal, SEP-24/SEP-31 anchors and Stellar's path-payment engine unwrap accrued yield-bearing shares and settle in the worker's local currency (NGNC, ARST, etc.) straight to mobile money or bank rails.

## Layout

```
contracts/
  payroll_vault/      Streaming payroll vault: deposits, per-ledger yield accrual, path-payment withdrawal hooks.
```

## Build & test

```bash
cargo build --target wasm32-unknown-unknown --release
cargo test
```

## Deploy (testnet, example)

```bash
soroban contract deploy \
  --wasm target/wasm32-unknown-unknown/release/payroll_vault.wasm \
  --network testnet \
  --source <identity>
```

## Status

Boilerplate scaffold: `initialize`/`admin` wiring and a single passing test
are in place. The core mechanic described above is not yet implemented.
