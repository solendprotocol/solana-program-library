use super::{
    ComputeBudgetInstruction, Error, Instruction, Message, Pubkey, RpcClient, Transaction,
};
use solana_client::rpc_config::RpcSimulateTransactionConfig;
use std::convert::TryFrom;

const MAX_UNITS: u32 = 1_400_000;

pub(super) fn budget_instructions(
    rpc: &RpcClient,
    payer: &Pubkey,
    instructions: &[Instruction],
    max_priority_fee_lamports: Option<u64>,
) -> Result<Vec<Instruction>, Error> {
    let Some(cap) = max_priority_fee_lamports.filter(|fee| *fee > 0) else {
        return Ok(instructions.to_vec());
    };

    // Simulate the same instruction layout without signing a spendable transaction.
    let mut budgeted = vec![
        ComputeBudgetInstruction::set_compute_unit_limit(MAX_UNITS),
        ComputeBudgetInstruction::set_compute_unit_price(0),
    ];
    budgeted.extend_from_slice(instructions);
    let probe = Transaction::new_unsigned(Message::new(&budgeted, Some(payer)));
    let simulation = rpc
        .simulate_transaction_with_config(
            &probe,
            RpcSimulateTransactionConfig {
                replace_recent_blockhash: true,
                commitment: Some(rpc.commitment()),
                ..Default::default()
            },
        )?
        .value;
    if let Some(err) = simulation.err {
        return Err(format!("Redemption simulation failed: {err}").into());
    }
    let consumed = simulation
        .units_consumed
        .filter(|&units| units > 0 && units <= u64::from(MAX_UNITS))
        .ok_or("Redemption simulation did not return a valid compute estimate")?;
    let limit = (consumed + consumed.div_ceil(10)).min(u64::from(MAX_UNITS)) as u32;

    // The runtime rounds the total fee up to lamports, so round the bid down.
    let price = u64::try_from(u128::from(cap) * 1_000_000 / u128::from(limit))
        .map_err(|_| "Priority fee exceeds the supported compute unit price")?;
    if price == 0 {
        return Err("Priority fee cap is too small for this compute limit".into());
    }
    budgeted[0] = ComputeBudgetInstruction::set_compute_unit_limit(limit);
    budgeted[1] = ComputeBudgetInstruction::set_compute_unit_price(price);
    Ok(budgeted)
}

#[cfg(test)]
mod tests;
