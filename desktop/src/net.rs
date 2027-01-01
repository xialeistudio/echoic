//! Fetching text and downloading files.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig, TlsProvider},
};

use crate::{proxy, tr};

/// Far more than any episode.
const LIMIT: u64 = 1 << 30;

fn agent() -> Agent {
    Agent::config_builder()
        // Also refuses to be redirected to an address without encryption.
        .https_only(true)
        .proxy(proxy::current())
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                // Windows completes a chain with a root of its own, which ureq's list may not have.
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .user_agent("Echoic/0.1")
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .build()
        .into()
}

pub fn text(url: &str) -> Result<String> {
    // The BBC server drops connections now and then.
    let mut last = None;
    for _ in 0..3 {
        match agent().get(url).call() {
            Ok(mut response) => {
                let body = response.body_mut().with_config().limit(20 << 20);
                return Ok(body.read_to_string()?);
            }
            Err(e) => last = Some(e),
        }
    }
    Err(last.map_or_else(|| anyhow::anyhow!("no answer"), Into::into))
}

#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub cancelled: AtomicBool,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            return 0.0;
        }
        (self.done.load(Ordering::Relaxed) as f32 / total as f32).min(1.0)
    }
}

/// The BBC's links name the protocol of the address they lead to.
fn encrypted(url: &str) -> String {
    url.replace("/proto/http/", "/proto/https/")
}

/// Download to `dest`, continuing an earlier attempt. `dest` appears only once it is complete.
pub fn download(url: &str, dest: &Path, expected: Option<u64>, progress: &Progress) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = dest.with_extension("part");
    let mut have = fs::metadata(&part).map_or(0, |m| m.len());
    if expected.is_some_and(|size| have > size) {
        have = 0;
    }
    if have == 0 || expected != Some(have) {
        let mut request = agent().get(encrypted(url));
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let mut response = request.call().context(tr!("error.download"))?;
        if response.status() != 206 {
            have = 0;
        }
        let size = response.body().content_length().map(|n| n + have);
        let total = expected.or(size).unwrap_or(0);
        ensure!(total <= LIMIT, "{}", tr!("error.download"));
        progress.total.store(total, Ordering::Relaxed);
        progress.done.store(have, Ordering::Relaxed);
        let mut file: File = OpenOptions::new()
            .create(true)
            .write(true)
            .append(have > 0)
            .truncate(have == 0)
            .open(&part)?;
        let mut reader = response.body_mut().as_reader();
        let mut buffer = vec![0u8; 256 * 1024];
        let mut got = have;
        loop {
            if progress.cancelled.load(Ordering::Relaxed) {
                bail!("{}", tr!("error.cancelled"));
            }
            let n = reader.read(&mut buffer).context(tr!("error.interrupted"))?;
            if n == 0 {
                break;
            }
            got += n as u64;
            ensure!(got <= LIMIT, "{}", tr!("error.download"));
            file.write_all(&buffer[..n])?;
            progress.done.fetch_add(n as u64, Ordering::Relaxed);
        }
        file.flush()?;
        ensure!(total == 0 || got == total, "{}", tr!("error.interrupted"));
    }
    fs::rename(&part, dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_fetched_without_encryption() {
        let bbc = "https://open.live.bbc.co.uk/a/proto/http/vpid/p0.mp3";
        assert_eq!(
            encrypted(bbc),
            "https://open.live.bbc.co.uk/a/proto/https/vpid/p0.mp3"
        );
        let refused = agent().get("http://127.0.0.1:9/").call();
        assert!(matches!(refused, Err(ureq::Error::RequireHttpsOnly(_))));
    }
}
