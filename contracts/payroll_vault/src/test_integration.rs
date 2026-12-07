#![cfg(test)]
//! End-to-end lifecycle test against a real (test) Stellar Asset Contract,
//! exercising deposit -> stream registration -> time passing -> claim.
use soroban_sdk::testutils::{Address as _, Events as _, Ledger as _, MockAuth, MockAuthInvoke};
use soroban_sdk::token::{StellarAssetClient, TokenClient};
use soroban_sdk::{symbol_short, vec, Address, Env, IntoVal, Symbol, TryFromVal};

use super::{Error, PayrollVaultContract, PayrollVaultContractClient};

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

#[test]
fn paused_contract_blocks_deposit_and_claim() {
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
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    client.register_employee(&employer, &employee, &10);

    client.set_paused(&true);
    assert!(client.is_paused());

    advance_time(&env, 5);
    assert_eq!(
        client.try_deposit(&employer, &1),
        Err(Ok(Error::ContractPaused))
    );
    assert_eq!(client.try_claim(&employee), Err(Ok(Error::ContractPaused)));

    client.set_paused(&false);
    let paid = client.claim(&employee);
    assert_eq!(paid, 50);
}

#[test]
fn transfer_admin_moves_pause_authority() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, _sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let old_admin = Address::generate(&env);
    let new_admin = Address::generate(&env);
    client.initialize(&old_admin, &token.address);

    client.transfer_admin(&new_admin);

    // The old admin's auth was consumed to authorize the transfer itself;
    // further admin actions must now be authorized by new_admin. With
    // mock_all_auths() both would pass regardless of caller, so this test
    // only asserts the state actually changed.
    client.set_paused(&true);
    assert!(client.is_paused());
}

#[test]
fn fee_is_deducted_from_claim_and_withdrawable_by_admin() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    // 2.5% protocol fee.
    client.set_fee_bps(&250);
    assert_eq!(client.fee_bps(), 250);

    let employer = Address::generate(&env);
    let employee = Address::generate(&env);
    sac_admin.mint(&employer, &100_000);
    client.register_employer(&employer);
    client.deposit(&employer, &100_000);
    client.register_employee(&employer, &employee, &1_000);

    advance_time(&env, 10); // accrues 10_000

    let paid = client.claim(&employee);
    assert_eq!(paid, 9_750); // 10_000 - 2.5%
    assert_eq!(token.balance(&employee), 9_750);
    // Employer is charged the full gross amount; the fee is the protocol's cut.
    assert_eq!(client.employer_balance(&employer), 90_000);
    assert_eq!(client.fees_accrued(), 250);

    let treasury = Address::generate(&env);
    let withdrawn = client.withdraw_fees(&treasury);
    assert_eq!(withdrawn, 250);
    assert_eq!(token.balance(&treasury), 250);
    assert_eq!(client.fees_accrued(), 0);
}

#[test]
fn invalid_fee_bps_is_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, _sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    assert_eq!(
        client.try_set_fee_bps(&10_001),
        Err(Ok(Error::InvalidFeeBps))
    );
    assert_eq!(client.try_set_fee_bps(&-1), Err(Ok(Error::InvalidFeeBps)));
}

#[test]
fn batch_register_employees_adds_all_entries() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);

    let alice = Address::generate(&env);
    let bob = Address::generate(&env);
    client.batch_register_employees(
        &employer,
        &vec![&env, (alice.clone(), 10), (bob.clone(), 20)],
    );

    assert_eq!(client.employee_info(&alice).rate_per_second, 10);
    assert_eq!(client.employee_info(&bob).rate_per_second, 20);
}

#[test]
fn batch_register_employees_rolls_back_on_duplicate() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);

    let alice = Address::generate(&env);
    let bob = Address::generate(&env);

    let result = client.try_batch_register_employees(
        &employer,
        &vec![
            &env,
            (alice.clone(), 10),
            (bob.clone(), 20),
            (alice.clone(), 30),
        ],
    );
    assert_eq!(result, Err(Ok(Error::AlreadyEmployee)));
    // Alice and bob should not have been registered by the failed batch.
    assert_eq!(
        client.try_employee_info(&alice),
        Err(Ok(Error::NotEmployee))
    );
    assert_eq!(client.try_employee_info(&bob), Err(Ok(Error::NotEmployee)));
}

#[test]
fn update_employee_rate_settles_old_accrual_before_switching() {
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
    sac_admin.mint(&employer, &10_000);
    client.register_employer(&employer);
    client.deposit(&employer, &10_000);
    client.register_employee(&employer, &employee, &10);

    advance_time(&env, 10); // accrues 100 at the old rate

    client.update_employee_rate(&employer, &employee, &50);
    // The 100 accrued at the old rate was paid out immediately, not lost.
    assert_eq!(token.balance(&employee), 100);
    assert_eq!(client.employee_info(&employee).rate_per_second, 50);
    assert_eq!(client.claimable(&employee), 0);

    advance_time(&env, 10); // now accrues at the new rate: 500
    assert_eq!(client.claimable(&employee), 500);
}

