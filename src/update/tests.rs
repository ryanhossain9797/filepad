use super::{newer, parse, switched_off, tag_name};

#[test]
fn versions_compare_as_numbers() {
    assert_eq!(newer("0.1.9", "v0.1.10").as_deref(), Some("0.1.10"));
    assert_eq!(newer("0.1.54", "v0.2.0").as_deref(), Some("0.2.0"));
    assert_eq!(newer("0.1.54", "v1.0.0").as_deref(), Some("1.0.0"));
    assert_eq!(newer("0.1.54", "v0.1.54"), None);
    assert_eq!(newer("0.1.55", "v0.1.54"), None);
    assert_eq!(newer("0.1.10", "v0.1.9"), None);
}

#[test]
fn only_plain_release_tags_count() {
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
        assert_eq!(newer("0.1.54", tag), None, "{tag}");
    }
    assert_eq!(parse("0.1.54"), Some((0, 1, 54)));
    assert_eq!(newer("not a version", "v9.9.9"), None);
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
