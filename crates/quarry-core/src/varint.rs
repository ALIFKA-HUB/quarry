use crate::error::{QuarryError, Result};

pub fn encode_varint_u32(mut value: u32, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push(((value as u8) & 0x7F) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

pub fn decode_varint_u32(bytes: &[u8], cursor: &mut usize) -> Result<u32> {
    let mut result: u32 = 0;
    let mut shift: u32 = 0;

    for _ in 0..5 {
        let Some(&byte) = bytes.get(*cursor) else {
            return Err(QuarryError::CorruptSegment("truncated varint"));
        };
        *cursor += 1;

        let low = (byte & 0x7F) as u32;
        if shift == 28 && (byte & 0xF0) != 0 {
            return Err(QuarryError::CorruptSegment("varint u32 overflow"));
        }
        result |= low << shift;
        if (byte & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
    }

    Err(QuarryError::CorruptSegment("varint exceeded 5 bytes"))
}

pub fn encode_deltas(values: &[u32], out: &mut Vec<u8>) {
    let mut prev = 0_u32;
    for &val in values {
        let delta = val.saturating_sub(prev);
        encode_varint_u32(delta, out);
        prev = val;
    }
}

pub fn decode_deltas(bytes: &[u8], cursor: &mut usize, count: usize) -> Result<Vec<u32>> {
    let mut out = Vec::with_capacity(count.min(4096));
    let mut prev = 0_u32;
    for _ in 0..count {
        let delta = decode_varint_u32(bytes, cursor)?;
        let val = prev
            .checked_add(delta)
            .ok_or(QuarryError::CorruptSegment("delta u32 overflow"))?;
        out.push(val);
        prev = val;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::QuarryError;

    #[test]
    fn roundtrip_boundary_varints() {
        let samples = [0, 1, 127, 128, 255, 16_383, 16_384, 1_000_000, u32::MAX];
        let mut buf = Vec::new();
        for &v in &samples {
            encode_varint_u32(v, &mut buf);
        }
        let mut cursor = 0;
        for &expected in &samples {
            let actual = decode_varint_u32(&buf, &mut cursor).expect("valid varint");
            assert_eq!(actual, expected);
        }
        assert_eq!(cursor, buf.len());
    }

    #[test]
    fn roundtrip_monotonic_deltas_with_zero_gaps() {
        let positions = [0, 0, 1, 2, 15, 120, 121, 9_500];
        let mut buf = Vec::new();
        encode_deltas(&positions, &mut buf);
        assert!(buf.len() < positions.len() * 4);

        let mut cursor = 0;
        let decoded = decode_deltas(&buf, &mut cursor, positions.len()).expect("valid deltas");
        assert_eq!(decoded, positions);
    }

    #[test]
    fn truncated_varint_returns_error() {
        let buf = [0x80_u8, 0x80_u8];
        let mut cursor = 0;
        assert_eq!(
            decode_varint_u32(&buf, &mut cursor),
            Err(QuarryError::CorruptSegment("truncated varint"))
        );
    }

    #[test]
    fn rejects_overflow_and_empty_deltas_safely() {
        // 5th byte with high bits > 0x0F overflows u32
        let overflow = [0x80_u8, 0x80, 0x80, 0x80, 0x10];
        let mut cursor = 0;
        assert_eq!(
            decode_varint_u32(&overflow, &mut cursor),
            Err(QuarryError::CorruptSegment("varint u32 overflow"))
        );

        // 5 continuation bytes
        let too_long = [0x80_u8, 0x80, 0x80, 0x80, 0x80, 0x01];
        cursor = 0;
        assert_eq!(
            decode_varint_u32(&too_long, &mut cursor),
            Err(QuarryError::CorruptSegment("varint u32 overflow"))
        );

        // Delta overflow
        let mut delta_buf = Vec::new();
        encode_varint_u32(u32::MAX, &mut delta_buf);
        encode_varint_u32(1, &mut delta_buf);
        cursor = 0;
        assert_eq!(
            decode_deltas(&delta_buf, &mut cursor, 2),
            Err(QuarryError::CorruptSegment("delta u32 overflow"))
        );

        // Empty delta slice
        let empty = Vec::new();
        cursor = 0;
        assert_eq!(decode_deltas(&empty, &mut cursor, 0), Ok(Vec::new()));
    }
}
