//! NBT files as Java writes them (`NbtIo.writeCompressed` / `readCompressed`): a gzip stream
//! holding one named root compound in binary NBT. Schematics (`.nbt`), ponder scenes and
//! `saved::Saved` data use it, so files written by Java Create load unchanged.
//!
//! `mod_api` gives only the network form of NBT (an unnamed root), so the named form is here:
//! big-endian numbers, strings in Java's modified UTF-8, lists with one element type.

use mod_api::{Compound, Tag};

/// `mod_api`'s compound key (Java's UTF-16 string), named through the map type.
trait KeyOf {
    type Key;
}
impl<K, V> KeyOf for std::collections::BTreeMap<K, V> {
    type Key = K;
}
type JavaString = <Compound as KeyOf>::Key;

/// Nesting deeper than Java's `NbtAccounter` allows (512) is refused.
const MAX_DEPTH: usize = 512;

/// Why a file could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Not a gzip stream, or a broken one.
    Gzip(&'static str),
    /// The inflated bytes are not one named compound.
    Nbt(&'static str),
}

/// Reads a gzip-compressed NBT file: its root compound (the root's name is dropped, as
/// `NbtIo.readCompressed` drops it).
pub fn read_compressed(bytes: &[u8]) -> Result<Compound, Error> {
    read(&gunzip(bytes)?)
}

/// Writes `root` as a gzip-compressed NBT file with an empty root name (`NbtIo.writeCompressed`).
pub fn write_compressed(root: &Compound) -> Vec<u8> {
    gzip(&write(root))
}

/// Reads uncompressed binary NBT: one named root compound.
pub fn read(bytes: &[u8]) -> Result<Compound, Error> {
    let mut r = Reader { bytes, at: 0 };
    let id = r.u8()?;
    if id != 10 {
        return Err(Error::Nbt("the root is not a compound"));
    }
    let _name = r.string()?;
    match r.payload(10, 0)? {
        Tag::Compound(c) => Ok(c),
        _ => Err(Error::Nbt("the root is not a compound")),
    }
}

/// Writes uncompressed binary NBT: `root` as a compound named "".
pub fn write(root: &Compound) -> Vec<u8> {
    let mut out = vec![10];
    put_string(&mut out, &[]);
    put_payload(&mut out, &Tag::Compound(root.clone()));
    out
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], Error> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.bytes.len()).ok_or(Error::Nbt("cut short"))?;
        let s = &self.bytes[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, Error> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    fn i32(&mut self) -> Result<i32, Error> {
        let b = self.take(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i64(&mut self) -> Result<i64, Error> {
        let b = self.take(8)?;
        let mut a = [0; 8];
        a.copy_from_slice(b);
        Ok(i64::from_be_bytes(a))
    }
    fn len(&mut self) -> Result<usize, Error> {
        usize::try_from(self.i32()?).map_err(|_| Error::Nbt("negative length"))
    }
    /// A modified UTF-8 string, as UTF-16 units (`DataInput.readUTF`).
    fn string(&mut self) -> Result<JavaString, Error> {
        let n = usize::from(self.u16()?);
        let b = self.take(n)?;
        let mut units = Vec::with_capacity(n);
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            let unit = if c & 0x80 == 0 {
                i += 1;
                u16::from(c)
            } else if c & 0xE0 == 0xC0 {
                let d = *b.get(i + 1).ok_or(Error::Nbt("bad string"))?;
                i += 2;
                (u16::from(c & 0x1F) << 6) | u16::from(d & 0x3F)
            } else if c & 0xF0 == 0xE0 {
                let d = *b.get(i + 1).ok_or(Error::Nbt("bad string"))?;
                let e = *b.get(i + 2).ok_or(Error::Nbt("bad string"))?;
                i += 3;
                (u16::from(c & 0x0F) << 12) | (u16::from(d & 0x3F) << 6) | u16::from(e & 0x3F)
            } else {
                return Err(Error::Nbt("bad string"));
            };
            units.push(unit);
        }
        Ok(JavaString { 0: units })
    }
    fn payload(&mut self, id: u8, depth: usize) -> Result<Tag, Error> {
        if depth > MAX_DEPTH {
            return Err(Error::Nbt("nested too deep"));
        }
        Ok(match id {
            1 => Tag::Byte(self.u8()? as i8),
            2 => Tag::Short(self.u16()? as i16),
            3 => Tag::Int(self.i32()?),
            4 => Tag::Long(self.i64()?),
            5 => Tag::Float(self.i32()? as u32),
            6 => Tag::Double(self.i64()? as u64),
            7 => {
                let n = self.len()?;
                Tag::ByteArray(self.take(n)?.to_vec())
            }
            8 => Tag::String(self.string()?),
            9 => {
                let element = self.u8()?;
                let n = self.len()?;
                if element == 0 && n > 0 {
                    return Err(Error::Nbt("a list of end tags"));
                }
                let mut list = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    list.push(self.payload(element, depth + 1)?);
                }
                Tag::List(list)
            }
            10 => {
                let mut c = Compound::new();
                loop {
                    let id = self.u8()?;
                    if id == 0 {
                        break;
                    }
                    let name = self.string()?;
                    let v = self.payload(id, depth + 1)?;
                    c.insert(name, v);
                }
                Tag::Compound(c)
            }
            11 => {
                let n = self.len()?;
                let mut v = Vec::with_capacity(n.min(65536));
                for _ in 0..n {
                    v.push(self.i32()?);
                }
                Tag::IntArray(v)
            }
            12 => {
                let n = self.len()?;
                let mut v = Vec::with_capacity(n.min(65536));
                for _ in 0..n {
                    v.push(self.i64()?);
                }
                Tag::LongArray(v)
            }
            _ => return Err(Error::Nbt("unknown tag type")),
        })
    }
}

