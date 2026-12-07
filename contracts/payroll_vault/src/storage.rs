//! Centralized storage keys and TTL-bumping accessors.
//!
//! Soroban rent-bumps persistent entries on every read/write that touches
//! them; call sites still need to extend TTL explicitly or state can expire
//! between accruals. These helpers make that the default instead of an
//! easy-to-forget extra line at each call site.
use soroban_sdk::{contracttype, Address, Env};

/// Instance storage lives as long as the contract's own TTL; bump it
/// generously on admin/config writes since those are infrequent.
pub const INSTANCE_BUMP_LOW: u32 = 17_280; // ~1 day of 5s ledgers
pub const INSTANCE_BUMP_HIGH: u32 = 535_680; // ~31 days

/// Persistent per-account entries (employer/employee) are touched far more
/// often; keep their TTL window shorter to bound rent cost per bump.
pub const PERSISTENT_BUMP_LOW: u32 = 17_280;
pub const PERSISTENT_BUMP_HIGH: u32 = 138_240; // ~8 days

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admin,
    Initialized,
    Paused,
    /// Address of the deposit/payout asset (e.g. USDC).
    Token,
    /// Protocol fee charged on claims, in basis points (1/100 of a percent).
    FeeBps,
    /// Fee revenue collected but not yet withdrawn by the admin.
    FeesAccrued,
    /// Address of the configured yield pool (see yield_pool.rs).
    YieldPool,
    /// Sum of every employer's yield_shares; the vault's own share
    /// balance in the pool, used to split the vault's pooled position
    /// value back out per employer.
    TotalYieldShares,
    Employer(Address),
    Employee(Address),
    /// On-chain roster of an employer's employee addresses, maintained
    /// alongside the off-chain indexer so discovery doesn't depend
    /// solely on it.
    EmployerEmployees(Address),
}

/// 100% in basis points; also the upper bound accepted by set_fee_bps.
pub const BPS_DENOMINATOR: i128 = 10_000;

pub fn bump_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_BUMP_LOW, INSTANCE_BUMP_HIGH);
}

pub fn bump_persistent(env: &Env, key: &DataKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, PERSISTENT_BUMP_LOW, PERSISTENT_BUMP_HIGH);
}
