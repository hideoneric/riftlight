//! Update check decisions and the update download (local server only).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use rl_engine::update::{
    Download, Platform, RELEASES_PAGE, Release, download, newer_release, parse_digest,
    parse_version,
};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A trimmed, synthetic answer of GitHub's `releases/latest`.
fn answer_with(tag: &str, url: &str, assets: &str) -> String {
    format!(
        r#"{{"tag_name":"{tag}","html_url":"{url}","name":"Riftlight {tag}",
            "draft":false,"prerelease":false,"assets":[{assets}]}}"#
    )
}

fn answer(tag: &str, url: &str) -> String {
    answer_with(tag, url, "")
}

const PAGE: &str = "https://github.com/hideoneric/riftlight/releases/tag/v0.3.0";
const FILES: &str = "https://github.com/hideoneric/riftlight/releases/download/v0.3.0";
const DIGEST: &str = "sha256:00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn asset(name: &str, url: &str, digest: Option<&str>) -> String {
    let digest = digest.map_or("null".to_owned(), |d| format!("\"{d}\""));
    format!(r#"{{"name":"{name}","browser_download_url":"{url}","size":1234,"digest":{digest}}}"#)
}

fn two_assets() -> String {
    [
        asset(
            "Riftlight-0.3.0-setup.exe",
            &format!("{FILES}/Riftlight-0.3.0-setup.exe"),
            Some(DIGEST),
        ),
        asset(
            "Riftlight-macos-intel.zip",
            &format!("{FILES}/Riftlight-macos-intel.zip"),
            Some(DIGEST),
        ),
    ]
    .join(",")
}

#[test]
fn parses_plain_versions_only() {
    assert_eq!(parse_version("0.3.0"), Some([0, 3, 0]));
    assert_eq!(parse_version("v1.12.4"), Some([1, 12, 4]));
    assert_eq!(parse_version(" v2.0.0 "), Some([2, 0, 0]));
    assert_eq!(parse_version("1.2"), None);
    assert_eq!(parse_version("1.2.3.4"), None);
    assert_eq!(parse_version("1.2.3-beta"), None);
    assert_eq!(parse_version("latest"), None);
}

#[test]
fn newer_tag_is_an_update() {
    assert_eq!(
        newer_release(&answer("v0.3.0", PAGE), "0.2.9", Platform::Windows),
        Some(Release {
            version: "0.3.0".into(),
            url: PAGE.into(),
            download: None,
        })
    );
    // Numbers compare as numbers, not text.
    assert!(newer_release(&answer("v0.10.0", PAGE), "0.9.0", Platform::Windows).is_some());
}

#[test]
fn same_or_older_tag_is_not_an_update() {
    assert_eq!(
        newer_release(&answer("v0.2.0", PAGE), "0.2.0", Platform::Windows),
        None
    );
    assert_eq!(
        newer_release(&answer("v0.1.5", PAGE), "0.2.0", Platform::Windows),
        None
    );
}

#[test]
fn odd_answers_are_ignored() {
    assert_eq!(newer_release("not json", "0.1.0", Platform::Windows), None);
    assert_eq!(newer_release("{}", "0.1.0", Platform::Windows), None);
    assert_eq!(
        newer_release(&answer("nightly", PAGE), "0.1.0", Platform::Windows),
        None
    );
    assert_eq!(
        newer_release(&answer("v9.0.0-rc1", PAGE), "0.1.0", Platform::Windows),
        None
    );
}

#[test]
fn release_link_stays_on_github() {
    let release = newer_release(
        &answer("v1.0.0", "https://example.com/x"),
        "0.1.0",
        Platform::Windows,
    )
    .expect("newer");
    assert_eq!(release.url, RELEASES_PAGE);
}

