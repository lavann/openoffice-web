// ZIP package reader and writer for OpenDocument files.
use std::collections::HashSet;

struct Entry {
    name: String,
    flags: u16,
    method: u16,
    crc: u32,
    packed: usize,
    size: usize,
    offset: usize,
}

pub struct Zip<'a> {
    data: &'a [u8],
    entries: Vec<Entry>,
}

fn u16le(d: &[u8], at: usize) -> Result<usize, String> {
    d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or_else(|| "truncated package".to_string())
}

fn u32le(d: &[u8], at: usize) -> Result<usize, String> {
    d.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .ok_or_else(|| "truncated package".to_string())
}

const fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

static CRC: [u32; 256] = crc_table();

pub fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in data {
        c = CRC[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    !c
}

impl<'a> Zip<'a> {
    // Reads the central directory, rejecting inconsistent layouts and duplicate names.
    pub fn open(data: &'a [u8]) -> Result<Zip<'a>, String> {
        if data.len() < 22 {
            return Err("too short to be a package".to_string());
        }
        let lowest = data.len().saturating_sub(22 + 65535);
        let mut at = data.len() - 22;
        while data[at..at + 4] != [0x50, 0x4b, 0x05, 0x06] {
            if at == lowest {
                return Err("no package directory found".to_string());
            }
            at -= 1;
        }
        let count = u16le(data, at + 10)?;
        let dir_size = u32le(data, at + 12)?;
        let dir_at = u32le(data, at + 16)?;
        if count == 0xffff || dir_at == 0xffff_ffff {
            return Err("ZIP64 packages are not supported".to_string());
        }
        if dir_at.checked_add(dir_size).map_or(true, |end| end > at) {
            return Err("package directory is out of place".to_string());
        }
        let mut entries = Vec::with_capacity(count.min(4096));
        let mut seen = HashSet::new();
        let mut p = dir_at;
        for _ in 0..count {
            if data.get(p..p + 4) != Some(&[0x50, 0x4b, 0x01, 0x02][..]) {
                return Err("package directory is damaged".to_string());
            }
            let (name_len, extra_len, comment_len) = (u16le(data, p + 28)?, u16le(data, p + 30)?, u16le(data, p + 32)?);
            let name_bytes = data.get(p + 46..p + 46 + name_len).ok_or("truncated package")?;
            let name = String::from_utf8_lossy(name_bytes).into_owned();
            if !seen.insert(name.clone()) {
                return Err(format!("the package lists \"{}\" twice", name));
            }
            entries.push(Entry {
                name,
                flags: u16le(data, p + 8)? as u16,
                method: u16le(data, p + 10)? as u16,
                crc: u32le(data, p + 16)? as u32,
                packed: u32le(data, p + 20)?,
                size: u32le(data, p + 24)?,
                offset: u32le(data, p + 42)?,
            });
            p += 46 + name_len + extra_len + comment_len;
        }
        Ok(Zip { data, entries })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.name.as_str())
    }

    // Returns the unpacked entry, or None when the package has no such entry.
    pub fn read(&self, name: &str, limit: usize) -> Result<Option<Vec<u8>>, String> {
        let Some(e) = self.entries.iter().find(|e| e.name == name) else {
            return Ok(None);
        };
        if e.flags & 1 != 0 {
            return Err(format!("\"{}\" is encrypted", name));
        }
        let d = self.data;
        if d.get(e.offset..e.offset + 4) != Some(&[0x50, 0x4b, 0x03, 0x04][..]) {
            return Err(format!("\"{}\" is not where the package directory says", name));
        }
        let (name_len, extra_len) = (u16le(d, e.offset + 26)?, u16le(d, e.offset + 28)?);
        if d.get(e.offset + 30..e.offset + 30 + name_len) != Some(e.name.as_bytes()) {
            return Err(format!("\"{}\" is stored under a different name than the directory lists", name));
        }
        let start = e.offset + 30 + name_len + extra_len;
        let packed = start.checked_add(e.packed).and_then(|end| d.get(start..end)).ok_or("truncated package")?;
        if e.size > limit {
            return Err(format!("\"{}\" is too large to open here", name));
        }
        let out = match e.method {
            0 => packed.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(packed, e.size)
                .map_err(|_| format!("\"{}\" could not be unpacked", name))?,
            m => return Err(format!("\"{}\" uses unsupported compression method {}", name, m)),
        };
        if out.len() != e.size || crc32(&out) != e.crc {
            return Err(format!("\"{}\" is damaged (checksum mismatch)", name));
        }
        Ok(Some(out))
    }
}

// Builds a package; entries flagged `stored` are written uncompressed.
pub fn write(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut dir = Vec::new();
    for (name, data, stored) in entries {
        let packed = if *stored { data.to_vec() } else { miniz_oxide::deflate::compress_to_vec(data, 6) };
        let offset = out.len() as u32;
        let method: u16 = if *stored { 0 } else { 8 };
        let mut head = Vec::new();
        head.extend_from_slice(&(if *stored { 10u16 } else { 20u16 }).to_le_bytes());
        head.extend_from_slice(&0u16.to_le_bytes());
        head.extend_from_slice(&method.to_le_bytes());
        head.extend_from_slice(&0u16.to_le_bytes());
        head.extend_from_slice(&0x0021u16.to_le_bytes());
        head.extend_from_slice(&crc32(data).to_le_bytes());
        head.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        head.extend_from_slice(&(data.len() as u32).to_le_bytes());
        head.extend_from_slice(&(name.len() as u16).to_le_bytes());
        head.extend_from_slice(&0u16.to_le_bytes());

        out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
        out.extend_from_slice(&head);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&packed);

        dir.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
        dir.extend_from_slice(&20u16.to_le_bytes());
        dir.extend_from_slice(&head);
        dir.extend_from_slice(&[0u8; 10]);
        dir.extend_from_slice(&offset.to_le_bytes());
        dir.extend_from_slice(name.as_bytes());
    }
    let dir_at = out.len() as u32;
    out.extend_from_slice(&dir);
    out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
    out.extend_from_slice(&dir_at.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}
