#![cfg(test)]
//! End-to-end lifecycle test against a real (test) Stellar Asset Contract,
//! exercising deposit -> stream registration -> time passing -> claim.
use soroban_sdk::testutils::{Address as _, Ledger as _};
use soroban_sdk::token::{StellarAssetClient, TokenClient};
use soroban_sdk::{Address, Env};

use super::{PayrollVaultContract, PayrollVaultContractClient};

fn create_token<'a>(env: &Env, admin: &Address) -> (TokenClient<'a>, StellarAssetClient<'a>) {
    let sac = env.register_stellar_asset_contract_v2(admin.clone());
    (
        TokenClient::new(env, &sac.address()),
        StellarAssetClient::new(env, &sac.address()),
    )
}

fn advance_time(env: &Env, seconds: u64) {
    env.ledger().with_mut(|li| li.timestamp += seconds);
}

#[test]
fn full_deposit_stream_claim_lifecycle() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    let employee = Address::generate(&env);

    sac_admin.mint(&employer, &1_000_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000_000);
    assert_eq!(client.employer_balance(&employer), 1_000_000);

    // 100 stroops/second.
    client.register_employee(&employer, &employee, &100);
    assert_eq!(client.claimable(&employee), 0);

    advance_time(&env, 10);
    assert_eq!(client.claimable(&employee), 1_000);

    let paid = client.claim(&employee);
    assert_eq!(paid, 1_000);
    assert_eq!(token.balance(&employee), 1_000);
    assert_eq!(client.employer_balance(&employer), 999_000);
    assert_eq!(client.claimable(&employee), 0);

    advance_time(&env, 5);
    assert_eq!(client.claimable(&employee), 500);
}

#[test]
fn claim_is_capped_at_employer_balance() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    let employee = Address::generate(&env);

    sac_admin.mint(&employer, &500);
    client.register_employer(&employer);
    client.deposit(&employer, &500);
    client.register_employee(&employer, &employee, &100);

    // Would accrue 1000 over 10s, but only 500 was ever deposited.
    advance_time(&env, 10);
    assert_eq!(client.claimable(&employee), 500);

    let paid = client.claim(&employee);
    assert_eq!(paid, 500);
    assert_eq!(client.employer_balance(&employer), 0);
}
