# Hyper-Liquid Payroll — contracts

Soroban (Rust) contracts for *Autonomous Cross-Border Treasury & Yield-Streaming Protocol*.

## Overview

Employers deposit USDC into `payroll_vault`. Idle balance can be routed into
a yield source — `treasury_pool` today, a Blend lending-pool adapter later —
so treasury capital earns yield instead of sitting idle between pay cycles.
Employees stream a salary at a fixed rate out of their employer's balance
and claim it at any time; SEP-24/SEP-31 anchor hand-off and local-currency
settlement are brokered off-chain by the `backend` indexer, which watches
this contract's events.

## Layout

```
contracts/
  payroll_vault/   Core protocol: employer treasury, employee streams, claims,
                    protocol fee, pause/admin controls, yield allocation.
  treasury_pool/    Fixed-APR yield pool implementing the generic deposit/
                    withdraw/value interface payroll_vault allocates into.
                    Stands in for a Blend adapter until that integration lands.
```

## payroll_vault API

| Function | Who | What |
|---|---|---|
| `initialize(admin, token)` | once | Sets admin and the deposit/payout asset. |
| `register_employer(employer)` | employer | Opens an empty treasury account. |
| `deposit(employer, amount)` | employer | Transfers `amount` of `token` into the employer's balance. |
| `register_employee(employer, employee, rate_per_second)` | employer | Opens a salary stream against the employer's balance. |
| `batch_register_employees(employer, entries)` | employer | Same, for a `Vec<(Address, rate)>` in one call. |
| `update_employee_rate(employer, employee, new_rate)` | employer | Settles accrual at the old rate, then changes it. |
| `remove_employee(caller, employee)` | employer or employee | Ends a stream. |
| `list_employees(employer)` | anyone | On-chain roster, kept in sync independent of the off-chain indexer. |
| `claimable(employee)` | anyone | Read-only preview of the current claim amount. |
| `claim(employee)` | employee | Settles streamed salary, minus the protocol fee. |
| `allocate_to_yield(employer, amount)` | employer | Moves idle balance into the configured yield pool. |
| `divest_from_yield(employer, shares)` | employer | Redeems pool shares back into idle balance. |
| `employer_yield_value(employer)` | anyone | Current value of the employer's yield-pool position. |
| `set_paused(bool)` / `is_paused()` | admin | Halts deposits/claims/allocations in an emergency. |
| `set_fee_bps(bps)` / `fee_bps()` | admin | Protocol fee charged on claims. |
| `withdraw_fees(to)` / `fees_accrued()` | admin | Collects fee revenue. |
| `set_yield_pool(pool)` / `yield_pool()` | admin | Configures which yield pool to route allocations through. |
| `transfer_admin(new_admin)` | admin | Rotates admin control. |

Every state-changing call publishes an event (see `payroll_vault/src/events.rs`)
for the indexer to pick up instead of polling storage.

Authorization is tested two ways: most tests use `mock_all_auths()` for
setup convenience, but the auth check on every fund-moving entry point
(`claim`, `register_employer`, `allocate_to_yield`, `divest_from_yield`,
`set_paused`, and `treasury_pool`'s `deposit`/`withdraw`) also has a
dedicated test built with `mock_auths()` against an explicit wrong
signer, proving the right address is actually checked - not just that
`require_auth()` is called somewhere.

## Build & test

```bash
cargo test                                          # all unit + integration tests
cargo clippy --all-targets                          # lints
cargo build --target wasm32-unknown-unknown --release
```

## Deploy (testnet, example)

```bash
scripts/deploy.sh testnet <identity>
```

Builds both contracts, deploys them, and prints the two contract IDs
along with the `initialize`/`set_yield_pool` calls needed to wire them
together and the env vars `backend`/`frontend` expect them in.

## Status

Core protocol is implemented and tested: employer treasury, employee
streaming, claims with a protocol fee, pause/admin controls, and yield
allocation into a real (test-registered) `treasury_pool` instance,
including the proportional-share accounting across multiple employers.

Not yet implemented: a real Blend lending-pool adapter (treasury_pool is
the reference yield source until that lands), and the SEP-24/SEP-31 anchor
hand-off, which lives in `backend`.
