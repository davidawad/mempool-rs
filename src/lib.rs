//! Blocking client for the mempool.space REST API: recent large Bitcoin transfers and the BTC price.
use reqwest::blocking::Client as HttpClient;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const BTC_API: &str = "https://mempool.space/api";
const BTC_PRICE: &str = "https://mempool.space/api/v1/prices";
const CACHE_TTL: u64 = 60;

/// A source request or response decoding failure.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// HTTP client initialization failed.
    #[error("could not build HTTP client: {0}")]
    HttpClient(#[source] reqwest::Error),
    /// Network or cache operation failed.
    #[error("source request failed: {0}")]
    Request(String),
    /// The upstream response did not match its documented shape.
    #[error("invalid source response: {0}")]
    Decode(String),
}

/// Transfer totals above $1m and above $10m USD.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransferSummary {
    /// Counts for values over $1m and $10m USD.
    pub counts: [u64; 2],
    /// USD totals for values over $1m and $10m USD.
    pub totals_usd: [f64; 2],
    /// USD value of the largest output.
    pub largest_usd: f64,
    /// Native amount of the largest output.
    pub largest_amount: f64,
    /// Native unit of the largest transfer.
    pub largest_unit: &'static str,
    /// Identifier of the largest transfer.
    pub largest_txid: String,
    /// Describes the fetched source window.
    pub vintage: String,
}

impl TransferSummary {
    fn add(&mut self, amount: f64, unit: &'static str, price: f64, txid: &str) {
        let usd = amount * price;
        for (index, threshold) in [1_000_000.0, 10_000_000.0].iter().enumerate() {
            if usd > *threshold {
                self.counts[index] += 1;
                self.totals_usd[index] += usd;
            }
        }
        if usd > self.largest_usd {
            self.largest_usd = usd;
            self.largest_amount = amount;
            self.largest_unit = unit;
            txid.clone_into(&mut self.largest_txid);
        }
    }
}

/// Blocking access to mempool.space.
/// Persistent caching is optional and its directory is always supplied by the caller.
#[derive(Debug)]
pub struct Client {
    http: HttpClient,
    cache_dir: Option<PathBuf>,
    offline: bool,
}

