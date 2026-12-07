//! Contract events, published so the off-chain indexer (treasury-router)
//! can react to vault activity instead of polling every storage key.
use soroban_sdk::{symbol_short, Address, Env};

pub fn employer_registered(env: &Env, employer: &Address) {
    env.events()
        .publish((symbol_short!("emp_reg"), employer.clone()), ());
}

pub fn deposited(env: &Env, employer: &Address, amount: i128) {
    env.events()
        .publish((symbol_short!("deposit"), employer.clone()), amount);
}

pub fn employee_registered(env: &Env, employer: &Address, employee: &Address, rate: i128) {
    env.events().publish(
        (symbol_short!("emp_add"), employer.clone(), employee.clone()),
        rate,
    );
}

pub fn employee_rate_updated(env: &Env, employer: &Address, employee: &Address, new_rate: i128) {
    env.events().publish(
        (
            symbol_short!("rate_set"),
            employer.clone(),
            employee.clone(),
        ),
        new_rate,
    );
}

pub fn employee_removed(env: &Env, employee: &Address) {
    env.events()
        .publish((symbol_short!("emp_rm"), employee.clone()), ());
}

/// `payout` is net of protocol fee; `fee` is the amount retained.
pub fn claimed(env: &Env, employer: &Address, employee: &Address, payout: i128, fee: i128) {
    env.events().publish(
        (symbol_short!("claim"), employer.clone(), employee.clone()),
        (payout, fee),
    );
}

pub fn paused(env: &Env, paused: bool) {
    env.events().publish((symbol_short!("paused"),), paused);
}

pub fn admin_transferred(env: &Env, old_admin: &Address, new_admin: &Address) {
    env.events().publish(
        (symbol_short!("admin"),),
        (old_admin.clone(), new_admin.clone()),
    );
}

pub fn fee_bps_set(env: &Env, bps: i128) {
    env.events().publish((symbol_short!("fee_set"),), bps);
}

pub fn fees_withdrawn(env: &Env, to: &Address, amount: i128) {
    env.events()
        .publish((symbol_short!("fee_wd"), to.clone()), amount);
}

pub fn allocated_to_yield(env: &Env, employer: &Address, amount: i128, shares_minted: i128) {
    env.events().publish(
        (symbol_short!("yld_in"), employer.clone()),
        (amount, shares_minted),
    );
}

pub fn divested_from_yield(env: &Env, employer: &Address, shares: i128, amount: i128) {
    env.events().publish(
        (symbol_short!("yld_out"), employer.clone()),
        (shares, amount),
    );
}
