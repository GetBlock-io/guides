# Parsing Solana swaps in Rust with GetBlock

This guide shows how to read blocks from a GetBlock Solana endpoint and turn them into a stream of swaps (who sold what, who bought what, on which DEX or launchpad). It uses plain JSON-RPC, so it works with any GetBlock Solana plan.

## What you will build

A small Rust program that:

1. Follows the chain tip with `getSlot`.
2. Fetches each block with `getBlock` (`jsonParsed`, full transaction details).
3. Finds swaps on Raydium, Orca, Meteora, Pump.fun, PumpSwap and Jupiter.
4. Prints one line per swap.

```text
slot 464901047 Pump.fun 7xKXtg2C sold 1.001000 So1111 for 35000.000000 MintTo (5swapSigAAAA)
```

## 1. Get an endpoint

Create a Solana endpoint on GetBlock and copy the URL. It looks like `https://shared.eu-central-1.getblock.io/<ACCESS_TOKEN>/`.

```bash
export GETBLOCK_URL="https://shared.eu-central-1.getblock.io/<ACCESS_TOKEN>/"
```

## 2. Fetch a block

`getBlock` needs three settings that trip people up:

- `maxSupportedTransactionVersion: 1`. Mainnet blocks now contain v1 transactions, and a lower value makes the node reject the whole block with error `-32015`.
- `encoding: "jsonParsed"`, so account keys and instructions come back readable.
- `commitment: "confirmed"`, to read blocks as early as possible.

Skipped slots have no block. The node answers with error `-32007` or `-32009`, which `src/rpc.rs` turns into `None`.

```rust
let params = json!([slot, {
    "encoding": "jsonParsed",
    "transactionDetails": "full",
    "rewards": false,
    "maxSupportedTransactionVersion": 1,
    "commitment": "confirmed"
}]);
```

## 3. Detect a swap from balance changes

Every DEX lays out its instructions differently. Decoding each one is a lot of work and breaks when a program upgrades. A simpler method works across all of them:

1. Take the fee payer (the first signer).
2. Compute how each token balance of that wallet changed: `postTokenBalances - preTokenBalances`, matched by owner and mint.
3. Add the native SOL change from `postBalances - preBalances`, counted as wrapped SOL, so buying with SOL and buying with WSOL look the same.
4. If one asset went down and another went up, and the transaction invoked a known DEX program, it is a swap.

The code is in `src/swap.rs`. The program list is in `src/programs.rs`. Programs are matched against both top-level and inner (CPI) instructions, so a swap routed through Jupiter is reported with every venue it touched.

## 4. Run it

```bash
cargo run --release                         # follow the tip, print every swap
cargo run --release -- --venue Pump.fun     # only Pump.fun
cargo run --release -- --slot 464901047     # parse one slot and exit
cargo test                                  # unit tests on a fixture block
```

## Known limits

- Blocks are fetched one at a time, and a full block can take several seconds to download. When following the tip, the program gradually falls behind the chain. For live data, fetch slots concurrently or use a gRPC stream.
- Amounts are the fee payer's net change. Multi-hop routes show the start and end asset, not each hop.
- A tiny SOL change (under 100,000 lamports) is ignored so fees and rent do not look like swaps.
- A bot that trades through a separate signer wallet, or a swap paid for by a relayer, will be attributed to the fee payer.
- Program IDs should be checked against each project's docs before you rely on them.
- The tests use a hand-built fixture. Run the program against your own endpoint before trusting the numbers.

## Where to go next

- Add price: divide the SOL side by the token side and multiply by the SOL price.
- Filter by token, trader, or minimum size.
- Fan the output out over WebSocket, QUIC or gRPC.
- For earlier signals, read the shred stream instead of waiting for `getBlock`.
