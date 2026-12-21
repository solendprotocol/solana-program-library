//! Optional V1 wire support for the two commands that set a priority price.
use super::{
    is_parsable, value_of, App, Arg, ArgMatches, Error, Hash, Instruction, Pubkey, Signer,
};
use serde::{ser::SerializeTuple, Serialize, Serializer};
use solana_client::rpc_client::SerializableTransaction;
use solana_message::{
    v1::{self, TransactionConfig},
    VersionedMessage,
};
use solana_sdk::signature::Signature;
use solana_transaction::versioned::VersionedTransaction;
use std::{convert::TryFrom, num::NonZeroU32};

pub fn add_options(command: App<'static, 'static>) -> App<'static, 'static> {
    command
        .arg(
            Arg::with_name("v1-compute-unit-limit")
                .long("v1-compute-unit-limit")
                .takes_value(true)
                .validator(|s| match s.parse::<u32>() {
                    Ok(1..=1_400_000) => Ok(()),
                    _ => Err("expected 1 to 1400000 compute units".to_owned()),
                })
                .requires("v1-loaded-accounts-bytes")
                .help("Use a V1 transaction with this compute unit limit"),
        )
        .arg(
            Arg::with_name("v1-loaded-accounts-bytes")
                .long("v1-loaded-accounts-bytes")
                .takes_value(true)
                .validator(is_parsable::<NonZeroU32>)
                .requires("v1-compute-unit-limit")
                .help("Loaded account data limit in bytes for V1"),
        )
        .arg(
            Arg::with_name("v1-priority-fee-lamports")
                .long("v1-priority-fee-lamports")
                .takes_value(true)
                .validator(is_parsable::<u64>)
                .requires("v1-compute-unit-limit")
                .help("Total V1 priority fee in lamports (default zero)"),
        )
}

pub struct Options {
    units: u32,
    bytes: NonZeroU32,
    fee: Option<u64>,
}

impl Options {
    pub fn parse(matches: &ArgMatches) -> Option<Self> {
        Some(Self {
            units: value_of(matches, "v1-compute-unit-limit")?,
            bytes: value_of(matches, "v1-loaded-accounts-bytes")?,
            fee: value_of(matches, "v1-priority-fee-lamports"),
        })
    }

    pub fn build(
        &self,
        payer: &Pubkey,
        instructions: Vec<Instruction>,
        blockhash: Hash,
        signers: &[&dyn Signer],
    ) -> Result<WireTransaction, Error> {
        let mut config = TransactionConfig::empty().with_compute_unit_limit(self.units);
        config.loaded_accounts_data_size_limit = Some(self.bytes.get());
        config.priority_fee = self.fee;

        let instructions: Vec<_> = instructions
            .into_iter()
            .map(|ix| solana_message::Instruction {
                program_id: ix.program_id.to_bytes().into(),
                accounts: ix
                    .accounts
                    .into_iter()
                    .map(|meta| solana_message::AccountMeta {
                        pubkey: meta.pubkey.to_bytes().into(),
                        is_signer: meta.is_signer,
                        is_writable: meta.is_writable,
                    })
                    .collect(),
                data: ix.data,
            })
            .collect();

        let message = v1::Message::try_compile_with_config(
            &payer.to_bytes().into(),
            &instructions,
            blockhash.to_bytes().into(),
            config,
        )?;
        message.validate()?;
        let required = usize::from(message.header.num_required_signatures);
        if 1 + message.size() + required * v1::SIGNATURE_SIZE > v1::MAX_TRANSACTION_SIZE {
            return Err("V1 transaction exceeds the maximum wire size".into());
        }
        let message = VersionedMessage::V1(message);
        let bytes = message.serialize();
        let mut signatures = Vec::with_capacity(required);
        for address in &message.static_account_keys()[..required] {
            let signer = signers
                .iter()
                .find(|s| s.pubkey().to_bytes() == address.to_bytes())
                .ok_or_else(|| format!("missing signer for {address}"))?;
            let signature = signer.try_sign_message(&bytes)?;
            signatures.push(solana_transaction::Signature::try_from(signature.as_ref())?);
        }
        let signature = Signature::try_from(signatures[0].as_ref())?;
        let wire = wincode::serialize(&VersionedTransaction {
            signatures,
            message,
        })?;
        Ok(WireTransaction {
            wire,
            signature,
            blockhash,
        })
    }
}

/// The existing RPC client uses bincode. A tuple passes the SDK's complete wire
/// bytes through unchanged, without the length prefix of a serialized Vec.
pub struct WireTransaction {
    wire: Vec<u8>,
    signature: Signature,
    blockhash: Hash,
}

impl Serialize for WireTransaction {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut tuple = serializer.serialize_tuple(self.wire.len())?;
        for byte in &self.wire {
            tuple.serialize_element(byte)?;
        }
        tuple.end()
    }
}

impl SerializableTransaction for WireTransaction {
    fn get_signature(&self) -> &Signature {
        &self.signature
    }
    fn get_recent_blockhash(&self) -> &Hash {
        &self.blockhash
    }
    fn uses_durable_nonce(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests;
