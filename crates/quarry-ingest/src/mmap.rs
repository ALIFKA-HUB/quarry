use std::fs::File;
use std::path::Path;

use memmap2::Mmap;
use quarry_core::bytes::ByteSource;

use crate::error::Result;

pub struct MmapSource {
    mmap: Mmap,
}

impl MmapSource {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        // SAFETY: Quarry `.qseg` files are immutable once renamed from `.qtmp`.
        let mmap = unsafe { Mmap::map(&file)? };
        Ok(Self { mmap })
    }
}

impl ByteSource for MmapSource {
    fn as_slice(&self) -> &[u8] {
        &self.mmap
    }
}
