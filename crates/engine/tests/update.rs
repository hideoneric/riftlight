//! Update check decisions (no network).

use rl_engine::update::{RELEASES_PAGE, Release, newer_release, parse_version};

/// A trimmed, synthetic answer of GitHub's `releases/latest`.
fn answer(tag: &str, url: &str) -> String {
    format!(
        r#"{{"tag_name":"{tag}","html_url":"{url}","name":"Riftlight {tag}",
            "draft":false,"prerelease":false,"assets":[]}}"#
    )
}

const PAGE: &str = "https://github.com/hideoneric/blitzgg-rust/releases/tag/v0.3.0";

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
        newer_release(&answer("v0.3.0", PAGE), "0.2.9"),
        Some(Release {
            version: "0.3.0".into(),
            url: PAGE.into(),
        })
    );
    // Numbers compare as numbers, not text.
    assert!(newer_release(&answer("v0.10.0", PAGE), "0.9.0").is_some());
}

#[test]
fn same_or_older_tag_is_not_an_update() {
    assert_eq!(newer_release(&answer("v0.2.0", PAGE), "0.2.0"), None);
    assert_eq!(newer_release(&answer("v0.1.5", PAGE), "0.2.0"), None);
}

#[test]
fn odd_answers_are_ignored() {
    assert_eq!(newer_release("not json", "0.1.0"), None);
    assert_eq!(newer_release("{}", "0.1.0"), None);
    assert_eq!(newer_release(&answer("nightly", PAGE), "0.1.0"), None);
    assert_eq!(newer_release(&answer("v9.0.0-rc1", PAGE), "0.1.0"), None);
}

#[test]
fn release_link_stays_on_github() {
    let release =
        newer_release(&answer("v1.0.0", "https://example.com/x"), "0.1.0").expect("newer");
    assert_eq!(release.url, RELEASES_PAGE);
}
