use serde::Serialize;
use solana_sdk::{hash::Hash, message::Message, pubkey::Pubkey, signature::{Keypair, Signer},
    system_instruction, transaction::{Transaction, VersionedTransaction}};
use std::net::UdpSocket;

#[derive(Serialize)]
struct Entry { num_hashes: u64, hash: [u8; 32], transactions: Vec<VersionedTransaction> }

fn shreds(slot: u64, start: u32, batch: &[u8], variant: u8) -> Vec<Vec<u8>> {
    // Chained Merkle data shred capacity: 1203 - 6*20 proof - 32 chained root - 88 headers = 963
    let chunks: Vec<&[u8]> = batch.chunks(963).collect();
    chunks.iter().enumerate().map(|(i, c)| {
        let mut p = vec![0u8; 88];
        p[64] = variant;
        p[65..73].copy_from_slice(&slot.to_le_bytes());
        p[73..77].copy_from_slice(&(start + i as u32).to_le_bytes());
        p[83..85].copy_from_slice(&1u16.to_le_bytes()); // parent offset: previous slot
        p[85] = if i == chunks.len() - 1 { 0x40 } else { 0 };
        p[86..88].copy_from_slice(&((88 + c.len()) as u16).to_le_bytes());
        p.extend_from_slice(c);
        p.resize(1203, 0); // Merkle proof/padding area
        p
    }).collect()
}

fn main() {
    let payer = Keypair::new();
    let mut sigs = vec![];
    let mut entries = vec![];
    for _ in 0..3 {
        let txs: Vec<VersionedTransaction> = (0..20).map(|_| {
            let ix = system_instruction::transfer(&payer.pubkey(), &Pubkey::new_unique(), 1);
            let tx = Transaction::new(&[&payer], Message::new(&[ix], Some(&payer.pubkey())), Hash::new_unique());
            sigs.push(tx.signatures[0].to_string());
            tx.into()
        }).collect();
        entries.push(Entry { num_hashes: 1, hash: [7; 32], transactions: txs });
    }
    let batch1 = bincode::serialize(&entries[..2]).unwrap();
    let batch2 = bincode::serialize(&entries[2..]).unwrap();
    let mut pkts = shreds(1000, 0, &batch1, 0x96);
    let n1 = pkts.len() as u32;
    pkts.extend(shreds(1000, n1, &batch2, 0x96));
    pkts.push(vec![0x46; 1228]); // a coding shred, must be ignored
    pkts.extend(pkts.clone());   // duplicates
    pkts.reverse();              // out of order
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    for p in &pkts { s.send_to(p, "127.0.0.1:9000").unwrap(); }
    eprintln!("sent {} packets, expecting {} txs", pkts.len(), sigs.len());
    std::fs::write("/tmp/expected.txt", sigs.join("\n")).unwrap();
}