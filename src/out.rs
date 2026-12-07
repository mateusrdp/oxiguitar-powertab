// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors
// Ported in part from Power Tab Editor 2 (github.com/powertab/powertabeditor),
// Copyright (C) Cameron White and the Power Tab Editor contributors,
// GPL-3.0-or-later.

//! Writing a Power Tab file's bytes, as Power Tab Editor 2's
//! `PowerTabOutputStream` does: little-endian numbers, and MFC's object
//! lists, class tags and strings, with MFC's numbering of classes and
//! objects so that Power Tab Editor 1.7 itself (an MFC program) reads them.
//!
//! MFC numbers every class and every object of a list in the order they are
//! written, from 1, in one count for the whole file. A class's first object
//! is written after a "new class" tag with the class's schema and name; the
//! later ones after a tag naming the class's number.

use std::collections::HashMap;

/// A tag that announces a class not seen before.
const NEW_CLASS: u16 = 0xffff;
/// Marks a tag that refers to a class seen before.
const CLASS: u16 = 0x8000;
/// A tag too big for 16 bits follows in 32.
const BIG_OBJECT: u16 = 0x7fff;
/// Marks a 32-bit class tag.
const BIG_CLASS: u32 = 0x8000_0000;

/// A file being written.
#[derive(Default)]
pub(crate) struct Out {
    bytes: Vec<u8>,
    /// Each class written so far, by name, with its number.
    classes: HashMap<&'static str, u32>,
    /// The next number MFC gives a class or an object (0 is the null
    /// object's).
    count: u32,
}

impl Out {
    /// An empty file.
    pub(crate) fn new() -> Out {
        Out {
            count: 1,
            ..Out::default()
        }
    }

    /// The bytes written.
    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub(crate) fn bytes(&mut self, data: &[u8]) {
        self.bytes.extend_from_slice(data);
    }

    pub(crate) fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    pub(crate) fn i8(&mut self, v: i8) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn u16(&mut self, v: u16) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn i32(&mut self, v: i32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    /// An MFC string in Windows-1252; a character the code page lacks is
    /// written as "?" (the caller names the loss: [`encodes`]).
    pub(crate) fn string(&mut self, text: &str) {
        let bytes = windows_1252(text);
        let len = bytes.len();
        if len < 0xff {
            self.u8(len as u8);
        } else if len < 0xffff {
            self.u8(0xff);
            self.u16(len as u16);
        } else {
            self.u8(0xff);
            self.u16(0xffff);
            self.u32(u32::try_from(len).unwrap_or(u32::MAX));
        }
        self.bytes(&bytes);
    }

    /// A count of objects: 16 bits, or 0xffff and 32 bits.
    fn count(&mut self, n: usize) {
        let n = u32::try_from(n).unwrap_or(u32::MAX);
        if n < 0xffff {
            self.u16(n as u16);
        } else {
            self.u16(0xffff);
            self.u32(n);
        }
    }

    /// The tag before an object of class `name` (schema 1), and the
    /// object's own number.
    fn class_tag(&mut self, name: &'static str) {
        match self.classes.get(name) {
            Some(&index) if index < u32::from(BIG_OBJECT) => {
                self.u16(CLASS | index as u16);
            }
            Some(&index) => {
                self.u16(BIG_OBJECT);
                self.u32(BIG_CLASS | index);
            }
            None => {
                self.u16(NEW_CLASS);
                self.u16(1);
                self.u16(name.len() as u16);
                self.bytes(name.as_bytes());
                self.classes.insert(name, self.count);
                self.count += 1;
            }
        }
        // The object's own number.
        self.count += 1;
    }

    /// A list of objects of class `name`, each written by `write`.
    pub(crate) fn list<T>(
        &mut self,
        name: &'static str,
        items: &[T],
        mut write: impl FnMut(&mut Self, &T),
    ) {
        self.count(items.len());
        for item in items {
            self.class_tag(name);
            write(self, item);
        }
    }

    /// A short list of plain numbers: its length in a byte, then the items.
    pub(crate) fn small_list<T: Copy>(&mut self, items: &[T], write: impl Fn(&mut Self, T)) {
        let items = &items[..items.len().min(255)];
        self.u8(items.len() as u8);
        for &item in items {
            write(self, item);
        }
    }
}

/// `text` in Windows-1252, "?" for what it can't hold.
fn windows_1252(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut buf = [0u8; 4];
    for c in text.chars() {
        let s: &str = c.encode_utf8(&mut buf);
        let (bytes, _, unmappable) = encoding_rs::WINDOWS_1252.encode(s);
        if unmappable {
            out.push(b'?');
        } else {
            out.extend_from_slice(&bytes);
        }
    }
    out
}

/// Whether Windows-1252 holds every character of `text`.
pub(crate) fn encodes(text: &str) -> bool {
    !encoding_rs::WINDOWS_1252.encode(text).2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::Stream;

    #[test]
    fn what_is_written_reads_back() {
        let mut out = Out::new();
        out.string("caf\u{e9} \u{201c}x\u{201d}");
        out.list("CItem", &[7u8, 8, 9], |o, &v| o.u8(v));
        out.small_list(&[1u16, 2], |o, v| o.u16(v));
        let bytes = out.into_bytes();
        let mut s = Stream::new(&bytes);
        assert_eq!(s.string().as_deref(), Ok("caf\u{e9} \u{201c}x\u{201d}"));
        assert_eq!(s.list(|s| s.u8()), Ok(vec![7, 8, 9]));
        assert_eq!(s.small_list(Stream::u16), Ok(vec![1, 2]));
    }

    #[test]
    fn mfc_numbers_classes_and_objects_in_one_count() {
        let mut out = Out::new();
        out.list("CA", &[1u8, 2], |o, &v| o.u8(v));
        out.list("CB", &[3u8], |o, &v| o.u8(v));
        out.list("CA", &[4u8], |o, &v| o.u8(v));
        let b = out.into_bytes();
        // CA is number 1, its objects 2 and 3; CB is 4 (object 5); the last
        // CA object refers to class 1.
        assert_eq!(&b[..10], &[2, 0, 0xff, 0xff, 1, 0, 2, 0, b'C', b'A']);
        assert_eq!(&b[11..14], &[0x01, 0x80, 2]);
        assert_eq!(&b[14..16], &[1, 0]);
        assert_eq!(&b[16..18], &[0xff, 0xff]);
        let tail = &b[b.len() - 5..];
        assert_eq!(tail, &[1, 0, 0x01, 0x80, 4]);
    }

    #[test]
    fn characters_the_code_page_lacks() {
        assert!(encodes("Caf\u{e9}"));
        assert!(!encodes("\u{65e5}\u{672c}"));
        assert_eq!(windows_1252("a\u{65e5}b"), b"a?b");
    }
}
