use super::*;
use solana_sdk::{
    hash::Hash as SdkHash,
    instruction::{AccountMeta, Instruction as SdkInstruction},
    pubkey::Pubkey as SdkPubkey,
    signature::{Keypair, Signer as SdkSigner},
};

fn options() -> Options {
    Options {
        units: 200_000,
        bytes: NonZeroU32::new(4_000_000).unwrap(),
        fee: Some(7_500),
    }
}

fn instruction(payer: &SdkPubkey, other: &SdkPubkey) -> SdkInstruction {
    SdkInstruction {
        program_id: SdkPubkey::new_unique(),
        accounts: vec![
            AccountMeta::new(*payer, true),
            AccountMeta::new_readonly(*other, false),
        ],
        data: vec![1, 2, 3],
    }
}

#[test]
fn builds_v1_config_and_round_trips_wire_bytes() {
    let payer = Keypair::new();
    let other = SdkPubkey::new_unique();
    let tx = options()
        .build(
            &payer.pubkey(),
            vec![instruction(&payer.pubkey(), &other)],
            SdkHash::new_unique(),
            &[&payer],
        )
        .unwrap();
    let bytes = bincode::serialize(&tx).unwrap();
    let decoded: VersionedTransaction = wincode::deserialize(&bytes).unwrap();
    assert_eq!(bytes, wincode::serialize(&decoded).unwrap());
    let VersionedMessage::V1(message) = decoded.message else {
        panic!("expected a V1 message")
    };
    assert_eq!(message.config.compute_unit_limit, Some(200_000));
    assert_eq!(
        message.config.loaded_accounts_data_size_limit,
        Some(4_000_000)
    );
    assert_eq!(message.config.priority_fee, Some(7_500));
    assert_eq!(decoded.signatures.len(), 1);
}

#[test]
fn signs_all_required_accounts_in_message_order() {
    let payer = Keypair::new();
    let authority = Keypair::new();
    let mut ix = instruction(&payer.pubkey(), &authority.pubkey());
    ix.accounts[1].is_signer = true;
    let tx = options()
        .build(
            &payer.pubkey(),
            vec![ix],
            SdkHash::new_unique(),
            &[&authority, &payer],
        )
        .unwrap();
    let decoded: VersionedTransaction =
        wincode::deserialize(&bincode::serialize(&tx).unwrap()).unwrap();
    let message = decoded.message.serialize();
    assert_eq!(decoded.signatures.len(), 2);
    for (signature, signer) in decoded.signatures.iter().zip([&payer, &authority]) {
        assert_eq!(signature.as_ref(), signer.sign_message(&message).as_ref());
    }
    assert_eq!(*tx.get_signature(), payer.sign_message(&message));
    assert_eq!(
        tx.get_recent_blockhash().to_bytes(),
        decoded.message.recent_blockhash().to_bytes()
    );
}

#[test]
fn rejects_missing_required_signer() {
    let payer = Keypair::new();
    let authority = Keypair::new();
    let mut ix = instruction(&payer.pubkey(), &authority.pubkey());
    ix.accounts[1].is_signer = true;
    assert!(options()
        .build(&payer.pubkey(), vec![ix], SdkHash::new_unique(), &[&payer])
        .is_err());
}

#[test]
fn rejects_oversized_v1_wire_transaction() {
    let payer = Keypair::new();
    let other = SdkPubkey::new_unique();
    let mut ix = instruction(&payer.pubkey(), &other);
    ix.data = vec![0; v1::MAX_TRANSACTION_SIZE];
    assert!(options()
        .build(&payer.pubkey(), vec![ix], SdkHash::new_unique(), &[&payer])
        .is_err());
}

#[test]
fn rejects_incomplete_cli_v1_options() {
    let base = App::new("solend");
    assert!(add_options(base.clone())
        .get_matches_from_safe(vec!["solend", "--v1-compute-unit-limit", "200000"])
        .is_err());
    assert!(add_options(base.clone())
        .get_matches_from_safe(vec!["solend", "--v1-loaded-accounts-bytes", "4000000"])
        .is_err());
    let matches = add_options(base)
        .get_matches_from_safe(vec![
            "solend",
            "--v1-compute-unit-limit",
            "200000",
            "--v1-loaded-accounts-bytes",
            "4000000",
            "--v1-priority-fee-lamports",
            "7500",
        ])
        .unwrap();
    assert!(Options::parse(&matches).is_some());
}

#[test]
fn same_owner_and_payer_need_only_one_signature() {
    let payer = Keypair::new();
    let mut ix = instruction(&payer.pubkey(), &payer.pubkey());
    ix.accounts[1].is_signer = true;
    let tx = options()
        .build(
            &payer.pubkey(),
            vec![ix],
            SdkHash::new_unique(),
            &[&payer, &payer],
        )
        .unwrap();
    let decoded: VersionedTransaction = wincode::deserialize(&tx.wire).unwrap();
    assert_eq!(decoded.signatures.len(), 1);
    let rpc = solana_client::rpc_client::RpcClient::new_mock("succeeds".to_string());
    rpc.simulate_transaction(&tx).unwrap();
}
