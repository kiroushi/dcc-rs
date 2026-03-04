use crate::DccError;

/// Variable-width code table used in DCC direction headers.
/// A 4-bit index into this table yields the actual bit width.
pub const CRAZY_BIT_TABLE: [u8; 16] = [0, 1, 2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 26, 28, 30, 32];

/// Reads individual bits from a byte slice.
///
/// Bits are read LSB-first within each byte. The reader tracks a bit-level
/// position and can be forked to create independent cursors over the same data.
#[derive(Clone)]
pub struct BitReader<'a> {
    data: &'a [u8],
    /// Current position in bits from the start of `data`.
    pos: usize,
    /// Total number of available bits.
    total_bits: usize,
}

#[allow(dead_code)]
impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            total_bits: data.len().saturating_mul(8),
        }
    }

    /// Create a reader starting at `byte_offset` bytes into the data.
    pub fn from_byte_offset(data: &'a [u8], byte_offset: usize) -> Result<Self, DccError> {
        let pos = byte_offset.checked_mul(8).ok_or(DccError::ArithmeticOverflow)?;
        let total_bits = data.len().saturating_mul(8);
        if pos > total_bits {
            return Err(DccError::BufferTooSmall {
                needed: byte_offset,
                available: data.len(),
            });
        }
        Ok(Self { data, pos, total_bits })
    }

    /// Current bit position from the start of the data.
    pub fn bit_position(&self) -> usize {
        self.pos
    }

    /// Number of bits read since `start`. Returns 0 if `start` is ahead of current position.
    pub fn bits_read_from(&self, start: usize) -> usize {
        self.pos.saturating_sub(start)
    }

    /// Fork: create a new reader at the current bit position.
    /// Then advance this reader by `advance_bits` so the next fork starts later.
    pub fn fork(&mut self, advance_bits: usize) -> Result<BitReader<'a>, DccError> {
        let forked = BitReader {
            data: self.data,
            pos: self.pos,
            total_bits: self.total_bits,
        };
        self.pos = self.pos.checked_add(advance_bits)
            .ok_or(DccError::ArithmeticOverflow)?;
        Ok(forked)
    }

    /// Advance the bit position by `n` bits.
    pub fn skip(&mut self, n: usize) -> Result<(), DccError> {
        self.pos = self.pos.checked_add(n)
            .ok_or(DccError::ArithmeticOverflow)?;
        Ok(())
    }

    /// Read a single bit, returning 0 or 1.
    pub fn read_bit(&mut self) -> Result<u8, DccError> {
        if self.pos >= self.total_bits {
            return Err(DccError::BitStreamExhausted);
        }
        let byte_idx = self.pos / 8;
        let bit_idx = self.pos % 8;
        self.pos += 1;
        Ok((self.data[byte_idx] >> bit_idx) & 1)
    }

    /// Read `n` bits as an unsigned value (up to 32 bits). LSB-first ordering.
    pub fn read_unsigned(&mut self, n: u8) -> Result<u32, DccError> {
        if n == 0 {
            return Ok(0);
        }
        let mut result: u32 = 0;
        for i in 0..n {
            result |= (self.read_bit()? as u32) << i;
        }
        Ok(result)
    }

    /// Read `n` bits as a signed value. If the MSB of the n-bit value is set,
    /// sign-extend to fill all higher bits with 1.
    pub fn read_signed(&mut self, n: u8) -> Result<i32, DccError> {
        if n == 0 {
            return Ok(0);
        }
        let raw = self.read_unsigned(n)?;
        // Check if MSB is set
        if n < 32 && (raw & (1 << (n - 1))) != 0 {
            // Sign extend: set all bits above n to 1
            Ok(raw as i32 | (!0i32 << n))
        } else {
            Ok(raw as i32)
        }
    }

    /// Read 1 bit as a boolean.
    pub fn read_bool(&mut self) -> Result<bool, DccError> {
        Ok(self.read_bit()? != 0)
    }

    /// Align to the next byte boundary. If already aligned, does nothing.
    pub fn align_to_byte(&mut self) {
        let rem = self.pos % 8;
        if rem != 0 {
            self.pos += 8 - rem;
        }
    }
}

/// Writes individual bits to a growable byte buffer.
///
/// Bits are written LSB-first within each byte, matching the BitReader's
/// reading order.
pub struct BitWriter {
    data: Vec<u8>,
    /// Current bit position.
    pos: usize,
}