impl Client {
    /// Create a client with no persistent cache.
    ///
    /// # Errors
    /// Returns an error if the TLS-backed HTTP client cannot be initialized.
    pub fn new() -> Result<Self, Error> {
        let http = HttpClient::builder()
            .timeout(Duration::from_secs(60))
            .user_agent(concat!("mempool-rs/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(Error::HttpClient)?;
        Ok(Self {
            http,
            cache_dir: None,
            offline: false,
        })
    }

    /// Cache responses under the caller-provided directory.
    #[must_use]
    pub fn with_cache_dir(mut self, path: impl AsRef<Path>) -> Self {
        self.cache_dir = Some(path.as_ref().to_path_buf());
        self
    }

    /// Use only cached responses; requires a configured cache directory.
    #[must_use]
    pub fn offline(mut self, offline: bool) -> Self {
        self.offline = offline;
        self
    }

    /// Fetch recent Bitcoin blocks, their transaction pages, and the BTC/USD price.
    ///
    /// # Errors
    /// Returns an error when a request fails or an upstream response cannot be decoded.
    pub fn scan_bitcoin(&self, block_count: usize) -> Result<(TransferSummary, String), Error> {
        let price_doc = self.get_json(BTC_PRICE)?;
        let price = price_doc
            .get("USD")
            .and_then(Value::as_f64)
            .filter(|n| *n > 0.0)
            .ok_or_else(|| {
                Error::Decode("mempool.space response has no positive BTC USD price".into())
            })?;
        let blocks_doc = self.get_json(&format!("{BTC_API}/v1/blocks"))?;
        let blocks = blocks_doc
            .as_array()
            .ok_or_else(|| Error::Decode("Bitcoin block response is not an array".into()))?;
        let count = block_count.max(1).min(blocks.len());
        let mut summary = TransferSummary {
            vintage: "Bitcoin blocks".into(),
            ..TransferSummary::default()
        };
        let mut evidence_url = BTC_API.to_owned();
        for block in blocks.iter().take(count) {
            let hash = field_str(block, "id", "Bitcoin block has no id")?;
            let height = field_u64(block, "height", "Bitcoin block has no height")?;
            let tx_count = field_u64(block, "tx_count", "Bitcoin block has no tx_count")?;
            summary.vintage = format!("Bitcoin block height {height} (latest {count} blocks)");
            let mut start = 0_u64;
            while start < tx_count {
                let url = format!("{BTC_API}/block/{hash}/txs/{start}");
                evidence_url.clone_from(&url);
                let page = self.get_json(&url)?;
                let txs = page.as_array().ok_or_else(|| {
                    Error::Decode("Bitcoin transaction page is not an array".into())
                })?;
                if txs.is_empty() {
                    break;
                }
                decode_bitcoin_page(txs, price, &mut summary)?;
                start +=
                    u64::try_from(txs.len()).map_err(|error| Error::Decode(error.to_string()))?;
            }
        }
        Ok((summary, evidence_url))
    }

    /// Fetch a GET endpoint and decode its JSON response.
    ///
    /// # Errors
    /// Returns an error when the request fails or the response is not valid JSON.
    pub fn get_json(&self, url: &str) -> Result<Value, Error> {
        let key = format!("GET {url}");
        if let Some(bytes) = self.read_cache(&key) {
            return parse_json(&bytes);
        }
        if self.offline {
            return Err(Error::Request(format!("offline cache miss for {url}")));
        }
        let response = Self::retry(|| {
            let response = self
                .http
                .get(url)
                .send()
                .map_err(|error| (error.to_string(), true))?;
            let status = response.status();
            if status.is_success() {
                Ok(response)
            } else {
                Err((
                    format!("HTTP status {status}"),
                    status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error(),
                ))
            }
        })?;
        let bytes = response
            .bytes()
            .map_err(|error| Error::Request(error.to_string()))?
            .to_vec();
        self.write_cache(&key, &bytes)?;
        parse_json(&bytes)
    }

    fn retry<T>(mut request: impl FnMut() -> Result<T, (String, bool)>) -> Result<T, Error> {
        let mut last_error = String::new();
        for attempt in 0_u32..3 {
            match request() {
                Ok(value) => return Ok(value),
                Err((error, retryable)) => {
                    last_error = error;
                    if !retryable {
                        break;
                    }
                }
            }
            if attempt < 2 {
                let jitter = (now_secs() + u64::from(attempt) * 37) % 75;
                thread::sleep(Duration::from_millis(100 * (1_u64 << attempt) + jitter));
            }
        }
        Err(Error::Request(last_error))
    }

    fn read_cache(&self, key: &str) -> Option<Vec<u8>> {
        let Some(root) = &self.cache_dir else {
            return None;
        };
        let name = digest(key.as_bytes());
        let Ok(bytes) = fs::read(root.join(&name)) else {
            return None;
        };
        let fetched = fs::read_to_string(root.join(format!("{name}.fetched")))
            .ok()
            .and_then(|value| value.parse::<u64>().ok());
        if self.offline || fetched.is_some_and(|at| now_secs().saturating_sub(at) <= CACHE_TTL) {
            Some(bytes)
        } else {
            None
        }
    }

    fn write_cache(&self, key: &str, bytes: &[u8]) -> Result<(), Error> {
        let Some(root) = &self.cache_dir else {
            return Ok(());
        };
        fs::create_dir_all(root).map_err(|error| Error::Request(error.to_string()))?;
        let name = digest(key.as_bytes());
        let body = root.join(&name);
        let temp = root.join(format!(".{name}.{}.tmp", std::process::id()));
        fs::write(&temp, bytes).map_err(|error| Error::Request(error.to_string()))?;
        fs::rename(temp, body).map_err(|error| Error::Request(error.to_string()))?;
        fs::write(root.join(format!("{name}.fetched")), now_secs().to_string())
            .map_err(|error| Error::Request(error.to_string()))
    }
}

/// Decode a mempool.space transaction page.
///
/// # Errors
/// Returns an error when a transaction has no identifier.
pub fn decode_bitcoin_page(
    txs: &[Value],
    price: f64,
    summary: &mut TransferSummary,
) -> Result<(), Error> {
    for tx in txs {
        let txid = field_str(tx, "txid", "Bitcoin transaction has no txid")?;
        if let Some(outputs) = tx.get("vout").and_then(Value::as_array) {
            for output in outputs {
                if let Some(sats) = output.get("value").and_then(Value::as_u64) {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "Bitcoin supply is below f64's exact integer range"
                    )]
                    let amount = sats as f64 / 100_000_000.0;
                    summary.add(amount, "BTC", price, txid);
                }
            }
        }
    }
    Ok(())
}

fn field_str<'a>(value: &'a Value, key: &str, message: &str) -> Result<&'a str, Error> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Decode(message.into()))
}
fn field_u64(value: &Value, key: &str, message: &str) -> Result<u64, Error> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| Error::Decode(message.into()))
}
fn parse_json(body: &[u8]) -> Result<Value, Error> {
    serde_json::from_slice(body).map_err(|error| Error::Decode(error.to_string()))
}
fn digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut out, byte| {
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0f)]));
            out
        })
}
fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_synthetic_bitcoin_fixture() {
        let txs: Value = serde_json::from_str(include_str!("../tests/fixtures/bitcoin-txs.json"))
            .expect("fixture parses");
        let mut summary = TransferSummary::default();
        decode_bitcoin_page(
            txs.as_array().expect("fixture is an array"),
            100_000.0,
            &mut summary,
        )
        .expect("page decodes");
        assert_eq!(summary.counts, [2, 1]);
        assert_eq!(summary.largest_txid, "fedcba9876543210");
    }
    #[test]
    #[ignore = "live unauthenticated mempool.space API smoke test"]
    fn live_mempool_api_returns_blocks() {
        let client = Client::new().expect("client builds");
        let rows = client
            .get_json(&format!("{BTC_API}/v1/blocks"))
            .expect("mempool.space responds");
        assert!(rows.as_array().is_some_and(|blocks| !blocks.is_empty()));
    }
}
