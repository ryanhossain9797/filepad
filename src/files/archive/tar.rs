use std::cell::Cell;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, UNIX_EPOCH};

use ruzstd::decoding::{FrameDecoder, StreamingDecoder};
use tar::{Archive, EntryType};

use super::{Error, Sink, enclosed};
use crate::platform::fs as native;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Compression {
    None,
    Gzip,
    Xz,
    Bzip2,
    Zstd,
    Lzip,
    Lzma,
}

impl Compression {
    pub(super) fn label(self) -> &'static str {
        match self {
            Compression::None => "tar",
            Compression::Gzip => "gzip",
            Compression::Xz => "xz",
            Compression::Bzip2 => "bzip2",
            Compression::Zstd => "zstd",
            Compression::Lzip => "lzip",
            Compression::Lzma => "LZMA",
        }
    }
}

fn counted(archive: &Path, sink: &mut Sink<'_>) -> io::Result<BufReader<Counted>> {
    let position = Rc::new(Cell::new(0));
    sink.measure_input(Rc::clone(&position));
    Ok(BufReader::new(Counted {
        inner: File::open(archive)?,
        position,
    }))
}

fn decompress(file: BufReader<Counted>, compression: Compression) -> io::Result<Box<dyn Read>> {
    Ok(match compression {
        Compression::None => Box::new(file),
        Compression::Gzip => Box::new(flate2::bufread::MultiGzDecoder::new(file)),
        Compression::Xz => Box::new(lzma_rust2::XzReader::new(file, true)),
        Compression::Bzip2 => Box::new(bzip2::bufread::MultiBzDecoder::new(file)),
        Compression::Zstd => Box::new(Zstd {
            source: Some(file),
            frame: None,
        }),
        Compression::Lzip => Box::new(lzma_rust2::LzipReader::new(file)),
        Compression::Lzma => Box::new(lzma_rust2::LzmaReader::new_mem_limit(file, u32::MAX, None)?),
    })
}

pub(super) fn extract_one(
    archive: &Path,
    compression: Compression,
    name: &Path,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let meta = fs::metadata(archive)?;
    let unreadable = |err: io::Error| Error::Unreadable(compression.label(), err.to_string());
    let mut stream = decompress(counted(archive, sink)?, compression).map_err(unreadable)?;
    sink.file(name, &mut stream, native::mode(&meta), meta.modified().ok())
        .map_err(|err| match err.kind() {
            io::ErrorKind::InvalidData
            | io::ErrorKind::InvalidInput
            | io::ErrorKind::UnexpectedEof => unreadable(err),
            _ => err.into(),
        })?;
    sink.check()?;
    Ok(())
}

pub(super) fn extract(
    archive: &Path,
    compression: Compression,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let unreadable = |err: io::Error| Error::Unreadable("tar", err.to_string());
    let stream = decompress(counted(archive, sink)?, compression).map_err(unreadable)?;
    let mut tar = Archive::new(stream);
    for entry in tar.entries().map_err(unreadable)? {
        sink.check()?;
        let mut entry = entry.map_err(unreadable)?;
        let Some(relative) = entry.path().ok().as_deref().and_then(enclosed) else {
            continue;
        };
        let header = entry.header();
        match header.entry_type() {
            EntryType::Directory => sink.folder(&relative)?,
            EntryType::Regular | EntryType::Continuous | EntryType::GNUSparse => {
                let mode = header.mode().ok();
                let modified = header
                    .mtime()
                    .ok()
                    .map(|secs| UNIX_EPOCH + Duration::from_secs(secs));
                sink.file(&relative, &mut entry, mode, modified)?;
            }
            EntryType::Symlink | EntryType::Link => sink.skip_link(),
            EntryType::Char | EntryType::Block | EntryType::Fifo => sink.skip_special(),
            _ => {}
        }
    }
    let _ = io::copy(&mut tar.into_inner(), &mut io::sink());
    sink.check()?;
    Ok(())
}

struct Counted {
    inner: File,
    position: Rc<Cell<u64>>,
}

impl Read for Counted {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.position.set(self.position.get() + n as u64);
        Ok(n)
    }
}

const SKIPPABLE: std::ops::RangeInclusive<u32> = 0x184D_2A50..=0x184D_2A5F;

type Frame<R> = StreamingDecoder<io::Chain<io::Cursor<[u8; 4]>, R>, FrameDecoder>;

struct Zstd<R: BufRead> {
    source: Option<R>,
    frame: Option<Frame<R>>,
}

impl<R: BufRead> Read for Zstd<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if let Some(frame) = &mut self.frame {
                let n = frame.read(buf)?;
                if n > 0 || buf.is_empty() {
                    return Ok(n);
                }
                self.source = self
                    .frame
                    .take()
                    .map(|frame| frame.into_inner().into_inner().1);
            }
            let Some(mut source) = self.source.take() else {
                return Ok(0);
            };
            if source.fill_buf()?.is_empty() {
                return Ok(0);
            }
            let mut magic = [0; 4];
            source.read_exact(&mut magic)?;
            if SKIPPABLE.contains(&u32::from_le_bytes(magic)) {
                let mut length = [0; 4];
                source.read_exact(&mut length)?;
                let length = u64::from(u32::from_le_bytes(length));
                if io::copy(&mut (&mut source).take(length), &mut io::sink())? < length {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                self.source = Some(source);
                continue;
            }
            let frame = StreamingDecoder::new(io::Cursor::new(magic).chain(source))
                .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))?;
            self.frame = Some(frame);
        }
    }
}
