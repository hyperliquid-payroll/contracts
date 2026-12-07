#![cfg(test)]
use super::*;
use soroban_sdk::testutils::Address as _;
use soroban_sdk::Env;

#[test]
fn test_initialize_sets_admin_and_token() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    client.initialize(&admin, &token);

    assert_eq!(client.admin(), admin);
    assert_eq!(client.token(), token);
}

#[test]
fn test_initialize_twice_fails() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    client.initialize(&admin, &token);

    let second = Address::generate(&env);
    let result = client.try_initialize(&second, &token);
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

#[test]
fn test_token_before_initialize_fails() {
    let env = Env::default();
    let contract_id = env.register_contract(None, PayrollVaultContract);
    let client = PayrollVaultContractClient::new(&env, &contract_id);

    let result = client.try_token();
    assert_eq!(result, Err(Ok(Error::NotInitialized)));
}
