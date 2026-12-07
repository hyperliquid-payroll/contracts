#![cfg(test)]
use super::*;
use soroban_sdk::testutils::{Address as _, Ledger as _, MockAuth, MockAuthInvoke};
use soroban_sdk::token::StellarAssetClient;
use soroban_sdk::IntoVal;

fn create_token<'a>(env: &Env, admin: &Address) -> (Address, StellarAssetClient<'a>) {
    let sac = env.register_stellar_asset_contract_v2(admin.clone());
    (sac.address(), StellarAssetClient::new(env, &sac.address()))
}

fn advance_time(env: &Env, seconds: u64) {
    env.ledger().with_mut(|li| li.timestamp += seconds);
}

/// deposit() pulls via transfer_from, so the depositor must approve the
/// pool as spender first; real callers (e.g. payroll_vault) do the same.
fn approve_pool(env: &Env, token: &Address, from: &Address, pool: &Address, amount: i128) {
    soroban_sdk::token::TokenClient::new(env, token).approve(
        from,
        pool,
        &amount,
        &(env.ledger().sequence() + 10),
    );
}

#[test]
fn first_deposit_mints_shares_one_to_one() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, TreasuryPoolContract);
    let client = TreasuryPoolContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &token, &500); // 5% APR

    let depositor = Address::generate(&env);
    sac_admin.mint(&depositor, &1_000);
    approve_pool(&env, &token, &depositor, &contract_id, 1_000);

    let minted = client.deposit(&depositor, &1_000);
    assert_eq!(minted, 1_000);
    assert_eq!(client.shares(&depositor), 1_000);
    assert_eq!(client.total_value(), 1_000);
}

#[test]
fn value_grows_with_elapsed_time_at_fixed_apr() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, TreasuryPoolContract);
    let client = TreasuryPoolContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &token, &1_000); // 10% APR

    let depositor = Address::generate(&env);
    sac_admin.mint(&depositor, &1_000_000);
    approve_pool(&env, &token, &depositor, &contract_id, 1_000_000);
    client.deposit(&depositor, &1_000_000);

    advance_time(&env, 365 * 24 * 60 * 60);
    assert_eq!(client.total_value(), 1_100_000);
    assert_eq!(client.value(&depositor), 1_100_000);
}

#[test]
fn second_depositor_mints_fewer_shares_after_growth() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, TreasuryPoolContract);
    let client = TreasuryPoolContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &token, &1_000); // 10% APR

    let alice = Address::generate(&env);
    sac_admin.mint(&alice, &1_000_000);
    approve_pool(&env, &token, &alice, &contract_id, 1_000_000);
    client.deposit(&alice, &1_000_000);

    advance_time(&env, 365 * 24 * 60 * 60); // pool now worth 1,100,000 for 1,000,000 shares

    let bob = Address::generate(&env);
    sac_admin.mint(&bob, &1_100_000);
    approve_pool(&env, &token, &bob, &contract_id, 1_100_000);
    let bob_shares = client.deposit(&bob, &1_100_000);

    // Bob's deposit buys fewer shares than Alice's since NAV per share grew.
    assert_eq!(bob_shares, 1_000_000);
    assert_eq!(client.value(&bob), 1_100_000);
    assert_eq!(client.total_value(), 2_200_000);
}

#[test]
fn withdraw_redeems_shares_for_current_value() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);
    let token_client = soroban_sdk::token::TokenClient::new(&env, &token);

    let contract_id = env.register_contract(None, TreasuryPoolContract);
    let client = TreasuryPoolContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &token, &1_000); // 10% APR

    let depositor = Address::generate(&env);
    sac_admin.mint(&depositor, &1_000_000);
    approve_pool(&env, &token, &depositor, &contract_id, 1_000_000);
    client.deposit(&depositor, &1_000_000);

    // Back the yield this pool will accrue; see fund_yield_reserve's docs.
    let funder = Address::generate(&env);
    sac_admin.mint(&funder, &100_000);
    client.fund_yield_reserve(&funder, &100_000);

    advance_time(&env, 365 * 24 * 60 * 60);

    let returned = client.withdraw(&depositor, &1_000_000);
    assert_eq!(returned, 1_100_000);
    assert_eq!(token_client.balance(&depositor), 1_100_000);
    assert_eq!(client.shares(&depositor), 0);
    assert_eq!(client.total_shares(), 0);
}