#[test]
fn remove_employee_rejects_an_unrelated_third_party() {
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
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    client.register_employee(&employer, &employee, &10);

    let stranger = Address::generate(&env);
    let result = client.try_remove_employee(&stranger, &employee);
    assert_eq!(result, Err(Ok(Error::NotEmployer)));

    // The employee's own stream is untouched.
    assert_eq!(client.employee_info(&employee).rate_per_second, 10);
}

#[test]
fn allocate_to_yield_rejects_amount_over_idle_balance() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let pool_id = env.register_contract(None, treasury_pool::TreasuryPoolContract);
    let pool_admin = Address::generate(&env);
    treasury_pool::TreasuryPoolContractClient::new(&env, &pool_id).initialize(
        &pool_admin,
        &token.address,
        &500,
    );
    client.set_yield_pool(&pool_id);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &100);
    client.register_employer(&employer);
    client.deposit(&employer, &100);

    let result = client.try_allocate_to_yield(&employer, &101);
    assert_eq!(result, Err(Ok(Error::InsufficientEmployerBalance)));
}

#[test]
fn allocate_to_yield_without_a_configured_pool_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &100);
    client.register_employer(&employer);
    client.deposit(&employer, &100);

    let result = client.try_allocate_to_yield(&employer, &50);
    assert_eq!(result, Err(Ok(Error::NoYieldPoolConfigured)));
}

#[test]
fn divest_from_yield_rejects_more_shares_than_held() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let pool_id = env.register_contract(None, treasury_pool::TreasuryPoolContract);
    let pool_admin = Address::generate(&env);
    treasury_pool::TreasuryPoolContractClient::new(&env, &pool_id).initialize(
        &pool_admin,
        &token.address,
        &500,
    );
    client.set_yield_pool(&pool_id);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    client.allocate_to_yield(&employer, &1_000);

    let result = client.try_divest_from_yield(&employer, &1_001);
    assert_eq!(result, Err(Ok(Error::InsufficientYieldShares)));
}

#[test]
fn register_employer_twice_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, _sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    client.register_employer(&employer);
    assert_eq!(
        client.try_register_employer(&employer),
        Err(Ok(Error::AlreadyEmployer))
    );
}

#[test]
fn deposit_by_an_unregistered_employer_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &100);
    assert_eq!(
        client.try_deposit(&employer, &100),
        Err(Ok(Error::NotEmployer))
    );
}

#[test]
fn deposit_rejects_non_positive_amount() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, _sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    client.register_employer(&employer);
    assert_eq!(
        client.try_deposit(&employer, &0),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        client.try_deposit(&employer, &-1),
        Err(Ok(Error::InvalidAmount))
    );
}

#[test]
fn register_employee_by_a_non_employer_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, _sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let not_an_employer = Address::generate(&env);
    let employee = Address::generate(&env);
    assert_eq!(
        client.try_register_employee(&not_an_employer, &employee, &10),
        Err(Ok(Error::NotEmployer))
    );
}

#[test]
fn register_employee_twice_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, _sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    let employee = Address::generate(&env);
    client.register_employer(&employer);
    client.register_employee(&employer, &employee, &10);

    assert_eq!(
        client.try_register_employee(&employer, &employee, &20),
        Err(Ok(Error::AlreadyEmployee))
    );
}

#[test]
fn claim_publishes_an_event() {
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
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    client.register_employee(&employer, &employee, &10);

    advance_time(&env, 5);
    client.claim(&employee);

    let events = env.events().all();
    let published_from_vault = events
        .iter()
        .any(|(contract, _, _)| contract == contract_id);
    assert!(
        published_from_vault,
        "expected a claim event from the vault contract"
    );
}

#[test]
fn paused_contract_blocks_yield_allocation_and_divestment() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let pool_id = env.register_contract(None, treasury_pool::TreasuryPoolContract);
    let pool_admin = Address::generate(&env);
    treasury_pool::TreasuryPoolContractClient::new(&env, &pool_id).initialize(
        &pool_admin,
        &token.address,
        &500,
    );
    client.set_yield_pool(&pool_id);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    client.allocate_to_yield(&employer, &500);

    client.set_paused(&true);

    assert_eq!(
        client.try_allocate_to_yield(&employer, &100),
        Err(Ok(Error::ContractPaused))
    );
    assert_eq!(
        client.try_divest_from_yield(&employer, &100),
        Err(Ok(Error::ContractPaused))
    );

    client.set_paused(&false);
    let redeemed = client.divest_from_yield(&employer, &500);
    assert_eq!(redeemed, 500);
}

