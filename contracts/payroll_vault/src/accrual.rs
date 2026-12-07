//! Pure streaming-accrual math, kept separate from storage so it's easy to
//! unit test without spinning up a contract environment.

/// Amount streamed since `last_claim_time` at `rate_per_second`, capped at
/// `available` (the employer's remaining treasury balance) since a stream
/// can't pay out more than its employer has actually deposited.
pub fn accrued(now: u64, last_claim_time: u64, rate_per_second: i128, available: i128) -> i128 {
    if now <= last_claim_time || rate_per_second <= 0 || available <= 0 {
        return 0;
    }
    let elapsed = (now - last_claim_time) as i128;
    let owed = elapsed.saturating_mul(rate_per_second);
    owed.min(available)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_when_no_time_has_passed() {
        assert_eq!(accrued(100, 100, 5, 1_000), 0);
    }

    #[test]
    fn linear_in_elapsed_time() {
        assert_eq!(accrued(110, 100, 5, 1_000), 50);
    }

    #[test]
    fn capped_at_available_balance() {
        assert_eq!(accrued(1_000, 100, 5, 30), 30);
    }

    #[test]
    fn zero_when_balance_exhausted() {
        assert_eq!(accrued(110, 100, 5, 0), 0);
    }

    #[test]
    fn zero_when_clock_moves_backward() {
        assert_eq!(accrued(50, 100, 5, 1_000), 0);
    }
}