#[test]
fn withdraw_more_shares_than_held_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, TreasuryPoolContract);
    let client = TreasuryPoolContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &token, &500);

    let depositor = Address::generate(&env);
    sac_admin.mint(&depositor, &500);
    approve_pool(&env, &token, &depositor, &contract_id, 500);
    client.deposit(&depositor, &500);

    let result = client.try_withdraw(&depositor, &501);
    assert_eq!(result, Err(Ok(Error::InsufficientShares)));
}

#[test]
fn invalid_apr_bps_rejected_on_init_and_update() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, _sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, TreasuryPoolContract);
    let client = TreasuryPoolContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    assert_eq!(
        client.try_initialize(&admin, &token, &10_001),
        Err(Ok(Error::InvalidAprBps))
    );

    client.initialize(&admin, &token, &500);
    assert_eq!(client.try_set_apr_bps(&-1), Err(Ok(Error::InvalidAprBps)));
}

#[test]
fn set_apr_bps_accrues_at_the_old_rate_before_switching() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, TreasuryPoolContract);
    let client = TreasuryPoolContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &token, &1_000); // 10% APR

    let depositor = Address::generate(&env);
    sac_admin.mint(&depositor, &1_000_000);
    approve_pool(&env, &token, &depositor, &contract_id, 1_000_000);
    client.deposit(&depositor, &1_000_000);

    // Half a year at 10% APR: +50,000.
    advance_time(&env, (365 * 24 * 60 * 60) / 2);
    client.set_apr_bps(&2_000); // now 20% APR
    assert_eq!(client.total_value(), 1_050_000);

    // Second half year at the NEW 20% APR on the grown balance: +105,000.
    // If the rate change had been back-applied to the full year instead,
    // this would read 1,200,000 (20% of the original 1,000,000) rather
    // than reflecting the rate actually in effect each half.
    advance_time(&env, (365 * 24 * 60 * 60) / 2);
    assert_eq!(client.total_value(), 1_155_000);
}

#[test]
fn share_price_resets_to_one_to_one_after_full_redemption() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, TreasuryPoolContract);
    let client = TreasuryPoolContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &token, &1_000); // 10% APR

    let alice = Address::generate(&env);
    sac_admin.mint(&alice, &1_000_000);
    approve_pool(&env, &token, &alice, &contract_id, 1_000_000);
    client.deposit(&alice, &1_000_000);

    let funder = Address::generate(&env);
    sac_admin.mint(&funder, &100_000);
    client.fund_yield_reserve(&funder, &100_000);
    advance_time(&env, 365 * 24 * 60 * 60);

    // Alice fully exits; the pool is now empty (0 shares, 0 value).
    client.withdraw(&alice, &1_000_000);
    assert_eq!(client.total_shares(), 0);
    assert_eq!(client.total_value(), 0);

    // A new depositor mints 1:1 again, as if the pool had never accrued
    // anything - NAV-per-share is undefined with zero shares outstanding,
    // not carried over from before the pool emptied out.
    let bob = Address::generate(&env);
    sac_admin.mint(&bob, &500);
    approve_pool(&env, &token, &bob, &contract_id, 500);
    let bob_shares = client.deposit(&bob, &500);
    assert_eq!(bob_shares, 500);
}

#[test]
fn deposit_rejects_a_signature_from_someone_else() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, TreasuryPoolContract);
    let client = TreasuryPoolContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &token, &500);

    let depositor = Address::generate(&env);
    sac_admin.mint(&depositor, &1_000);
    approve_pool(&env, &token, &depositor, &contract_id, 1_000);

    let stranger = Address::generate(&env);
    let result = client
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "deposit",
                args: (depositor.clone(), 1_000i128).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_deposit(&depositor, &1_000);

    assert!(result.is_err());
    assert_eq!(client.shares(&depositor), 0);
}

#[test]
fn withdraw_rejects_a_signature_from_someone_else() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, TreasuryPoolContract);
    let client = TreasuryPoolContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &token, &500);

    let depositor = Address::generate(&env);
    sac_admin.mint(&depositor, &1_000);
    approve_pool(&env, &token, &depositor, &contract_id, 1_000);
    client.deposit(&depositor, &1_000);

    let stranger = Address::generate(&env);
    let result = client
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "withdraw",
                args: (depositor.clone(), 1_000i128).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_withdraw(&depositor, &1_000);

    assert!(result.is_err());
    // The depositor's shares are untouched by the rejected call.
    assert_eq!(client.shares(&depositor), 1_000);
}
