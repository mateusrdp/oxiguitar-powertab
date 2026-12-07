// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors
// Ported in part from Power Tab Editor 2 (github.com/powertab/powertabeditor),
// Copyright (C) Cameron White and the Power Tab Editor contributors,
// GPL-3.0-or-later.

//! Reading a Power Tab file's bytes: little-endian numbers, and the pieces
//! of Microsoft's MFC archives Power Tab Editor 1.7 saved with (object
//! counts, class tags, strings), as Power Tab Editor 2's
//! `PowerTabInputStream` reads them.
//!
//! Every read is checked: a file that ends early or claims more than it
//! holds gives an error naming the offset, never a panic, and nothing is
//! allocated for a count the remaining bytes can't hold.

/// A read that failed: what was being read, and where.
pub(crate) type Result<T> = std::result::Result<T, String>;

/// The bytes of a file and the place reading has reached.
pub(crate) struct Stream<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Stream<'a> {
    /// A stream at the start of `data`.
    pub(crate) fn new(data: &'a [u8]) -> Stream<'a> {
        Stream { data, at: 0 }
    }

    /// The next `n` bytes.
    pub(crate) fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&end| end <= self.data.len())
            .ok_or_else(|| {
                format!(
                    "the file ends at byte {} where {} more were expected",
                    self.data.len(),
                    n
                )
            })?;
        let out = &self.data[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = [0; N];
        out.copy_from_slice(self.bytes(N)?);
        Ok(out)
    }

    pub(crate) fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    pub(crate) fn i8(&mut self) -> Result<i8> {
        Ok(i8::from_le_bytes(self.array()?))
    }

    pub(crate) fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub(crate) fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub(crate) fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    /// An MFC string: its length in a byte, or 0xff and a 16-bit length, or
    /// 0xffff and a 32-bit one; then the text, in the Windows code page
    /// Power Tab Editor 1.7 ran with (Windows-1252, ISO 8859-1's superset).
    pub(crate) fn string(&mut self) -> Result<String> {
        let mut len = u32::from(self.u8()?);
        if len == 0xff {
            len = u32::from(self.u16()?);
            if len == 0xffff {
                len = self.u32()?;
            }
        }
        let bytes = self.bytes(usize::try_from(len).map_err(|e| e.to_string())?)?;
        let (text, _) = encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes);
        Ok(text.into_owned())
    }

    /// A count of objects: 16 bits, or 0xffff and 32 bits.
    pub(crate) fn count(&mut self) -> Result<u32> {
        let count = self.u16()?;
        if count != 0xffff {
            return Ok(u32::from(count));
        }
        self.u32()
    }

    /// The tag MFC writes before each object of a list: a new class (its
    /// schema and name, skipped), or a reference to one seen before.
    fn class_tag(&mut self) -> Result<()> {
        const NEW_CLASS: u16 = 0xffff;
        const CLASS: u16 = 0x8000;
        const BIG_OBJECT: u16 = 0x7fff;
        const BIG_CLASS: u32 = 0x8000_0000;
        let word = self.u16()?;
        let tag = if word == BIG_OBJECT {
            self.u32()?
        } else {
            (u32::from(word & CLASS) << 16) | u32::from(word & !CLASS)
        };
        if tag & BIG_CLASS != 0 && word == NEW_CLASS {
            let _schema = self.u16()?;
            let len = self.u16()?;
            self.bytes(usize::from(len))?;
        }
        Ok(())
    }

    /// A list of objects, each read by `read` after its class tag. The count
    /// is checked against the bytes left (each object takes at least one),
    /// so a damaged count can't make room for millions.
    pub(crate) fn list<T>(
        &mut self,
        mut read: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let count = usize::try_from(self.count()?).map_err(|e| e.to_string())?;
        let left = self.data.len() - self.at;
        if count > left {
            return Err(format!(
                "a list at byte {} claims {count} items, more than the file holds",
                self.at
            ));
        }
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            self.class_tag()?;
            out.push(read(self)?);
        }
        Ok(out)
    }

    /// A short list of plain numbers: its length in a byte, then the items,
    /// each read by `read`.
    pub(crate) fn small_list<T>(
        &mut self,
        read: impl Fn(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let n = self.u8()?;
        (0..n).map(|_| read(self)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_little_endian() {
        let mut s = Stream::new(&[1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(s.u8(), Ok(1));
        assert_eq!(s.u16(), Ok(0x0302));
        assert_eq!(s.u32(), Ok(0x0706_0504));
        assert!(s.u8().is_err(), "the end");
    }

    #[test]
    fn strings_are_windows_1252() {
        // 0x93 and 0x94 are curly quotes in Windows-1252, 0xe9 is e acute.
        let mut s = Stream::new(&[4, 0x93, b'h', 0xe9, 0x94]);
        assert_eq!(s.string().as_deref(), Ok("\u{201c}h\u{e9}\u{201d}"));
        // A long string: 0xff, then 16 bits.
        let mut data = vec![0xff, 3, 0];
        data.extend_from_slice(b"abc");
        assert_eq!(Stream::new(&data).string().as_deref(), Ok("abc"));
        assert!(Stream::new(&[5, b'a']).string().is_err());
    }

    #[test]
    fn lists_skip_class_tags_and_refuse_impossible_counts() {
        // Two items: a new class "CA" (schema 1), then a reference to it.
        let data = [2, 0, 0xff, 0xff, 1, 0, 2, 0, b'C', b'A', 7, 0x01, 0x80, 8];
        let mut s = Stream::new(&data);
        assert_eq!(s.list(|s| s.u8()), Ok(vec![7, 8]));
        assert!(s.u8().is_err(), "all read");
        let mut s = Stream::new(&[0xff, 0xff, 0xff, 0xff, 0xff, 0x7f]);
        assert!(s.list(|s| s.u8()).is_err());
    }
}
