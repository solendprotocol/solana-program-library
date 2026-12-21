use super::send_and_confirm;
use serde_json::json;
use solana_client::rpc_client::RpcClient;
use solana_client::rpc_request::RpcRequest;
use solana_sdk::{
    hash::Hash,
    signature::{Keypair, Signature, Signer},
    system_instruction,
    transaction::Transaction,
};
use std::collections::HashMap;

fn transaction() -> (Transaction, Signature) {
    let payer = Keypair::new();
    let recipient = Keypair::new();
    let blockhash = Hash::new_from_array([7; 32]);
    let transaction = Transaction::new_signed_with_payer(
        &[system_instruction::transfer(
            &payer.pubkey(),
            &recipient.pubkey(),
            1,
        )],
        Some(&payer.pubkey()),
        &[&payer],
        blockhash,
    );
    let signature = *transaction.signatures.first().expect("signed transaction");
    (transaction, signature)
}

#[test]
fn returns_the_transaction_signature_after_confirmation() {
    let client = RpcClient::new_mock("succeeds");
    let (transaction, signature) = transaction();

    assert_eq!(
        send_and_confirm(&client, &transaction, None).expect("transaction confirms"),
        signature
    );
}

#[test]
fn preserves_rpc_errors_for_confirmed_execution_failures() {
    let client = RpcClient::new_mock("instruction_error");
    let (transaction, _) = transaction();

    let error = send_and_confirm(&client, &transaction, None).expect_err("failed execution");
    assert!(error.get_transaction_error().is_some());
}

#[test]
fn does_not_accept_a_mismatched_rpc_signature() {
    let client = RpcClient::new_mock("malicious");
    let (transaction, _) = transaction();

    assert!(send_and_confirm(&client, &transaction, None).is_err());
}

#[test]
fn recovers_signature_when_send_response_is_malformed_but_status_confirms() {
    let mut mocks = HashMap::new();
    mocks.insert(RpcRequest::SendTransaction, json!(null));
    let client = RpcClient::new_mock_with_mocks("succeeds", mocks);
    let (transaction, signature) = transaction();

    assert_eq!(
        send_and_confirm(&client, &transaction, None).expect("confirmed signature"),
        signature
    );
}

#[test]
fn malformed_send_does_not_hide_execution_failure() {
    let mut mocks = HashMap::new();
    mocks.insert(RpcRequest::SendTransaction, json!(null));
    let client = RpcClient::new_mock_with_mocks("account_in_use", mocks);
    let (transaction, _) = transaction();

    let error = send_and_confirm(&client, &transaction, None).expect_err("failed execution");
    assert!(error.get_transaction_error().is_some());
}

#[test]
fn keeps_an_unconfirmed_signature_as_an_error_after_expiry() {
    let mut mocks = HashMap::new();
    mocks.insert(
        RpcRequest::IsBlockhashValid,
        json!({
            "context": { "slot": 1, "apiVersion": null },
            "value": false
        }),
    );
    let client = RpcClient::new_mock_with_mocks("sig_not_found", mocks);
    let (transaction, _) = transaction();

    assert!(send_and_confirm(&client, &transaction, Some(0)).is_err());
}
