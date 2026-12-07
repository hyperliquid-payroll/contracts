#![cfg(test)]
//! Cross-contract test: payroll_vault allocating idle treasury into a real
//! (test-registered) treasury_pool instance and divesting back out.
use soroban_sdk::testutils::{Address as _, Ledger as _};
use soroban_sdk::token::StellarAssetClient;
use soroban_sdk::{Address, Env};
use treasury_pool::TreasuryPoolContract;

use super::{PayrollVaultContract, PayrollVaultContractClient};

fn advance_time(env: &Env, seconds: u64) {
    env.ledger().with_mut(|li| li.timestamp += seconds);
}

#[test]
fn allocate_and_divest_round_trips_through_a_real_pool() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = sac.address();
    let sac_admin = StellarAssetClient::new(&env, &token_address);

    let pool_id = env.register_contract(None, TreasuryPoolContract);
    let pool_admin = Address::generate(&env);
    treasury_pool::TreasuryPoolContractClient::new(&env, &pool_id).initialize(
        &pool_admin,
        &token_address,
        &1_000, // 10% APR
    );

    let vault_id = env.register_contract(None, PayrollVaultContract);
    let vault = PayrollVaultContractClient::new(&env, &vault_id);
    let vault_admin = Address::generate(&env);
    vault.initialize(&vault_admin, &token_address);
    vault.set_yield_pool(&pool_id);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &1_000_000);
    vault.register_employer(&employer);
    vault.deposit(&employer, &1_000_000);

    let minted = vault.allocate_to_yield(&employer, &1_000_000);
    assert_eq!(minted, 1_000_000);
    assert_eq!(vault.employer_balance(&employer), 0);
    assert_eq!(vault.employer_yield_value(&employer), 1_000_000);

    // Fund the pool's yield reserve so growth is actually payable.
    let funder = Address::generate(&env);
    sac_admin.mint(&funder, &100_000);
    treasury_pool::TreasuryPoolContractClient::new(&env, &pool_id)
        .fund_yield_reserve(&funder, &100_000);

    advance_time(&env, 365 * 24 * 60 * 60);
    assert_eq!(vault.employer_yield_value(&employer), 1_100_000);

    let redeemed = vault.divest_from_yield(&employer, &1_000_000);
    assert_eq!(redeemed, 1_100_000);
    assert_eq!(vault.employer_balance(&employer), 1_100_000);
    assert_eq!(vault.employer_yield_value(&employer), 0);

    // The divested yield is now idle balance and can be streamed normally.
    let employee = Address::generate(&env);
    vault.register_employee(&employer, &employee, &100);
    advance_time(&env, 10);
    assert_eq!(vault.claim(&employee), 1_000);
}

#[test]
fn two_employers_share_pool_growth_proportionally() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = sac.address();
    let sac_admin = StellarAssetClient::new(&env, &token_address);

    let pool_id = env.register_contract(None, TreasuryPoolContract);
    let pool_admin = Address::generate(&env);
    treasury_pool::TreasuryPoolContractClient::new(&env, &pool_id).initialize(
        &pool_admin,
        &token_address,
        &1_000, // 10% APR
    );

    let vault_id = env.register_contract(None, PayrollVaultContract);
    let vault = PayrollVaultContractClient::new(&env, &vault_id);
    let vault_admin = Address::generate(&env);
    vault.initialize(&vault_admin, &token_address);
    vault.set_yield_pool(&pool_id);

    let alice = Address::generate(&env);
    sac_admin.mint(&alice, &1_000_000);
    vault.register_employer(&alice);
    vault.deposit(&alice, &1_000_000);
    vault.allocate_to_yield(&alice, &1_000_000);

    let bob = Address::generate(&env);
    sac_admin.mint(&bob, &3_000_000);
    vault.register_employer(&bob);
    vault.deposit(&bob, &3_000_000);
    vault.allocate_to_yield(&bob, &3_000_000); // 3x Alice's stake

    let funder = Address::generate(&env);
    sac_admin.mint(&funder, &400_000);
    treasury_pool::TreasuryPoolContractClient::new(&env, &pool_id)
        .fund_yield_reserve(&funder, &400_000);

    advance_time(&env, 365 * 24 * 60 * 60); // pool grows 10%: +400,000 total

    // Alice holds 1/4 of total shares -> 1/4 of the 400,000 growth.
    assert_eq!(vault.employer_yield_value(&alice), 1_100_000);
    assert_eq!(vault.employer_yield_value(&bob), 3_300_000);
}
