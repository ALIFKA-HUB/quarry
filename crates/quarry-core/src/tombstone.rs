use crate::error::{QuarryError, Result};

const DEL_MAGIC: &[u8; 4] = b"QDEL";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TombstoneBitmap {
    bits: Vec<u64>,
    deleted_count: u32,
}

impl TombstoneBitmap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mark_deleted(&mut self, doc_id: u32) {
        let word_idx = (doc_id as usize) / 64;
        let bit_idx = (doc_id as usize) % 64;
        if self.bits.len() <= word_idx {
            self.bits.resize(word_idx + 1, 0);
        }
        let mask = 1_u64 << bit_idx;
        if (self.bits[word_idx] & mask) == 0 {
            self.bits[word_idx] |= mask;
            self.deleted_count = self.deleted_count.saturating_add(1);
        }
    }

    pub fn is_deleted(&self, doc_id: u32) -> bool {
        let word_idx = (doc_id as usize) / 64;
        let bit_idx = (doc_id as usize) % 64;
        self.bits
            .get(word_idx)
            .is_some_and(|w| (w & (1_u64 << bit_idx)) != 0)
    }

    pub fn deleted_count(&self) -> u32 {
        self.deleted_count
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + self.bits.len() * 8);
        out.extend_from_slice(DEL_MAGIC);
        out.extend_from_slice(&(self.bits.len() as u32).to_le_bytes());
        for &word in &self.bits {
            out.extend_from_slice(&word.to_le_bytes());
        }
        let crc = crc32fast::hash(&out);
        out.extend_from_slice(&crc.to_le_bytes());
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 12 || &bytes[0..4] != DEL_MAGIC {
            return Err(QuarryError::InvalidFormat("invalid .del header"));
        }
        let payload_end = bytes.len() - 4;
        let expected = u32::from_le_bytes([
            bytes[payload_end],
            bytes[payload_end + 1],
            bytes[payload_end + 2],
            bytes[payload_end + 3],
        ]);
        let actual = crc32fast::hash(&bytes[..payload_end]);
        if expected != actual {
            return Err(QuarryError::ChecksumMismatch { expected, actual });
        }

        let word_count = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
        let expected_end = word_count
            .checked_mul(8)
            .and_then(|n| n.checked_add(8))
            .ok_or(QuarryError::InvalidFormat("mismatched .del word length"))?;
        if expected_end != payload_end {
            return Err(QuarryError::InvalidFormat("mismatched .del word length"));
        }
        let mut bits = Vec::with_capacity(word_count);
        let mut deleted_count = 0_u32;
        for i in 0..word_count {
            let off = 8 + i * 8;
            let mut arr = [0_u8; 8];
            arr.copy_from_slice(&bytes[off..off + 8]);
            let word = u64::from_le_bytes(arr);
            deleted_count = deleted_count.saturating_add(word.count_ones());
            bits.push(word);
        }
        Ok(Self {
            bits,
            deleted_count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tombstone_roundtrip_and_corruption_detection() {
        let mut bm = TombstoneBitmap::new();
        bm.mark_deleted(0);
        bm.mark_deleted(65);
        bm.mark_deleted(65);
        assert_eq!(bm.deleted_count(), 2);
        assert!(bm.is_deleted(65));
        assert!(!bm.is_deleted(64));

        let mut raw = bm.to_bytes();
        let restored = TombstoneBitmap::from_bytes(&raw).expect("valid .del");
        assert_eq!(restored, bm);

        raw[5] ^= 0xFF;
        assert!(matches!(
            TombstoneBitmap::from_bytes(&raw),
            Err(QuarryError::ChecksumMismatch { .. })
        ));
    }

    #[test]
    fn empty_and_truncated_del_handled_safely() {
        let empty = TombstoneBitmap::new();
        let bytes = empty.to_bytes();
        assert_eq!(TombstoneBitmap::from_bytes(&bytes), Ok(empty));

        assert!(matches!(
            TombstoneBitmap::from_bytes(&bytes[..bytes.len() - 1]),
            Err(QuarryError::InvalidFormat(_))
        ));
        assert!(matches!(
            TombstoneBitmap::from_bytes(b"NOPE00000000"),
            Err(QuarryError::InvalidFormat(_))
        ));
    }
}
