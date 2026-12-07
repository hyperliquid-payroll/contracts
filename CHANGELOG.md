# Changelog

Notable changes to the `payroll_vault` and `treasury_pool` contracts.

## Unreleased

### Added
- `payroll_vault`: employer treasury (register/deposit/balance), employee
  streaming (register/batch-register/update-rate/remove/claim), a protocol
  fee on claims, pause/admin controls, yield allocation against a
  configurable pool, and an on-chain employee roster per employer.
- `treasury_pool`: a fixed-APR, share-based (NAV) yield pool implementing
  the generic deposit/withdraw/value interface `payroll_vault` allocates
  into - the reference yield source until a Blend adapter exists.
- Contract events for every state-changing call, for off-chain indexing.
- Cross-contract integration tests covering the full deposit → stream →
  claim → yield-allocation lifecycle against a real `treasury_pool`
  instance (not a mock).
- `list_employees` on-chain employee roster per employer, and
  `update_employee_rate` (settles old-rate accrual before the new rate
  takes effect).
- `contractmeta!` description embedded in both compiled wasm binaries.
- Explicit `mock_auths()`-based tests (not just `mock_all_auths()`) on
  every fund-moving entry point, proving the authorized address is
  actually checked.
- `scripts/deploy.sh` and a `Makefile`.

### Fixed
- Pinned `ed25519-dalek` to 2.2.0; an unconstrained transitive resolution
  pulled in a version incompatible with `soroban-env-host`'s test RNG path.
- `treasury_pool::deposit` now pulls via `transfer_from` instead of
  `transfer`: a contract's self-authorization only covers calls it
  directly makes, so a second hop (the pool calling the token contract on
  a caller's behalf) needs an explicit `approve` first.
- CI's `working-directory`/`paths` filters assumed a monorepo layout this
  standalone repo doesn't have.
- `fee::split`, all three of `treasury_pool`'s NAV functions, and
  `allocation::yield_value`'s proportional split now use saturating
  arithmetic; they used plain multiplication while
  `payroll_vault::accrual`'s own multiplication already guarded against
  the identical overflow risk for the same reason - an extreme (if
  unrealistic) amount could otherwise panic the contract instead of
  producing a saturated result.

### Known limitations
- No real Blend lending-pool adapter yet.
- No SEP-24/SEP-31 anchor hand-off on-chain - that's brokered by `backend`.
