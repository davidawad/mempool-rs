use mempool::Client;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new()?;
    let (bitcoin, source) = client.scan_bitcoin(1)?;
    println!("{}: {}", bitcoin.vintage, source);
    Ok(())
}