#[test]
fn update_employee_rate_by_a_non_employer_fails() {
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
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    client.register_employee(&employer, &employee, &10);

    let stranger = Address::generate(&env);
    let result = client.try_update_employee_rate(&stranger, &employee, &20);
    assert_eq!(result, Err(Ok(Error::NotEmployer)));
}

#[test]
fn employee_can_remove_their_own_stream() {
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
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    client.register_employee(&employer, &employee, &10);

    client.remove_employee(&employee, &employee);
    assert_eq!(
        client.try_employee_info(&employee),
        Err(Ok(Error::NotEmployee))
    );
}

#[test]
fn employer_yield_value_is_zero_with_no_allocation() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let pool_id = env.register_contract(None, treasury_pool::TreasuryPoolContract);
    let pool_admin = Address::generate(&env);
    treasury_pool::TreasuryPoolContractClient::new(&env, &pool_id).initialize(
        &pool_admin,
        &token.address,
        &500,
    );
    client.set_yield_pool(&pool_id);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);

    assert_eq!(client.employer_yield_value(&employer), 0);
}

#[test]
fn list_employees_tracks_registration_batch_and_removal() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    assert_eq!(client.list_employees(&employer).len(), 0);

    let alice = Address::generate(&env);
    client.register_employee(&employer, &alice, &10);
    assert_eq!(client.list_employees(&employer), vec![&env, alice.clone()]);

    let bob = Address::generate(&env);
    let carol = Address::generate(&env);
    client.batch_register_employees(
        &employer,
        &vec![&env, (bob.clone(), 20), (carol.clone(), 30)],
    );
    assert_eq!(
        client.list_employees(&employer),
        vec![&env, alice.clone(), bob.clone(), carol.clone()]
    );

    client.remove_employee(&employer, &bob);
    assert_eq!(
        client.list_employees(&employer),
        vec![&env, alice.clone(), carol.clone()]
    );

    // Registering the same employee twice must not duplicate the roster
    // entry; AlreadyEmployee from the inner storage check still fires.
    let result = client.try_register_employee(&employer, &alice, &15);
    assert_eq!(result, Err(Ok(Error::AlreadyEmployee)));
    assert_eq!(client.list_employees(&employer), vec![&env, alice, carol]);
}

#[test]
fn claim_with_nothing_accrued_returns_zero_without_side_effects() {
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
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    client.register_employee(&employer, &employee, &10);

    // No time has passed since registration.
    let paid = client.claim(&employee);
    assert_eq!(paid, 0);
    assert_eq!(token.balance(&employee), 0);
    assert_eq!(client.employer_balance(&employer), 1_000);
}

#[test]
fn withdraw_fees_with_nothing_accrued_returns_zero() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, _sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let treasury = Address::generate(&env);
    let withdrawn = client.withdraw_fees(&treasury);
    assert_eq!(withdrawn, 0);
    assert_eq!(token.balance(&treasury), 0);
}

#[test]
fn two_employees_competing_for_a_limited_employer_balance() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &150);
    client.register_employer(&employer);
    client.deposit(&employer, &150); // only enough for one full payout

    let alice = Address::generate(&env);
    let bob = Address::generate(&env);
    client.register_employee(&employer, &alice, &10);
    client.register_employee(&employer, &bob, &10);

    advance_time(&env, 10); // each has accrued 100, but only 150 total exists

    let alice_paid = client.claim(&alice);
    assert_eq!(alice_paid, 100);
    assert_eq!(client.employer_balance(&employer), 50);

    // Bob's own accrual is still 100, but only 50 remains for him.
    assert_eq!(client.claimable(&bob), 50);
    let bob_paid = client.claim(&bob);
    assert_eq!(bob_paid, 50);
    assert_eq!(client.employer_balance(&employer), 0);
}

#[test]
fn deposit_event_has_the_exact_topics_and_data_the_indexer_expects() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &750);

    let events = env.events().all();
    let deposit_event = events
        .iter()
        .find(|(contract, topics, _)| {
            *contract == contract_id
                && topics
                    .get(0)
                    .and_then(|t| Symbol::try_from_val(&env, &t).ok())
                    == Some(symbol_short!("deposit"))
        })
        .expect("expected a deposit event from the vault contract");

    let (_, topics, data) = deposit_event;
    assert_eq!(topics.len(), 2);
    let topic_employer = Address::try_from_val(&env, &topics.get(1).unwrap()).unwrap();
    assert_eq!(topic_employer, employer);
    let amount = i128::try_from_val(&env, &data).unwrap();
    assert_eq!(amount, 750i128);
}

