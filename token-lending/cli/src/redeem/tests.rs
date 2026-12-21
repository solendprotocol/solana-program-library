use super::*;
use serde_json::{json, Value};
use solana_client::rpc_request::RpcRequest;

fn mock_rpc(units: Option<u64>, err: Value) -> RpcClient {
    let result = json!({
        "context": { "slot": 1 },
        "value": { "err": err, "unitsConsumed": units }
    });
    RpcClient::new_mock_with_mocks(
        "succeeds",
        [(RpcRequest::SimulateTransaction, result)].into(),
    )
}

fn redeem(rpc: &RpcClient, cap: u64) -> Result<Vec<Instruction>, Error> {
    budget_instructions(rpc, &Pubkey::new_unique(), &[], Some(cap))
}

#[test]
fn no_bid_preserves_instructions_without_simulating() {
    let rpc = RpcClient::new_mock("fails");
    let payer = Pubkey::new_unique();
    let original = [Instruction::new_with_bytes(
        Pubkey::new_unique(),
        &[7],
        vec![],
    )];
    for cap in [None, Some(0)] {
        assert_eq!(
            budget_instructions(&rpc, &payer, &original, cap).unwrap(),
            original
        );
    }
}

#[test]
fn rounds_limit_up_and_price_down_before_the_original_instructions() {
    let original = [1, 2].map(|n| Instruction::new_with_bytes(Pubkey::new_unique(), &[n], vec![]));
    let rpc = mock_rpc(Some(100_001), Value::Null);
    let result = budget_instructions(&rpc, &Pubkey::new_unique(), &original, Some(1_000)).unwrap();
    assert_eq!(
        result[0],
        ComputeBudgetInstruction::set_compute_unit_limit(110_002)
    );
    assert_eq!(
        result[1],
        ComputeBudgetInstruction::set_compute_unit_price(9_090)
    );
    assert_eq!(&result[2..], &original);
}

#[test]
fn caps_margin_at_transaction_limit() {
    let result = redeem(&mock_rpc(Some(1_399_999), Value::Null), 7).unwrap();
    assert_eq!(
        result[0],
        ComputeBudgetInstruction::set_compute_unit_limit(1_400_000)
    );
    assert_eq!(
        result[1],
        ComputeBudgetInstruction::set_compute_unit_price(5)
    );
}

#[test]
fn rejects_failed_simulation_and_invalid_estimates() {
    let err = json!({ "InstructionError": [0, "GenericError"] });
    assert!(redeem(&mock_rpc(Some(100_000), err), 1_000).is_err());
    for units in [None, Some(0), Some(1_400_001)] {
        assert!(redeem(&mock_rpc(units, Value::Null), 1_000).is_err());
    }
}

#[test]
fn rejects_unrepresentable_bids() {
    assert!(redeem(&mock_rpc(Some(1_400_000), Value::Null), 1).is_err());
    assert!(redeem(&mock_rpc(Some(100_000), Value::Null), u64::MAX).is_err());
}
