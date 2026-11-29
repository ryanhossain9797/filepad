use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

use super::*;

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn vivid(image: &RgbaImage) -> f64 {
    let colourful = image
        .pixels()
        .filter(|p| {
            let [r, g, b, _] = p.0;
            r.max(g).max(b) - r.min(g).min(b) > 80
        })
        .count();
    colourful as f64 / f64::from(image.width() * image.height())
}

#[test]
fn a_frame_comes_from_the_video_scaled_to_fit() {
    let image = grab(&data("clip.mp4"), 128).unwrap();
    assert!(image.width() <= 128 && image.height() <= 128);
    assert_eq!(image.width().max(image.height()), 128);
    assert!(vivid(&image) > 0.3, "{}", vivid(&image));
}

#[test]
fn a_small_frame_is_kept_at_its_size() {
    let image = grab(&data("clip.mp4"), 4096).unwrap();
    assert!(image.width() > 128 && image.width() < 4096);
}

#[test]
fn a_name_that_isnt_utf8_is_read() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp
        .path()
        .join(std::ffi::OsStr::from_bytes(b"clip \xff.mp4"));
    std::fs::copy(data("clip.mp4"), &path).unwrap();
    assert!(grab(&path, 128).is_ok());
}

#[test]
fn audio_has_no_picture() {
    let err = grab(&data("tone.flac"), 128).unwrap_err();
    assert!(matches!(err, Error::NoPicture), "{err:?}");
}

#[test]
fn a_file_that_isnt_a_video_has_no_picture() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("fake.mp4");
    std::fs::write(&path, "not a video").unwrap();
    let err = grab(&path, 128).unwrap_err();
    assert!(matches!(err, Error::NoPicture), "{err:?}");
}

#[test]
fn a_pipe_is_refused_without_opening_it() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("pipe.mp4");
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    let (send, grabbed) = mpsc::channel();
    thread::spawn(move || send.send(grab(&path, 128).err()));
    let err = grabbed
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("grabbing from a pipe blocked")
        .unwrap();
    assert!(matches!(err, Error::NotAFile), "{err:?}");
}

#[test]
fn only_bgr0_frames_of_the_stated_size_are_converted() {
    let shot = |format: &str, stride: i64, len: u8| {
        Node::Map(vec![
            ("w".into(), Node::Int64(2)),
            ("h".into(), Node::Int64(1)),
            ("stride".into(), Node::Int64(stride)),
            ("format".into(), Node::String(format.into())),
            ("data".into(), Node::ByteArray((0..len).collect())),
        ])
    };
    let image = rgba(&shot("bgr0", 12, 12)).unwrap();
    assert_eq!(image.dimensions(), (2, 1));
    assert_eq!(image.as_raw(), &[2, 1, 0, 255, 6, 5, 4, 255]);
    assert!(rgba(&shot("rgba", 12, 12)).is_none());
    assert!(rgba(&shot("bgr0", 4, 12)).is_none());
    assert!(rgba(&shot("bgr0", 12, 8)).is_none());
}

#[test]
fn a_portrait_phone_video_comes_out_upright() {
    let image = grab(&data("portrait.mp4"), 4096).unwrap();
    assert_eq!(image.dimensions(), (36, 64));
}

#[test]
fn an_anamorphic_video_comes_out_at_its_display_shape() {
    let image = grab(&data("anamorphic.mp4"), 4096).unwrap();
    assert_eq!(image.dimensions(), (128, 36));
}

#[test]
fn files_it_references_are_never_opened() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = format!("http://{}", listener.local_addr().unwrap());
    let clip = data("clip.mp4");
    let tmp = tempfile::tempdir().unwrap();
    for (name, contents) in [
        ("edl.mp4", format!("# mpv EDL v0\n{server}/a.mp4,0,1\n")),
        (
            "local-edl.mp4",
            format!("# mpv EDL v0\n{},0,1\n", clip.display()),
        ),
        (
            "hls.mp4",
            format!(
                "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\n{server}/a.ts\n#EXT-X-ENDLIST\n"
            ),
        ),
        ("playlist.mp4", format!("#EXTM3U\n{server}/b.mp4\n")),
    ] {
        let path = tmp.path().join(name);
        std::fs::write(&path, contents).unwrap();
        let err = grab(&path, 128).unwrap_err();
        assert!(matches!(err, Error::NoPicture), "{name}: {err:?}");
        assert!(listener.accept().is_err(), "{name} connected");
    }
}