#[test]
fn picks_the_file_for_the_platform() {
    let body = answer_with("v0.3.0", PAGE, &two_assets());
    let windows = newer_release(&body, "0.2.0", Platform::Windows)
        .and_then(|r| r.download)
        .expect("windows file");
    assert_eq!(windows.name, "Riftlight-0.3.0-setup.exe");
    assert_eq!(windows.url, format!("{FILES}/Riftlight-0.3.0-setup.exe"));
    assert_eq!(windows.size, 1234);
    assert_eq!(windows.sha256[..2], [0x00, 0x11]);

    // Only the zip for this build's CPU fits; the answer has the Intel one.
    let mac = newer_release(&body, "0.2.0", Platform::MacOs).and_then(|r| r.download);
    if cfg!(target_arch = "aarch64") {
        assert_eq!(mac, None);
    } else {
        assert_eq!(mac.expect("mac file").name, "Riftlight-macos-intel.zip");
    }

    let other = newer_release(&body, "0.2.0", Platform::Other).expect("newer");
    assert_eq!(other.download, None);
}

#[test]
fn files_without_checksum_or_off_github_are_not_offered() {
    let no_digest = asset(
        "Riftlight-0.3.0-setup.exe",
        &format!("{FILES}/Riftlight-0.3.0-setup.exe"),
        None,
    );
    let elsewhere = asset(
        "Riftlight-0.3.0-setup.exe",
        "https://example.com/Riftlight-0.3.0-setup.exe",
        Some(DIGEST),
    );
    for assets in [no_digest, elsewhere] {
        let body = answer_with("v0.3.0", PAGE, &assets);
        let release = newer_release(&body, "0.2.0", Platform::Windows).expect("newer");
        assert_eq!(release.download, None, "{assets}");
    }
}

#[test]
fn parses_digests() {
    assert_eq!(parse_digest(DIGEST).map(|d| d[31]), Some(0xff));
    assert_eq!(parse_digest("sha256:abc"), None);
    assert_eq!(parse_digest(&DIGEST.replace("sha256", "sha512")), None);
    assert_eq!(parse_digest(&DIGEST.replace("ff", "zz")), None);
    // `u8::from_str_radix` alone would accept a sign.
    assert_eq!(parse_digest(&DIGEST.replace("00", "+0")), None);
}

/// A directory under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "rl-update-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Serves `body` once per connection, for any path, and returns the URL.
async fn serve(body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
            });
        }
    });
    format!("http://{addr}/Riftlight-0.3.0-setup.exe")
}

fn file_for(body: &[u8], url: String) -> Download {
    Download {
        name: "Riftlight-0.3.0-setup.exe".into(),
        url,
        size: body.len() as u64,
        sha256: Sha256::digest(body).into(),
    }
}

#[tokio::test]
async fn download_keeps_a_matching_file() {
    let body: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
    let file = file_for(&body, serve(body.clone()).await);
    let dir = TempDir::new();
    // An old installer in the folder is removed.
    std::fs::create_dir_all(&dir.0).expect("dir");
    std::fs::write(dir.0.join("Riftlight-0.2.0-setup.exe"), b"old").expect("old");

    let mut seen = Vec::new();
    let path = download(&file, &dir.0, |p| seen.push(p))
        .await
        .expect("download");
    assert_eq!(std::fs::read(&path).expect("read"), body);
    assert_eq!(
        path.file_name().and_then(|n| n.to_str()),
        Some(file.name.as_str())
    );
    assert!(!dir.0.join("Riftlight-0.2.0-setup.exe").exists());
    assert_eq!(seen.first(), Some(&0));
    assert_eq!(seen.last(), Some(&100));
    assert!(seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
}

#[tokio::test]
async fn download_rejects_a_wrong_checksum() {
    let body = b"not the installer".to_vec();
    let mut file = file_for(&body, serve(body.clone()).await);
    file.sha256[0] ^= 1;
    let dir = TempDir::new();
    let error = download(&file, &dir.0, |_| {}).await.expect_err("bad hash");
    assert!(error.contains("checksum"), "{error}");
    assert!(!dir.0.join(&file.name).exists());
}

#[tokio::test]
async fn download_rejects_a_wrong_size() {
    let body = b"short".to_vec();
    let mut file = file_for(&body, serve(body.clone()).await);
    file.size += 10;
    let dir = TempDir::new();
    let error = download(&file, &dir.0, |_| {}).await.expect_err("short");
    assert!(error.contains("ended early"), "{error}");

    file.size = 2;
    let error = download(&file, &dir.0, |_| {}).await.expect_err("long");
    assert!(error.contains("larger"), "{error}");
}