#[allow(dead_code)]
impl BitWriter {
    pub fn new() -> Self {
        Self {
            data: Vec::new(),
            pos: 0,
        }
    }

    /// Current bit position (= total number of bits written).
    pub fn bit_position(&self) -> usize {
        self.pos
    }

    /// Ensure capacity for at least one more bit.
    fn ensure_capacity(&mut self) {
        let byte_idx = self.pos / 8;
        if byte_idx >= self.data.len() {
            self.data.push(0);
        }
    }

    /// Write a single bit (0 or 1).
    pub fn write_bit(&mut self, bit: u8) {
        self.ensure_capacity();
        let byte_idx = self.pos / 8;
        let bit_idx = self.pos % 8;
        if bit != 0 {
            self.data[byte_idx] |= 1 << bit_idx;
        }
        self.pos += 1;
    }

    /// Write `n` bits from an unsigned value. LSB-first ordering.
    pub fn write_unsigned(&mut self, value: u32, n: u8) {
        for i in 0..n {
            self.write_bit(((value >> i) & 1) as u8);
        }
    }

    /// Write `n` bits from a signed value (same bit pattern as unsigned).
    pub fn write_signed(&mut self, value: i32, n: u8) {
        self.write_unsigned(value as u32, n);
    }

    /// Write a single boolean as 1 bit.
    pub fn write_bool(&mut self, value: bool) {
        self.write_bit(value as u8);
    }

    /// Pad to the next byte boundary with zero bits.
    pub fn align_to_byte(&mut self) {
        let rem = self.pos % 8;
        if rem != 0 {
            for _ in 0..(8 - rem) {
                self.write_bit(0);
            }
        }
    }

    /// Consume the writer, returning the byte buffer.
    /// The final byte is padded with zeros if not byte-aligned.
    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    /// Append `n_bits` from a byte slice into this writer.
    pub fn append_bits(&mut self, src: &[u8], n_bits: usize) {
        // Optimize: copy full bytes when aligned
        let start_bit = self.pos % 8;
        if start_bit == 0 && n_bits >= 8 {
            let full_bytes = n_bits / 8;
            self.data.reserve(full_bytes + 1);
            for &byte in &src[..full_bytes] {
                self.ensure_capacity();
                self.data[self.pos / 8] = byte;
                self.pos += 8;
            }
            for i in (full_bytes * 8)..n_bits {
                self.write_bit((src[i / 8] >> (i % 8)) & 1);
            }
        } else {
            for i in 0..n_bits {
                self.write_bit((src[i / 8] >> (i % 8)) & 1);
            }
        }
    }

    /// Total bits written.
    pub fn len(&self) -> usize {
        self.pos
    }

    /// True if no bits have been written.
    pub fn is_empty(&self) -> bool {
        self.pos == 0
    }
}

impl Default for BitWriter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_unsigned() {
        let mut w = BitWriter::new();
        w.write_unsigned(0, 1);
        w.write_unsigned(1, 1);
        w.write_unsigned(5, 3);
        w.write_unsigned(255, 8);
        w.write_unsigned(0xDEAD, 16);
        let bytes = w.into_bytes();

