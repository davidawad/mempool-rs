# mempool-rs

Find the largest Bitcoin transfers in the latest blocks, in dollars, from Rust with no API key.

![Transfers counted from an invented transaction page](docs/showcase/showcase.png)

*Real output on invented sample data; more in [docs/showcase.md](docs/showcase.md).*

Blocking Rust client for [mempool.space](https://mempool.space): it scans recent Bitcoin blocks for large transfers and values them in USD.

## Install

```toml
[dependencies]
mempool = { git = "https://github.com/davidawad/mempool-rs", tag = "v0.1.0" }
```

## Use

This example is mirrored by [examples/basic.rs](examples/basic.rs):

```rust
use mempool::Client;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new()?;
    let (bitcoin, source) = client.scan_bitcoin(1)?;
    println!("{}: {}", bitcoin.vintage, source);
    Ok(())
}
```

The client needs no API key. Use `Client::with_cache_dir(path)` to opt into a caller-owned cache, or add `.offline(true)` to use that cache without network access. Cached responses expire after 60 seconds unless offline mode is enabled. Network errors and malformed responses are returned as `Error`; transient requests receive up to three attempts with exponential delay and jitter.

## Endpoints and data

- mempool.space: `GET /api/v1/prices`, `GET /api/v1/blocks`, and `GET /api/block/:hash/txs/:start`; scans recent Bitcoin outputs.

The decoder is public for reuse, and the fixture preserves the response shape with synthetic values.

## Terms checked 2026-11-22

Reviewed the [mempool.space REST API documentation](https://mempool.space/docs/api/rest) and [Terms of Service](https://mempool.space/terms-of-service) on 2026-11-22. The ToS URL returned the site's application shell without readable terms text; no prohibition on read-only automated API access or this client's purpose was found in the API documentation. This client consumes public chain data and does not redistribute a source dataset.

| Question | Finding |
| --- | --- |
| Automated access allowed? | The REST API documents public endpoints and describes enforced rate limits, so automated access is supported subject to those limits. |
| Redistribution of data | The reviewed API docs and ToS page do not state a general redistribution rule. This client does not republish response bodies; output summaries are derived from public blockchain data. |
| Attribution required? | No attribution requirement was stated in the reviewed API docs or the readable ToS material. |
| Rate limits | Enforced; numeric limits are unpublished. Excess returns HTTP 429, and repeated excess may result in a ban. |

The client honors rate limits with bounded retries for transient errors. Avoid high-volume use; repeated 429s should be treated as a stop signal.

## Related crates

[`mempool_space`](https://crates.io/crates/mempool_space) covers more of the mempool.space API; its last release was in November 2024. [`rustywallet-mempool`](https://crates.io/crates/rustywallet-mempool) covers fees, addresses and transaction tracking. This crate only scans blocks for large transfers and reads the BTC price. Checked on crates.io 2026-12-24.

## License

GPL-3.0-or-later; see [LICENSE](LICENSE). Unofficial: see [NOT-AFFILIATED.md](NOT-AFFILIATED.md).
