//! getBlock over a GetBlock JSON-RPC endpoint.

use crate::block::Block;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::json;
use std::time::Duration;

pub struct Rpc {
    url: String,
    http: reqwest::Client,
}

impl Rpc {
    /// `url` looks like `https://shared.eu-central-1.getblock.io/<ACCESS_TOKEN>/`
    pub fn new(url: impl Into<String>) -> Result<Self> {
        let url = url.into();
        // The access token travels in the URL, so never send it unencrypted.
        if !url.starts_with("https://") {
            bail!("the endpoint URL must start with https://");
        }
        // Without timeouts, a node that stops answering would hang the program
        // forever. A full block can take several seconds, so allow 60 s per call.
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build()
            .context("building HTTP client")?;
        Ok(Self { url, http })
    }

    async fn call(&self, method: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        // The access token is part of the URL, so strip the URL from every
        // reqwest error before it can reach a log or terminal.
        let v: serde_json::Value = self
            .http
            .post(&self.url)
            .json(&body)
            .send()
            .await
            .map_err(|e| e.without_url())
            .context("sending request")?
            .error_for_status()
            .map_err(|e| e.without_url())?
            .json()
            .await
            .map_err(|e| e.without_url())
            .context("decoding response")?;
        if let Some(e) = v.get("error") {
            return Err(anyhow!("rpc error: {e}"));
        }
        v.get("result")
            .cloned()
            .ok_or_else(|| anyhow!("no result field"))
    }

    pub async fn get_slot(&self) -> Result<u64> {
        let r = self
            .call("getSlot", json!([{"commitment": "confirmed"}]))
            .await?;
        r.as_u64().ok_or_else(|| anyhow!("bad slot"))
    }

    /// Returns None for skipped slots (the node has no block for them).
    pub async fn get_block(&self, slot: u64) -> Result<Option<Block>> {
        let params = json!([slot, {
            "encoding": "jsonParsed",
            "transactionDetails": "full",
            "rewards": false,
            "maxSupportedTransactionVersion": 1,
            "commitment": "confirmed"
        }]);
        match self.call("getBlock", params).await {
            Ok(v) => Ok(Some(serde_json::from_value(v)?)),
            Err(e) if e.to_string().contains("-32007") || e.to_string().contains("-32009") => {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }
}
