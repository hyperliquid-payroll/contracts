#![cfg(test)]
use super::*;
use soroban_sdk::testutils::Address as _;
use soroban_sdk::Env;

#[test]
fn test_initialize_sets_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    client.initialize(&admin);

    assert_eq!(client.admin(), admin);
}

#[test]
fn test_initialize_twice_fails() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    client.initialize(&admin);

    let second = Address::generate(&env);
    let result = client.try_initialize(&second);
    assert_eq!(result, Err(Ok(Error::AlreadyInitialized)));
}

#[test]
fn test_admin_before_initialize_fails() {
    let env = Env::default();
    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let result = client.try_admin();
    assert_eq!(result, Err(Ok(Error::NotInitialized)));
}
