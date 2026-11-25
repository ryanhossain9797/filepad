use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::rc::Rc;

use ruzstd::decoding::{FrameDecoder, StreamingDecoder};

use super::Error;

const LZMA_MEMORY_LIMIT_KB: u32 = 1600 << 10;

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
            Compression::None => "uncompressed",
            Compression::Gzip => "gzip",
            Compression::Xz => "xz",
            Compression::Bzip2 => "bzip2",
            Compression::Zstd => "zstd",
            Compression::Lzip => "lzip",
            Compression::Lzma => "LZMA",
        }
    }

    pub(super) fn open(self, path: &Path, position: Rc<Cell<u64>>) -> io::Result<Box<dyn Read>> {
        let file = BufReader::new(Counted {
            inner: File::open(path)?,
            position,
        });
        Ok(match self {
            Compression::None => Box::new(file),
            Compression::Gzip => Box::new(flate2::bufread::MultiGzDecoder::new(file)),
            Compression::Xz => Box::new(lzma_rust2::XzReader::new(file, true)),
            Compression::Bzip2 => Box::new(bzip2::bufread::MultiBzDecoder::new(file)),
            Compression::Zstd => Box::new(Zstd {
                source: Some(file),
                frame: None,
            }),
            Compression::Lzip => Box::new(lzma_rust2::LzipReader::new(file)),
            Compression::Lzma => Box::new(
                lzma_rust2::LzmaReader::new_mem_limit(file, LZMA_MEMORY_LIMIT_KB, None)
                    .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?,
            ),
        })
    }
}

pub(super) fn garbled(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::InvalidData | io::ErrorKind::InvalidInput | io::ErrorKind::UnexpectedEof
    )
}

pub(super) fn blame(label: &'static str) -> impl Fn(io::Error) -> Error {
    move |err| {
        if garbled(&err) {
            Error::Unreadable(label, err.to_string())
        } else {
            err.into()
        }
    }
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