        let mut r = BitReader::new(&bytes);
        assert_eq!(r.read_unsigned(1).unwrap(), 0);
        assert_eq!(r.read_unsigned(1).unwrap(), 1);
        assert_eq!(r.read_unsigned(3).unwrap(), 5);
        assert_eq!(r.read_unsigned(8).unwrap(), 255);
        assert_eq!(r.read_unsigned(16).unwrap(), 0xDEAD);
    }

    #[test]
    fn roundtrip_signed() {
        let mut w = BitWriter::new();
        w.write_signed(0, 4);
        w.write_signed(7, 4);
        w.write_signed(-1, 4);
        w.write_signed(-8, 4);
        w.write_signed(3, 8);
        w.write_signed(-100, 8);
        let bytes = w.into_bytes();

        let mut r = BitReader::new(&bytes);
        assert_eq!(r.read_signed(4).unwrap(), 0);
        assert_eq!(r.read_signed(4).unwrap(), 7);
        assert_eq!(r.read_signed(4).unwrap(), -1);
        assert_eq!(r.read_signed(4).unwrap(), -8);
        assert_eq!(r.read_signed(8).unwrap(), 3);
        assert_eq!(r.read_signed(8).unwrap(), -100);
    }

    #[test]
    fn fork_and_independent_read() {
        let data = [0b10110100, 0b11001010];
        let mut main = BitReader::new(&data);

        // Read 4 bits from main
        let val = main.read_unsigned(4).unwrap();
        assert_eq!(val, 0b0100); // bits 0-3 of first byte LSB-first

        // Fork at bit 4, advance main by 4
        let mut forked = main.fork(4).unwrap();
        // forked starts at bit 4
        let fval = forked.read_unsigned(4).unwrap();
        assert_eq!(fval, 0b1011); // bits 4-7 of first byte

        // main is now at bit 8
        let mval = main.read_unsigned(4).unwrap();
        assert_eq!(mval, 0b1010); // bits 0-3 of second byte
    }

    #[test]
    fn bool_roundtrip() {
        let mut w = BitWriter::new();
        w.write_bool(true);
        w.write_bool(false);
        w.write_bool(true);
        let bytes = w.into_bytes();

        let mut r = BitReader::new(&bytes);
        assert!(r.read_bool().unwrap());
        assert!(!r.read_bool().unwrap());
        assert!(r.read_bool().unwrap());
    }

    #[test]
    fn zero_bits() {
        let mut w = BitWriter::new();
        w.write_unsigned(999, 0);
        assert_eq!(w.len(), 0);

        let data = [0xFF];
        let mut r = BitReader::new(&data);
        assert_eq!(r.read_unsigned(0).unwrap(), 0);
        assert_eq!(r.read_signed(0).unwrap(), 0);
    }

    #[test]
    fn align_to_byte() {
        let mut w = BitWriter::new();
        w.write_unsigned(0b101, 3);
        w.align_to_byte();
        assert_eq!(w.len(), 8);
        w.write_unsigned(0xFF, 8);
        let bytes = w.into_bytes();
        assert_eq!(bytes.len(), 2);
        assert_eq!(bytes[0], 0b00000_101);
        assert_eq!(bytes[1], 0xFF);
    }

    #[test]
    fn crazy_bit_table_values() {
        assert_eq!(CRAZY_BIT_TABLE[0], 0);
        assert_eq!(CRAZY_BIT_TABLE[1], 1);
        assert_eq!(CRAZY_BIT_TABLE[2], 2);
        assert_eq!(CRAZY_BIT_TABLE[3], 4);
        assert_eq!(CRAZY_BIT_TABLE[15], 32);
    }

    #[test]
    fn full_32bit_roundtrip() {
        let mut w = BitWriter::new();
        w.write_unsigned(0xFFFFFFFF, 32);
        let bytes = w.into_bytes();

        let mut r = BitReader::new(&bytes);
        assert_eq!(r.read_unsigned(32).unwrap(), 0xFFFFFFFF);
    }

    #[test]
    fn signed_32bit() {
        // -1 in 32 bits = 0xFFFFFFFF
        let mut w = BitWriter::new();
        w.write_signed(-1, 32);
        let bytes = w.into_bytes();

        let mut r = BitReader::new(&bytes);
        assert_eq!(r.read_signed(32).unwrap(), -1);
    }

    #[test]
    fn read_past_end_returns_error() {
        let data = [0xFF];
        let mut r = BitReader::new(&data);
        for _ in 0..8 {
            r.read_bit().unwrap();
        }
        assert!(r.read_bit().is_err());
    }

    #[test]
    fn from_byte_offset_validates() {
        let data = [0u8; 4];
        assert!(BitReader::from_byte_offset(&data, 4).is_ok());
        assert!(BitReader::from_byte_offset(&data, 5).is_err());
    }

    #[test]
    fn bits_read_from_saturates() {
        let data = [0u8; 4];
        let r = BitReader::new(&data);
        // start ahead of pos should return 0, not underflow
        assert_eq!(r.bits_read_from(100), 0);
    }

    #[test]
    fn append_bits_roundtrip() {
        let mut w1 = BitWriter::new();
        w1.write_unsigned(0b1010, 4);
        w1.write_unsigned(0b1100, 4);
        let b1 = w1.into_bytes();

        let mut w2 = BitWriter::new();
        w2.write_unsigned(0b11, 2);
        w2.append_bits(&b1, 8);
        let bytes = w2.into_bytes();

        let mut r = BitReader::new(&bytes);
        assert_eq!(r.read_unsigned(2).unwrap(), 0b11);
        assert_eq!(r.read_unsigned(4).unwrap(), 0b1010);
        assert_eq!(r.read_unsigned(4).unwrap(), 0b1100);
    }
}
