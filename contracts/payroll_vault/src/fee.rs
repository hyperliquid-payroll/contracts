//! Protocol fee: a basis-points cut of each claim, tracked separately from
//! employer principal so admin fee withdrawal can never touch unclaimed
//! salary.
use soroban_sdk::{token, Address, Env};

use crate::admin::require_admin;
use crate::error::Error;
use crate::events;
use crate::storage::{bump_instance, DataKey, BPS_DENOMINATOR};

/// Splits a claim amount into (amount paid to the employee, fee retained
/// by the protocol), given the current fee_bps.
pub fn split(amount: i128, fee_bps: i128) -> (i128, i128) {
    if amount <= 0 || fee_bps <= 0 {
        return (amount, 0);
    }
    // saturating_mul, not `*`: fee_bps is capped at BPS_DENOMINATOR
    // (see set_fee_bps) but amount isn't, and this runs on every claim -
    // an extreme claim amount shouldn't be able to panic the contract on
    // overflow the way `accrual.rs`'s own multiplication already guards
    // against for the same reason.
    let fee = amount.saturating_mul(fee_bps) / BPS_DENOMINATOR;
    (amount - fee, fee)
}

pub fn fee_bps(env: &Env) -> i128 {
    env.storage().instance().get(&DataKey::FeeBps).unwrap_or(0)
}

pub fn fees_accrued(env: &Env) -> i128 {
    env.storage()
        .instance()
        .get(&DataKey::FeesAccrued)
        .unwrap_or(0)
}

pub fn accrue_fee(env: &Env, fee: i128) {
    if fee <= 0 {
        return;
    }
    let total = fees_accrued(env) + fee;
    env.storage().instance().set(&DataKey::FeesAccrued, &total);
}

pub fn set_fee_bps(env: &Env, bps: i128) -> Result<(), Error> {
    require_admin(env)?;
    if !(0..=BPS_DENOMINATOR).contains(&bps) {
        return Err(Error::InvalidFeeBps);
    }
    env.storage().instance().set(&DataKey::FeeBps, &bps);
    bump_instance(env);
    events::fee_bps_set(env, bps);
    Ok(())
}

/// Pays out `fees_accrued` to `to` and resets the accumulator. Admin-only.
pub fn withdraw_fees(env: &Env, to: &Address) -> Result<i128, Error> {
    require_admin(env)?;
    let amount = fees_accrued(env);
    if amount <= 0 {
        return Ok(0);
    }
    let token_id: Address = env
        .storage()
        .instance()
        .get(&DataKey::Token)
        .ok_or(Error::NotInitialized)?;
    token::Client::new(env, &token_id).transfer(&env.current_contract_address(), to, &amount);
    env.storage().instance().set(&DataKey::FeesAccrued, &0i128);
    bump_instance(env);
    events::fees_withdrawn(env, to, amount);
    Ok(amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_fee_when_bps_is_zero() {
        assert_eq!(split(1_000, 0), (1_000, 0));
    }

    #[test]
    fn splits_proportionally() {
        // 2.5% of 1000 = 25.
        assert_eq!(split(1_000, 250), (975, 25));
    }

    #[test]
    fn rounds_fee_down_in_the_employee_favor() {
        // 1% of 99 = 0.99 -> truncates to 0.
        assert_eq!(split(99, 100), (99, 0));
    }

    #[test]
    fn zero_amount_has_no_fee() {
        assert_eq!(split(0, 500), (0, 0));
    }

    #[test]
    fn does_not_overflow_or_panic_on_an_extreme_amount() {
        // amount * fee_bps would overflow i128 here with a plain `*`;
        // saturating_mul must keep this from panicking the contract.
        let (employee_amount, fee) = split(i128::MAX, 10_000);
        assert!(fee > 0);
        assert!(employee_amount >= 0);
        assert!(employee_amount <= i128::MAX - fee);
    }
}
