# GetBlock Shred Streams decoder

Listens on a UDP port, decodes Solana data shreds from GetBlock Shred Streams into
transactions, and prints them live.

## Run (on the server set as your shred destination)

    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    source ~/.cargo/env
    apt install -y build-essential pkg-config libssl-dev unzip
    unzip getblock-shred-decoder.zip && cd getblock-shred-decoder
    sysctl -w net.core.rmem_max=67108864
    cargo run --release -- 0.0.0.0:8001            # non-vote transactions
    cargo run --release -- 0.0.0.0:8001 --votes    # include vote transactions

Output: `slot <slot>  <signature>  programs: <program ids>`.
A stats line goes to stderr every 10 seconds.

## Notes
- Shreds are pre-execution: a printed transaction may still fail on-chain.
- Coding (erasure) shreds are skipped, so a batch with a lost data shred is skipped too.
- Shred signatures are not verified.
