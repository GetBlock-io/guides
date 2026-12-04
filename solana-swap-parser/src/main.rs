use anyhow::Result;
use clap::Parser;
use getblock_swap_parser::{rpc::Rpc, swap};
use std::time::Duration;

#[derive(Parser)]
#[command(about = "Stream parsed DEX and launchpad swaps from a GetBlock Solana endpoint")]
struct Args {
    /// GetBlock endpoint, e.g. https://shared.eu-central-1.getblock.io/<ACCESS_TOKEN>/  (or set GETBLOCK_URL)
    #[arg(long, env = "GETBLOCK_URL")]
    url: String,
    /// Parse a single slot and exit. Without this, follow the chain tip.
    #[arg(long)]
    slot: Option<u64>,
    /// Only show swaps on this venue, e.g. "Pump.fun"
    #[arg(long)]
    venue: Option<String>,
}

fn print(slot: u64, s: &swap::Swap) {
    println!(
        "slot {slot} {} {} sold {:.6} {} for {:.6} {} ({})",
        s.venues.join("+"),
        &s.trader[..8],
        s.sold_ui(),
        &s.sold_mint[..6],
        s.bought_ui(),
        &s.bought_mint[..6],
        &s.signature
    );
}

#[tokio::main]
async fn main() -> Result<()> {
    let a = Args::parse();
    let rpc = Rpc::new(a.url);
    let show = |slot: u64, swaps: Vec<swap::Swap>| {
        for s in swaps.iter().filter(|s| {
            a.venue
                .as_ref()
                .map_or(true, |v| s.venues.contains(&v.as_str()))
        }) {
            print(slot, s);
        }
    };
    if let Some(slot) = a.slot {
        match rpc.get_block(slot).await? {
            Some(b) => show(slot, swap::parse_block(&b)),
            None => println!("slot {slot} was skipped or is not available"),
        }
        return Ok(());
    }
    let mut next = rpc.get_slot().await?;
    loop {
        let tip = rpc.get_slot().await?;
        while next <= tip {
            // A slot can be reported before its block is readable; retry a few times.
            let mut block = None;
            for _ in 0..5 {
                block = rpc.get_block(next).await?;
                if block.is_some() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            if let Some(b) = block {
                show(next, swap::parse_block(&b));
            }
            next += 1;
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
}
