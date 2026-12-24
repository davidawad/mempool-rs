use mempool::{decode_bitcoin_page, TransferSummary};
use serde_json::Value;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let document: Value =
        serde_json::from_slice(include_bytes!("../tests/fixtures/bitcoin-txs.json"))?;
    let mut summary = TransferSummary::default();
    decode_bitcoin_page(
        document
            .as_array()
            .ok_or("synthetic fixture has no transactions")?,
        100_000.0,
        &mut summary,
    )?;
    println!("mempool.space synthetic sample");
    println!("Asset      >$1m   >$10m    Largest USD");
    println!(
        "BTC      {:>6} {:>7} {:>14.0}",
        summary.counts[0], summary.counts[1], summary.largest_usd
    );
    Ok(())
}
