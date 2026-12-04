//! Minimal serde types for a `getBlock` response (jsonParsed encoding, legacy, v0 and v1 transactions).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Block {
    pub blockhash: String,
    #[serde(rename = "parentSlot")]
    pub parent_slot: u64,
    #[serde(rename = "blockTime")]
    pub block_time: Option<i64>,
    #[serde(default)]
    pub transactions: Vec<Tx>,
}

#[derive(Debug, Deserialize)]
pub struct Tx {
    pub transaction: Inner,
    pub meta: Option<Meta>,
}

#[derive(Debug, Deserialize)]
pub struct Inner {
    pub signatures: Vec<String>,
    pub message: Message,
}

#[derive(Debug, Deserialize)]
pub struct Message {
    #[serde(rename = "accountKeys")]
    pub account_keys: Vec<AccountKey>,
    #[serde(default)]
    pub instructions: Vec<Ix>,
}

#[derive(Debug, Deserialize)]
pub struct AccountKey {
    pub pubkey: String,
    #[serde(default)]
    pub signer: bool,
}

#[derive(Debug, Deserialize)]
pub struct Ix {
    #[serde(rename = "programId")]
    pub program_id: String,
}

#[derive(Debug, Deserialize)]
pub struct Meta {
    pub err: Option<serde_json::Value>,
    #[serde(rename = "preTokenBalances", default)]
    pub pre_token_balances: Vec<TokenBalance>,
    #[serde(rename = "postTokenBalances", default)]
    pub post_token_balances: Vec<TokenBalance>,
    #[serde(rename = "preBalances", default)]
    pub pre_balances: Vec<u64>,
    #[serde(rename = "postBalances", default)]
    pub post_balances: Vec<u64>,
    #[serde(rename = "innerInstructions", default)]
    pub inner_instructions: Vec<InnerIxs>,
}

#[derive(Debug, Deserialize)]
pub struct InnerIxs {
    pub instructions: Vec<Ix>,
}

#[derive(Debug, Deserialize)]
pub struct TokenBalance {
    pub mint: String,
    pub owner: Option<String>,
    #[serde(rename = "uiTokenAmount")]
    pub ui_token_amount: UiAmount,
}

#[derive(Debug, Deserialize)]
pub struct UiAmount {
    /// Raw integer amount as a string (can exceed i64 for some tokens, so we parse as i128).
    pub amount: String,
    pub decimals: u8,
}
