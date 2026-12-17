//! GetBlock Solana Shred Streams decoder.
//!
//! Listens on a UDP port, reassembles data shreds into entry batches,
//! and prints every non-vote transaction (slot, signature, programs) live.
//!
//! Usage:
//!   cargo run --release -- 0.0.0.0:8001
//!   cargo run --release -- 0.0.0.0:8001 --votes      # include vote transactions

use serde::Deserialize;
use socket2::{Domain, Protocol, Socket, Type};
use solana_sdk::transaction::VersionedTransaction;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

// ---- Shred wire format (Agave) -------------------------------------------
// Common header (83 bytes):
//   signature [64] | variant u8 | slot u64 | index u32 | version u16 | fec_set_index u32
// Data header (5 bytes):
//   parent_offset u16 | flags u8 | size u16
const OFF_VARIANT: usize = 64;
const OFF_SLOT: usize = 65;
const OFF_INDEX: usize = 73;
const OFF_FLAGS: usize = 85;
const OFF_SIZE: usize = 86;
const DATA_HEADERS_LEN: usize = 88;

const DATA_COMPLETE_SHRED: u8 = 0b0100_0000;
const VOTE_PROGRAM: &str = "Vote111111111111111111111111111111111111111";
const SLOTS_TO_KEEP: u64 = 64;

/// One ledger entry. Its bincode layout matches `solana_entry::entry::Entry`.
#[derive(Deserialize)]
struct Entry {
    #[allow(dead_code)]
    num_hashes: u64,
    #[allow(dead_code)]
    hash: [u8; 32],
    transactions: Vec<VersionedTransaction>,
}

struct DataShred<'a> {
    slot: u64,
    index: u32,
    data_complete: bool,
    payload: &'a [u8],
}

fn is_data_shred(variant: u8) -> bool {
    // Legacy data = 0xA5. Merkle data = 0x8_, chained = 0x9_, resigned chained = 0xB_.
    variant == 0xA5 || matches!(variant & 0xF0, 0x80 | 0x90 | 0xB0)
}

fn parse_data_shred(pkt: &[u8]) -> Option<DataShred<'_>> {
    if pkt.len() < DATA_HEADERS_LEN || !is_data_shred(pkt[OFF_VARIANT]) {
        return None; // coding shreds (erasure parity) are skipped
    }
    let slot = u64::from_le_bytes(pkt[OFF_SLOT..OFF_SLOT + 8].try_into().ok()?);
    let index = u32::from_le_bytes(pkt[OFF_INDEX..OFF_INDEX + 4].try_into().ok()?);
    let flags = pkt[OFF_FLAGS];
    let size = u16::from_le_bytes(pkt[OFF_SIZE..OFF_SIZE + 2].try_into().ok()?) as usize;
    if size < DATA_HEADERS_LEN || size > pkt.len() {
        return None;
    }
    Some(DataShred {
        slot,
        index,
        data_complete: flags & DATA_COMPLETE_SHRED != 0,
        payload: &pkt[DATA_HEADERS_LEN..size],
    })
}

/// Shreds collected for one slot.
#[derive(Default)]
struct SlotState {
    shreds: BTreeMap<u32, Vec<u8>>,
    completes: BTreeSet<u32>, // indices flagged DATA_COMPLETE
    decoded: BTreeSet<u32>,   // batch end-indices already decoded
}

impl SlotState {
    /// Decode every batch whose shreds are all present. A batch runs from the
    /// shred after the previous DATA_COMPLETE shred up to the next one.
    fn try_decode(&mut self) -> Vec<Vec<Entry>> {
        let mut out = Vec::new();
        let mut start = 0u32;
        for &end in &self.completes {
            if !self.decoded.contains(&end) && (start..=end).all(|i| self.shreds.contains_key(&i)) {
                let mut buf = Vec::new();
                for i in start..=end {
                    buf.extend_from_slice(&self.shreds[&i]);
                }
                if let Ok(entries) = bincode::deserialize::<Vec<Entry>>(&buf) {
                    out.push(entries);
                }
                self.decoded.insert(end);
            }
            start = end + 1;
        }
        out
    }
}

fn bind(addr: &str) -> std::io::Result<UdpSocket> {
    let addr: SocketAddr = addr.parse().expect("listen address like 0.0.0.0:8001");
    let sock = Socket::new(Domain::for_address(addr), Type::DGRAM, Some(Protocol::UDP))?;
    // A large receive buffer absorbs bursts. Raise net.core.rmem_max to let this take full effect.
    let _ = sock.set_recv_buffer_size(64 * 1024 * 1024);
    sock.set_reuse_address(true)?;
    sock.bind(&addr.into())?;
    Ok(sock.into())
}

fn short(s: &str) -> String {
    if s.len() > 12 { format!("{}…", &s[..12]) } else { s.to_string() }
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let listen = args.get(1).map(String::as_str).unwrap_or("0.0.0.0:8001");
    let show_votes = args.iter().any(|a| a == "--votes");

    let sock = bind(listen)?;
    eprintln!("Listening for GetBlock shreds on udp://{listen} (Ctrl+C to stop)");

    let mut slots: HashMap<u64, SlotState> = HashMap::new();
    let mut highest_slot = 0u64;
    let mut buf = [0u8; 1500];
    let (mut pkts, mut data_pkts, mut txs, mut votes) = (0u64, 0u64, 0u64, 0u64);
    let mut last_stats = Instant::now();

    loop {
        let (n, _) = sock.recv_from(&mut buf)?;
        pkts += 1;

        if let Some(shred) = parse_data_shred(&buf[..n]) {
            data_pkts += 1;
            if shred.slot + SLOTS_TO_KEEP < highest_slot {
                continue; // too old, already pruned
            }
            highest_slot = highest_slot.max(shred.slot);

            let state = slots.entry(shred.slot).or_default();
            state.shreds.entry(shred.index).or_insert_with(|| shred.payload.to_vec());
            if shred.data_complete {
                state.completes.insert(shred.index);
            }

            for entries in state.try_decode() {
                for tx in entries.iter().flat_map(|e| &e.transactions) {
                    let keys = tx.message.static_account_keys();
                    let programs: Vec<String> = tx
                        .message
                        .instructions()
                        .iter()
                        .filter_map(|ix| keys.get(ix.program_id_index as usize))
                        .map(|p| p.to_string())
                        .collect();
                    let is_vote = programs.iter().any(|p| p == VOTE_PROGRAM);
                    if is_vote {
                        votes += 1;
                        if !show_votes {
                            continue;
                        }
                    }
                    txs += 1;
                    let sig = tx.signatures.first().map(|s| s.to_string()).unwrap_or_default();
                    let mut uniq: Vec<String> = Vec::new();
                    for p in programs.iter().map(|p| short(p)) {
                        if !uniq.contains(&p) {
                            uniq.push(p);
                        }
                    }
                    println!("slot {}  {}  programs: {}", shred.slot, sig, uniq.join(", "));
                }
            }
        }

        // Drop old slots so memory stays flat.
        if slots.len() > SLOTS_TO_KEEP as usize * 2 {
            slots.retain(|s, _| s + SLOTS_TO_KEEP >= highest_slot);
        }

        if last_stats.elapsed() >= Duration::from_secs(10) {
            eprintln!(
                "[stats] packets {pkts} | data shreds {data_pkts} | txs shown {txs} | votes {votes} | tracking {} slots | latest slot {highest_slot}",
                slots.len()
            );
            last_stats = Instant::now();
        }
    }
}