/// `DataOutput.writeUTF`: modified UTF-8 (NUL as two bytes, surrogates one by one).
fn put_string(out: &mut Vec<u8>, units: &[u16]) {
    let mut b = Vec::with_capacity(units.len());
    for &u in units {
        match u {
            0x0001..=0x007F => b.push(u as u8),
            0x0000 | 0x0080..=0x07FF => {
                b.push(0xC0 | (u >> 6) as u8);
                b.push(0x80 | (u & 0x3F) as u8);
            }
            _ => {
                b.push(0xE0 | (u >> 12) as u8);
                b.push(0x80 | ((u >> 6) & 0x3F) as u8);
                b.push(0x80 | (u & 0x3F) as u8);
            }
        }
    }
    // Java refuses strings over 65535 bytes; the port cuts them rather than fail a save.
    b.truncate(usize::from(u16::MAX));
    out.extend_from_slice(&(b.len() as u16).to_be_bytes());
    out.extend_from_slice(&b);
}

fn put_payload(out: &mut Vec<u8>, tag: &Tag) {
    match tag {
        Tag::End => {}
        Tag::Byte(v) => out.push(*v as u8),
        Tag::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Double(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::ByteArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            out.extend_from_slice(v);
        }
        Tag::String(s) => put_string(out, &s.0),
        Tag::List(l) => {
            out.push(l.first().map_or(0, Tag::id));
            out.extend_from_slice(&(l.len() as i32).to_be_bytes());
            for t in l {
                put_payload(out, t);
            }
        }
        Tag::Compound(c) => {
            for (k, v) in c {
                out.push(v.id());
                put_string(out, &k.0);
                put_payload(out, v);
            }
            out.push(0);
        }
        Tag::IntArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
        Tag::LongArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
    }
}

/// CRC-32 (IEEE), as gzip's trailer has it.
fn crc32(bytes: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *e = c;
        }
        t
    });
    let mut c = !0u32;
    for &b in bytes {
        c = table[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

/// A gzip stream around `data` (RFC 1952; no name, OS unknown).
pub fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 0xFF];
    out.extend(miniz_oxide::deflate::compress_to_vec(data, 6));
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

/// The data in a gzip stream (its first member).
pub fn gunzip(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    if bytes.len() < 18 || bytes[0] != 0x1F || bytes[1] != 0x8B || bytes[2] != 8 {
        return Err(Error::Gzip("not a gzip stream"));
    }
    let flags = bytes[3];
    let mut at = 10;
    if flags & 4 != 0 {
        let n = usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
        at += 2 + n;
    }
    for bit in [8, 16] {
        if flags & bit != 0 {
            let end = bytes.get(at..).and_then(|b| b.iter().position(|c| *c == 0)).ok_or(Error::Gzip("bad header"))?;
            at += end + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    let body = bytes.get(at..bytes.len() - 8).ok_or(Error::Gzip("bad header"))?;
    let data = miniz_oxide::inflate::decompress_to_vec(body).map_err(|_| Error::Gzip("bad deflate data"))?;
    let tail = &bytes[bytes.len() - 8..];
    let crc = u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]);
    if crc != crc32(&data) {
        return Err(Error::Gzip("checksum mismatch"));
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    /// The bytes of a file Java writes with `NbtIo.write` for `{"": {a: 1b, s: "é"}}`.
    #[test]
    fn reads_java_bytes() {
        let bytes = [
            10, 0, 0, // root compound, name ""
            1, 0, 1, b'a', 1, // a: 1b
            8, 0, 1, b's', 0, 2, 0xC3, 0xA9, // s: "é"
            0,
        ];
        let c = read(&bytes).unwrap();
        assert_eq!(c.get(&"a".into()), Some(&Tag::Byte(1)));
        assert_eq!(c.get(&"s".into()), Some(&Tag::String("é".into())));
        assert_eq!(write(&c), bytes);
    }

    #[test]
    fn compressed_round_trip() {
        let mut c = Compound::new();
        c.insert("blocks".into(), Tag::List(vec![Tag::IntArray(vec![1, 2, 3]), Tag::IntArray(vec![-4])]));
        c.insert("nul".into(), Tag::String(JavaString { 0: vec![0, 0x7FF, 0xD83D, 0xDE00] }));
        let back = read_compressed(&write_compressed(&c)).unwrap();
        assert_eq!(back, c);
    }
}
