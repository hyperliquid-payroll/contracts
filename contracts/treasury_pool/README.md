# treasury_pool

Fixed-APR, share-based (NAV) yield pool. `payroll_vault` allocates idle
employer treasury balance here through the generic `YieldPoolClient`
interface defined in `payroll_vault/src/yield_pool.rs`; this contract is
today's implementation of that interface, standing in for a real Blend
lending-pool adapter until one exists. Swapping in Blend later means
writing a contract that implements the same three calls - payroll_vault
itself doesn't change.

## API

| Function | Who | What |
|---|---|---|
| `initialize(admin, token, apr_bps)` | once | Sets admin, the pooled asset, and the fixed annualized rate. |
| `deposit(from, amount)` | depositor | Pulls `amount` via `transfer_from` (depositor must `approve` this contract as spender first) and mints shares at the current NAV. Returns shares minted. |
| `withdraw(from, shares)` | depositor | Burns `shares` and pays out their current value. Returns the amount paid. |
| `value(of)` | anyone | Current underlying value redeemable by `of`. |
| `shares(of)` / `total_shares()` | anyone | Raw share balances. |
| `total_value()` | anyone | Pool NAV, after bringing accrual up to now. |
| `fund_yield_reserve(from, amount)` | anyone | Tops up the pool's real token balance so accrued (paper) yield is actually payable - see below. |
| `set_apr_bps(bps)` / `apr_bps()` | admin | Re-rates the pool going forward. |

## Why `fund_yield_reserve` exists

`total_value` grows on paper at a fixed APR regardless of whether the
pool's real token balance can cover that growth. Without ever funding the
reserve, a `withdraw` for more than depositors' principal would simply
fail with an insufficient-balance error from the underlying token
contract. In production this reserve is what a real yield source (a
T-bill redemption desk, or the yield a Blend adapter actually earns)
continuously backs; as a standalone reference contract, callers top it up
explicitly. Tests fund it before asserting a withdrawal.

## Build & test

```bash
cargo test -p treasury_pool
cargo build --target wasm32-unknown-unknown --release -p treasury_pool
```
