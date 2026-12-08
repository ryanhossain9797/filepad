use super::{Asset, Checked, Release, appimage_name, judge, parse, skipped};

fn reply(tag: &str) -> String {
    format!(r#"{{"tag_name":"{tag}","assets":[]}}"#)
}

fn version(checked: &Checked) -> Option<&str> {
    match checked {
        Checked::Newer(release) => Some(&release.version),
        Checked::Latest | Checked::Failed => None,
    }
}

#[test]
fn versions_compare_as_numbers() {
    let newer = |own: &str, tag: &str| version(&judge(own, Some(&reply(tag)))).map(str::to_owned);
    assert_eq!(newer("0.1.9", "v0.1.10").as_deref(), Some("0.1.10"));
    assert_eq!(newer("0.1.54", "v0.2.0").as_deref(), Some("0.2.0"));
    assert_eq!(newer("0.1.54", "v1.0.0").as_deref(), Some("1.0.0"));
    for (own, tag) in [
        ("0.1.54", "v0.1.54"),
        ("0.1.55", "v0.1.54"),
        ("0.1.10", "v0.1.9"),
    ] {
        assert_eq!(
            judge(own, Some(&reply(tag))),
            Checked::Latest,
            "{own} {tag}"
        );
    }
}

#[test]
fn no_reply_or_an_odd_tag_means_the_check_failed() {
    assert_eq!(judge("0.1.54", None), Checked::Failed);
    for tag in [
        "0.1.99",
        "v0.1",
        "v0.1.99.1",
        "v0.1.99-rc1",
        "v0..99",
        "v+0.1.99",
        "v0.1.x",
        "nightly",
        "",
    ] {
        assert_eq!(judge("0.1.54", Some(&reply(tag))), Checked::Failed, "{tag}");
    }
    assert_eq!(
        judge("not a version", Some(&reply("v9.9.9"))),
        Checked::Failed
    );
    for body in [
        r#"{"message":"API rate limit exceeded"}"#,
        r#"{"tag_name":55}"#,
        "<html>",
    ] {
        assert_eq!(judge("0.1.54", Some(body)), Checked::Failed, "{body}");
    }
    assert_eq!(parse("0.1.54"), Some((0, 1, 54)));
}

#[test]
fn a_newer_release_brings_its_appimage_and_signed_checksums() {
    let body = format!(
        r###"{{"tag_name":"v0.1.56","body":"## Highlights\r\n\r\n- **Update notice:** a dot\r\n- `Steam` artwork\r\n\r\nFilepad is licensed GPL-3.0","assets":[
            {{"name":"{}","browser_download_url":"https://example.org/a","size":22000000}},
            {{"name":"Filepad-other.AppImage","browser_download_url":"https://example.org/o","size":1}},
            {{"name":"SHA256SUMS","browser_download_url":"https://example.org/s","size":900}},
            {{"name":"SHA256SUMS.minisig","browser_download_url":"https://example.org/m","size":300}}
        ]}}"###,
        appimage_name()
    );
    let asset = |url: &str, size| {
        Some(Asset {
            url: url.to_owned(),
            size,
        })
    };
    assert_eq!(
        judge("0.1.55", Some(&body)),
        Checked::Newer(Release {
            version: "0.1.56".to_owned(),
            appimage: asset("https://example.org/a", 22_000_000),
            sums: asset("https://example.org/s", 900),
            signature: asset("https://example.org/m", 300),
            highlights: vec![
                "Update notice: a dot".to_owned(),
                "Steam artwork".to_owned()
            ],
        })
    );
    assert_eq!(
        judge("0.1.55", Some(&reply("v0.1.56"))),
        Checked::Newer(Release {
            version: "0.1.56".to_owned(),
            ..Release::default()
        })
    );
}

#[test]
fn skipping_a_version_covers_it_and_everything_older() {
    assert!(skipped("0.1.57", Some("0.1.57")));
    assert!(skipped("0.1.56", Some("0.1.57")));
    assert!(skipped("0.1.9", Some("0.1.10")));
    assert!(!skipped("0.1.58", Some("0.1.57")));
    assert!(!skipped("0.2.0", Some("0.1.99")));
    assert!(!skipped("0.1.57", None));
    assert!(!skipped("0.1.57", Some("soon")));
}

#[test]
fn highlights_are_the_bullets_under_their_heading() {
    let body = "Intro\n\n## Highlights\n\n- **One:** first\n* second\n\n- third\n\nFilepad is licensed\n- not this\n";
    assert_eq!(super::highlights(body), ["One: first", "second", "third"]);
    assert_eq!(
        super::highlights("## What's Changed\n- a PR\n"),
        Vec::<String>::new()
    );
    let many = format!("## Highlights\n{}", "- x\n".repeat(20));
    assert_eq!(super::highlights(&many).len(), 8);
}