#[test]
fn claim_rejects_a_signature_from_anyone_other_than_the_employee() {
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
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    client.register_employee(&employer, &employee, &10);
    advance_time(&env, 5);

    // Switch from blanket mocking to a specific (wrong) signer: claim()
    // calls employee.require_auth(), but this only authorizes `stranger`
    // for the call, so the real auth check should reject it.
    let stranger = Address::generate(&env);
    let result = client
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "claim",
                args: (employee.clone(),).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_claim(&employee);

    assert!(result.is_err(), "claim should reject a non-employee signer");
}

#[test]
fn claim_succeeds_with_the_employees_own_signature() {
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
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    client.register_employee(&employer, &employee, &10);
    advance_time(&env, 5);

    // Same mock_auths setup as the rejection test, but authorizing the
    // real employee this time - proves the previous test failed because
    // of the signer mismatch specifically, not some unrelated auth
    // plumbing issue.
    let paid = client
        .mock_auths(&[MockAuth {
            address: &employee,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "claim",
                args: (employee.clone(),).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .claim(&employee);

    assert_eq!(paid, 50);
}

#[test]
fn register_employer_rejects_a_signature_from_someone_else() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, _sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);
    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    let stranger = Address::generate(&env);

    let result = client
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "register_employer",
                args: (employer.clone(),).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_register_employer(&employer);

    assert!(result.is_err());
    // And no employer account was created by the rejected call.
    assert_eq!(
        client.try_employer_balance(&employer),
        Err(Ok(Error::NotEmployer))
    );
}

#[test]
fn allocate_to_yield_rejects_a_signature_from_someone_else() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);
    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let pool_id = env.register_contract(None, treasury_pool::TreasuryPoolContract);
    let pool_admin = Address::generate(&env);
    treasury_pool::TreasuryPoolContractClient::new(&env, &pool_id).initialize(
        &pool_admin,
        &token.address,
        &500,
    );
    client.set_yield_pool(&pool_id);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);

    let stranger = Address::generate(&env);
    let result = client
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "allocate_to_yield",
                args: (employer.clone(), 500i128).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_allocate_to_yield(&employer, &500);

    assert!(result.is_err());
    // The employer's idle balance is untouched by the rejected call.
    assert_eq!(client.employer_balance(&employer), 1_000);
}

#[test]
fn divest_from_yield_rejects_a_signature_from_someone_else() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);
    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let pool_id = env.register_contract(None, treasury_pool::TreasuryPoolContract);
    let pool_admin = Address::generate(&env);
    treasury_pool::TreasuryPoolContractClient::new(&env, &pool_id).initialize(
        &pool_admin,
        &token.address,
        &500,
    );
    client.set_yield_pool(&pool_id);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);
    client.allocate_to_yield(&employer, &1_000);

    let stranger = Address::generate(&env);
    let result = client
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "divest_from_yield",
                args: (employer.clone(), 1_000i128).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_divest_from_yield(&employer, &1_000);

    assert!(result.is_err());
    // The employer's yield position is untouched by the rejected call.
    assert_eq!(client.employer_yield_value(&employer), 1_000);
}

#[test]
fn set_paused_rejects_a_non_admin_caller() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, _sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);
    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    // Unlike the other auth tests, set_paused's authorized address (the
    // admin) comes from storage, not from the call's own arguments - the
    // mocked entry below authorizes `stranger` for this call, but the
    // contract calls require_auth() on the real admin address, which has
    // no matching entry, so it should still fail.
    let stranger = Address::generate(&env);
    let result = client
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "set_paused",
                args: (true,).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_set_paused(&true);

    assert!(result.is_err());
    assert!(!client.is_paused());
}

#[test]
fn batch_register_employees_rolls_back_on_an_invalid_rate() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let (token, sac_admin) = create_token(&env, &token_admin);

    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let vault_admin = Address::generate(&env);
    client.initialize(&vault_admin, &token.address);

    let employer = Address::generate(&env);
    sac_admin.mint(&employer, &1_000);
    client.register_employer(&employer);
    client.deposit(&employer, &1_000);

    let alice = Address::generate(&env);
    let bob = Address::generate(&env);

    // Bob's rate is zero, which register_employee would reject on its
    // own; the batch should fail atomically rather than leaving Alice
    // registered.
    let result = client.try_batch_register_employees(
        &employer,
        &vec![&env, (alice.clone(), 10), (bob.clone(), 0)],
    );
    assert_eq!(result, Err(Ok(Error::InvalidAmount)));
    assert_eq!(
        client.try_employee_info(&alice),
        Err(Ok(Error::NotEmployee))
    );
    assert_eq!(client.try_employee_info(&bob), Err(Ok(Error::NotEmployee)));
    assert_eq!(client.list_employees(&employer).len(), 0);
}
