use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const DEFAULT_DELAY: Duration = Duration::from_millis(1500);
const QUIT_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Screenshot {
    path: PathBuf,
    started: Instant,
    delay: Duration,
    requested: bool,
    captured: Arc<AtomicBool>,
    quitting_since: Option<Instant>,
}

impl Screenshot {
    pub fn from_args() -> Option<Self> {
        let mut args = std::env::args()
            .skip_while(|arg| arg != "--screenshot")
            .skip(1);
        args.next().map(|path| Self {
            path: path.into(),
            started: Instant::now(),
            delay: std::env::var("FILEPAD_SCREENSHOT_DELAY_MS")
                .ok()
                .and_then(|ms| ms.parse().ok())
                .map_or(DEFAULT_DELAY, Duration::from_millis),
            requested: false,
            captured: Arc::default(),
            quitting_since: None,
        })
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        if self.requested {
            if self.captured.load(Ordering::Relaxed) {
                let since = *self.quitting_since.get_or_insert_with(Instant::now);
                if since.elapsed() > QUIT_TIMEOUT {
                    std::process::exit(0);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            return;
        }
        if self.started.elapsed() < self.delay {
            ctx.request_repaint();
            return;
        }
        self.requested = true;
        let line = format!(
            "Filepad screenshot fullscreen: {}\nFilepad screenshot maximized: {}\nFilepad screenshot pixels per point: {:.3}\n",
            ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)),
            ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
            ctx.pixels_per_point()
        );
        let _ = io::stderr().write_all(line.as_bytes());
        let (path, captured, close_ctx) = (self.path.clone(), self.captured.clone(), ctx.clone());
        ctx.request_screenshot(move |image| {
            if let Err(err) = write_ppm(&path, &image) {
                eprintln!("screenshot failed: {err}");
            }
            captured.store(true, Ordering::Relaxed);
            close_ctx.request_repaint();
        });
        ctx.request_repaint();
    }
}

fn write_ppm(path: &PathBuf, image: &egui::ColorImage) -> io::Result<()> {
    let [w, h] = image.size;
    let mut out = io::BufWriter::new(fs::File::create(path)?);
    write!(out, "P6\n{w} {h}\n255\n")?;
    for pixel in &image.pixels {
        out.write_all(&[pixel.r(), pixel.g(), pixel.b()])?;
    }
    out.flush()
}
