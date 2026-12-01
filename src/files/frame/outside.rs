use std::cell::Cell;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

pub struct Server {
    listener: TcpListener,
    reached: Cell<bool>,
}

impl Server {
    pub fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        Self {
            listener,
            reached: Cell::new(false),
        }
    }

    pub fn lures(&self, dir: &Path) -> Vec<PathBuf> {
        let server = format!("http://{}", self.listener.local_addr().unwrap());
        [
            ("edl.mp4", format!("# mpv EDL v0\n{server}/a.mp4,0,1\n")),
            (
                "hls.mp4",
                format!(
                    "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\n{server}/a.ts\n#EXT-X-ENDLIST\n"
                ),
            ),
            ("playlist.mp4", format!("#EXTM3U\n{server}/b.mp4\n")),
            ("list.m3u", format!("{server}/c.mp4\n")),
        ]
        .into_iter()
        .map(|(name, contents)| {
            let path = dir.join(name);
            std::fs::write(&path, contents).unwrap();
            path
        })
        .collect()
    }

    pub fn contacted(&self) -> bool {
        if self.listener.accept().is_ok() {
            self.reached.set(true);
        }
        self.reached.get()
    }
}
