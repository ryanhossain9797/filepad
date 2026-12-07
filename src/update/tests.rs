use super::{Checked, judge, parse, switched_off, tag_name};

fn newer(version: &str) -> Checked {
    Checked::Newer(version.to_owned())
}

#[test]
fn versions_compare_as_numbers() {
    assert_eq!(judge("0.1.9", Some("v0.1.10")), newer("0.1.10"));
    assert_eq!(judge("0.1.54", Some("v0.2.0")), newer("0.2.0"));
    assert_eq!(judge("0.1.54", Some("v1.0.0")), newer("1.0.0"));
    assert_eq!(judge("0.1.54", Some("v0.1.54")), Checked::Latest);
    assert_eq!(judge("0.1.55", Some("v0.1.54")), Checked::Latest);
    assert_eq!(judge("0.1.10", Some("v0.1.9")), Checked::Latest);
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
        assert_eq!(judge("0.1.54", Some(tag)), Checked::Failed, "{tag}");
    }
    assert_eq!(judge("not a version", Some("v9.9.9")), Checked::Failed);
    assert_eq!(parse("0.1.54"), Some((0, 1, 54)));
}

#[test]
fn the_tag_comes_from_githubs_reply() {
    let reply = r#"{"url":"x","tag_name":"v0.1.55","name":"Filepad v0.1.55","draft":false}"#;
    assert_eq!(tag_name(reply).as_deref(), Some("v0.1.55"));
    assert_eq!(tag_name(r#"{"message":"API rate limit exceeded"}"#), None);
    assert_eq!(tag_name(r#"{"tag_name":55}"#), None);
    assert_eq!(tag_name("<html>"), None);
}

#[test]
fn the_check_can_be_switched_off() {
    assert!(!switched_off(None));
    assert!(!switched_off(Some("")));
    assert!(!switched_off(Some("0")));
    assert!(switched_off(Some("1")));
    assert!(switched_off(Some("yes")));
}
