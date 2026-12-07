//! Pure NAV-growth math, isolated from storage for easy unit testing.

const SECONDS_PER_YEAR: i128 = 365 * 24 * 60 * 60;
pub const BPS_DENOMINATOR: i128 = 10_000;

/// Grows `total_value` at a fixed annualized rate (`apr_bps`) over
/// `elapsed_seconds`, approximated as simple (non-compounding) interest
/// per call, which is accurate enough given accrual is applied on every
/// deposit/withdraw rather than once a year.
pub fn accrue(total_value: i128, apr_bps: i128, elapsed_seconds: u64) -> i128 {
    if total_value <= 0 || apr_bps <= 0 || elapsed_seconds == 0 {
        return total_value;
    }
    let elapsed = elapsed_seconds as i128;
    // saturating_mul: apr_bps is bounded ([0, BPS_DENOMINATOR], enforced
    // in lib.rs), but total_value and elapsed aren't, and this is a
    // triple product evaluated on every deposit/withdraw - the highest
    // overflow risk of any arithmetic in either contract.
    let growth = total_value.saturating_mul(apr_bps).saturating_mul(elapsed)
        / (BPS_DENOMINATOR * SECONDS_PER_YEAR);
    total_value.saturating_add(growth)
}

/// Shares minted for `amount` deposited into a pool currently worth
/// `total_value` across `total_shares` outstanding shares. 1:1 on the
/// pool's very first deposit.
pub fn shares_for_deposit(amount: i128, total_value: i128, total_shares: i128) -> i128 {
    if total_shares == 0 || total_value == 0 {
        return amount;
    }
    amount.saturating_mul(total_shares) / total_value
}

/// Underlying value redeemable for `shares` out of a pool worth
/// `total_value` across `total_shares` outstanding shares.
pub fn value_for_shares(shares: i128, total_value: i128, total_shares: i128) -> i128 {
    if total_shares == 0 {
        return 0;
    }
    shares.saturating_mul(total_value) / total_shares
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_growth_without_elapsed_time() {
        assert_eq!(accrue(1_000_000, 500, 0), 1_000_000);
    }

    #[test]
    fn grows_proportionally_to_elapsed_time() {
        // 5% APR over exactly one year on 1,000,000 -> +50,000.
        assert_eq!(accrue(1_000_000, 500, SECONDS_PER_YEAR as u64), 1_050_000);
    }

    #[test]
    fn half_year_is_half_the_annual_growth() {
        assert_eq!(
            accrue(1_000_000, 500, (SECONDS_PER_YEAR / 2) as u64),
            1_025_000
        );
    }

    #[test]
    fn first_deposit_mints_shares_one_to_one() {
        assert_eq!(shares_for_deposit(1_000, 0, 0), 1_000);
    }

    #[test]
    fn later_deposit_mints_proportionally_to_nav() {
        // Pool is worth 1,100 across 1,000 shares (share price 1.1);
        // a 110 deposit should mint 100 shares.
        assert_eq!(shares_for_deposit(110, 1_100, 1_000), 100);
    }

    #[test]
    fn redeeming_all_shares_returns_full_value() {
        assert_eq!(value_for_shares(1_000, 1_100, 1_000), 1_100);
    }

    #[test]
    fn empty_pool_redeems_to_zero() {
        assert_eq!(value_for_shares(100, 0, 0), 0);
    }

    #[test]
    fn accrue_does_not_overflow_or_panic_on_extreme_values() {
        // total_value * apr_bps * elapsed would overflow i128 with plain
        // `*` long before reaching these bounds.
        let grown = accrue(i128::MAX / 2, BPS_DENOMINATOR, SECONDS_PER_YEAR as u64);
        assert!(grown >= i128::MAX / 2);
    }

    #[test]
    fn shares_for_deposit_does_not_overflow_or_panic_on_extreme_values() {
        let shares = shares_for_deposit(i128::MAX, i128::MAX / 2, i128::MAX / 2);
        assert!(shares > 0);
    }

    #[test]
    fn value_for_shares_does_not_overflow_or_panic_on_extreme_values() {
        let value = value_for_shares(i128::MAX, i128::MAX, i128::MAX / 2);
        assert!(value > 0);
    }
}
