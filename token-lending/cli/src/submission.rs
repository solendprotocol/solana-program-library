use solana_client::{
    client_error::{ClientErrorKind, Result},
    rpc_client::{RpcClient, SerializableTransaction},
    rpc_config::RpcSendTransactionConfig,
    rpc_request::RpcError,
};
use solana_sdk::{
    commitment_config::{CommitmentConfig, CommitmentLevel},
    signature::Signature,
};

// The CLI builds transactions with a recent blockhash, never a durable nonce.
pub(super) fn send_and_confirm(
    client: &RpcClient,
    transaction: &impl SerializableTransaction,
    rpc_retries: Option<usize>,
) -> Result<Signature> {
    let signature = *transaction.get_signature();
    let blockhash = transaction.get_recent_blockhash();
    let commitment = CommitmentConfig::confirmed();
    let error = match client.send_transaction_with_config(
        transaction,
        RpcSendTransactionConfig {
            preflight_commitment: Some(CommitmentLevel::Processed),
            max_retries: rpc_retries,
            ..Default::default()
        },
    ) {
        Ok(_) => match client.confirm_transaction_with_spinner(&signature, blockhash, commitment) {
            Ok(()) => return Ok(signature),
            Err(err) if err.get_transaction_error().is_some() => {
                eprintln!("Transaction {signature} failed.");
                return Err(err);
            }
            Err(err) => err,
        },
        // A lost or unreadable response can follow a successful submission.
        // Preserve explicit RPC rejections and mismatched signatures.
        Err(err) => match err.kind() {
            ClientErrorKind::Io(_)
            | ClientErrorKind::Reqwest(_)
            | ClientErrorKind::SerdeJson(_)
            | ClientErrorKind::RpcError(RpcError::ParseError(_)) => err,
            _ => return Err(err),
        },
    };

    // Check the original signature once. Never sign or submit a replacement.
    if let Ok(Some(status)) = client.get_signature_status_with_commitment(&signature, commitment) {
        if let Err(err) = status {
            eprintln!("Transaction {signature} failed.");
            return Err(err.into());
        }
        return Ok(signature);
    }

    let validity = match client.is_blockhash_valid(blockhash, CommitmentConfig::processed()) {
        Ok(true) => "blockhash still valid",
        Ok(false) => "blockhash no longer valid",
        Err(_) => "blockhash validity unknown",
    };
    eprintln!(
        "Could not confirm transaction {signature} ({validity}). Check its status before retrying."
    );
    Err(error)
}

#[cfg(test)]
mod tests;
