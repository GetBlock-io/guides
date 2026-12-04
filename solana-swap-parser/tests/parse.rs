use getblock_swap_parser::{block::Block, swap};

fn load() -> Block {
    serde_json::from_str(include_str!("fixtures/pumpfun_buy.json")).unwrap()
}

#[test]
fn finds_the_pumpfun_buy() {
    let swaps = swap::parse_block(&load());
    assert_eq!(swaps.len(), 1, "failed tx and plain transfer must be ignored");
    let s = &swaps[0];
    assert_eq!(s.venues, vec!["Pump.fun"]);
    assert_eq!(s.sold_mint, swap::WSOL);
    assert_eq!(s.sold_raw, 1_001_000_000); // 1.001 SOL leaves the wallet
    assert_eq!(s.bought_raw, 35_000_000_000);
    assert!((s.bought_ui() - 35_000.0).abs() < 1e-9);
}

#[test]
fn transfer_without_a_dex_is_not_a_swap() {
    let b = load();
    assert!(swap::parse_tx(&b.transactions[2], 100_000).is_none());
}
