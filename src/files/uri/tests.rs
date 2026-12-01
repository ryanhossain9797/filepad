use std::path::Path;

use rstest::rstest;

use super::*;

#[test]
fn it_escapes_like_glib() {
    assert_eq!(
        encode(Path::new("/home/deck/My Photos/a#b%c.png")),
        "file:///home/deck/My%20Photos/a%23b%25c.png"
    );
    assert_eq!(
        encode(Path::new("/x/it's(1)+=.png")),
        "file:///x/it's(1)+=.png"
    );
}

#[rstest]
#[case::plain("/home/deck/Games")]
#[case::spaces_and_percent("/home/deck/My 100% Games")]
#[case::unicode("/home/deck/ゲーム")]
#[case::root("/")]
fn paths_come_back_unchanged(#[case] path: &str) {
    assert_eq!(
        decode(&encode(Path::new(path))).as_deref(),
        Some(Path::new(path))
    );
}

#[cfg(unix)]
#[test]
fn names_that_arent_utf8_come_back_unchanged() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let path = Path::new(OsStr::from_bytes(b"/home/deck/caf\xe9"));
    assert_eq!(encode(path), "file:///home/deck/caf%E9");
    assert_eq!(decode(&encode(path)).as_deref(), Some(path));
}

#[rstest]
#[case::no_scheme("/home/deck")]
#[case::other_scheme("https://example.com/")]
#[case::relative("file://Games")]
#[case::short_escape("file:///a%2")]
#[case::bad_escape("file:///a%zz")]
fn other_strings_are_refused(#[case] text: &str) {
    assert_eq!(decode(text), None);
}
