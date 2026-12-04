//! Swap detection from balance changes.
//!
//! Idea: instead of decoding every DEX's instruction layout, look at what the
//! transaction did to the fee payer's balances. A swap is "one asset went down,
//! another went up". The programs invoked tell us which venue it was.

use crate::block::{Block, Tx};
use crate::programs;
use std::collections::BTreeMap;

pub const WSOL: &str = "So11111111111111111111111111111111111111112";

#[derive(Debug, Clone, PartialEq)]
pub struct Swap {
    pub signature: String,
    pub trader: String,
    pub venues: Vec<&'static str>,
    pub sold_mint: String,
    pub sold_raw: u128,
    pub sold_decimals: u8,
    pub bought_mint: String,
    pub bought_raw: u128,
    pub bought_decimals: u8,
}

impl Swap {
    pub fn sold_ui(&self) -> f64 { self.sold_raw as f64 / 10f64.powi(self.sold_decimals as i32) }
    pub fn bought_ui(&self) -> f64 { self.bought_raw as f64 / 10f64.powi(self.bought_decimals as i32) }
}

/// Every program touched by the transaction, top level and inner (CPI) instructions.
fn programs_invoked(tx: &Tx) -> Vec<&str> {
    let mut v: Vec<&str> = tx.transaction.message.instructions.iter().map(|i| i.program_id.as_str()).collect();
    if let Some(m) = &tx.meta {
        for g in &m.inner_instructions {
            v.extend(g.instructions.iter().map(|i| i.program_id.as_str()));
        }
    }
    v
}

/// Net change per mint for one owner. Native SOL is folded into the WSOL mint so
/// "buy with SOL" and "buy with wrapped SOL" look the same.
fn deltas(tx: &Tx, owner: &str, owner_index: usize) -> BTreeMap<String, (i128, u8)> {
    let mut d: BTreeMap<String, (i128, u8)> = BTreeMap::new();
    let Some(m) = &tx.meta else { return d };
    for b in &m.pre_token_balances {
        if b.owner.as_deref() == Some(owner) {
            let e = d.entry(b.mint.clone()).or_insert((0, b.ui_token_amount.decimals));
            e.0 -= b.ui_token_amount.amount.parse::<i128>().unwrap_or(0);
        }
    }
    for b in &m.post_token_balances {
        if b.owner.as_deref() == Some(owner) {
            let e = d.entry(b.mint.clone()).or_insert((0, b.ui_token_amount.decimals));
            e.0 += b.ui_token_amount.amount.parse::<i128>().unwrap_or(0);
        }
    }
    if let (Some(pre), Some(post)) = (m.pre_balances.get(owner_index), m.post_balances.get(owner_index)) {
        // This change includes the transaction fee. parse_tx ignores SOL changes
        // below its dust tolerance, so a plain fee payment is not read as a sale.
        let sol = *post as i128 - *pre as i128;
        let e = d.entry(WSOL.to_string()).or_insert((0, 9));
        e.0 += sol;
    }
    d
}

/// Parse one transaction. Returns None if it is not a recognisable swap.
pub fn parse_tx(tx: &Tx, fee_lamports_tolerance: i128) -> Option<Swap> {
    let meta = tx.meta.as_ref()?;
    if meta.err.is_some() {
        return None; // failed transactions did not move anything
    }
    let mut venues: Vec<&'static str> = programs_invoked(tx).into_iter().filter_map(programs::label).collect();
    venues.sort();
    venues.dedup();
    if venues.is_empty() {
        return None;
    }
    let (idx, payer) = tx.transaction.message.account_keys.iter().enumerate().find(|(_, k)| k.signer)?;
    let d = deltas(tx, &payer.pubkey, idx);

    // Ignore dust (the transaction fee on the SOL leg).
    let mut sold: Option<(&String, i128, u8)> = None;
    let mut bought: Option<(&String, i128, u8)> = None;
    for (mint, (delta, dec)) in &d {
        let dust = if mint == WSOL { fee_lamports_tolerance } else { 0 };
        if *delta < -dust {
            if sold.map_or(true, |s| delta.abs() > s.1.abs()) { sold = Some((mint, *delta, *dec)); }
        } else if *delta > dust {
            if bought.map_or(true, |b| *delta > b.1) { bought = Some((mint, *delta, *dec)); }
        }
    }
    let (s, b) = (sold?, bought?);
    Some(Swap {
        signature: tx.transaction.signatures.first()?.clone(),
        trader: payer.pubkey.clone(),
        venues,
        sold_mint: s.0.clone(),
        sold_raw: s.1.unsigned_abs(),
        sold_decimals: s.2,
        bought_mint: b.0.clone(),
        bought_raw: b.1 as u128,
        bought_decimals: b.2,
    })
}

pub fn parse_block(block: &Block) -> Vec<Swap> {
    block.transactions.iter().filter_map(|t| parse_tx(t, 100_000)).collect()
}
