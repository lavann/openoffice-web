//! OpenDocument package boundary shared with Calc. The browser owns the XML model.
#[path = "../../../calc/engine/src/zip.rs"]
mod zip;

use std::cell::RefCell;
use std::collections::HashSet;

const MAX_PACKAGE: usize = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;
const MIME: &[u8] = b"application/vnd.oasis.opendocument.text";

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.starts_with('/') || name.contains(['\\', '\0', '\u{fffd}'])
        || name.split('/').any(|part| part == "..") || name.len() > u16::MAX as usize {
        return Err("Invalid document package path.".into());
    }
    Ok(())
}

// Frame each entry with two little-endian lengths so image bytes stay binary.
fn unpack(input: &[u8]) -> Result<Vec<u8>, String> {
    let archive = zip::Zip::open(input)?;
    if archive.read("mimetype", 128)?.as_deref() != Some(MIME) {
        return Err("Choose an OpenDocument Text (.odt) file.".into());
    }
    let mut output = Vec::new();
    for (index, name) in archive.names().enumerate() {
        check_name(name)?;
        if index >= MAX_ENTRIES || output.len() + name.len() + 8 > MAX_PACKAGE {
            return Err("This document exceeds the package limits.".into());
        }
        let data = archive.read(name, MAX_PACKAGE - output.len() - name.len() - 8)?
            .ok_or("Missing package entry.")?;
        output.extend_from_slice(&(name.len() as u32).to_le_bytes());
        output.extend_from_slice(&(data.len() as u32).to_le_bytes());
        output.extend_from_slice(name.as_bytes());
        output.extend_from_slice(&data);
    }
    Ok(output)
}

fn pack(mut input: &[u8]) -> Result<Vec<u8>, String> {
    let mut entries = vec![("mimetype", MIME, true)];
    let mut names = HashSet::from(["mimetype"]);
    while !input.is_empty() {
        let header = input.get(..8).ok_or("Incomplete document entry.")?;
        let n = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        input = &input[8..];
        let name = std::str::from_utf8(input.get(..n).ok_or("Missing filename.")?)
            .map_err(|_| "Invalid filename.")?;
        check_name(name)?;
        if entries.len() >= MAX_ENTRIES || !names.insert(name) {
            return Err("Too many entries or duplicate filename.".into());
        }
        input = &input[n..];
        let data = input.get(..size).ok_or("Incomplete document data.")?;
        entries.push((name, data, false));
        input = &input[size..];
    }
    if !names.contains("content.xml") || !names.contains("META-INF/manifest.xml") {
        return Err("Missing document content or manifest.".into());
    }
    Ok(zip::write(&entries))
}

#[no_mangle]
pub extern "C" fn reserve_input(len: usize) -> *mut u8 {
    if len > MAX_PACKAGE { return std::ptr::null_mut(); }
    INPUT.with(|input| {
        let mut data = input.borrow_mut();
        data.resize(len, 0);
        data.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn convert(saving: bool) -> i32 {
    let input = INPUT.take();
    let result = if saving { pack(&input) } else { unpack(&input) };
    let ok = result.is_ok();
    OUTPUT.set(result.unwrap_or_else(String::into_bytes));
    i32::from(ok)
}

#[no_mangle]
pub extern "C" fn output_ptr() -> *const u8 {
    OUTPUT.with(|output| output.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn output_len() -> usize {
    OUTPUT.with(|output| output.borrow().len())
}

#[test]
fn preserves_assets_and_rejects_damaged_packages() {
    let file = zip::write(&[("mimetype", MIME, true), ("content.xml", b"<test/>", false),
        ("META-INF/manifest.xml", b"manifest", false), ("Pictures/a.png", &[0, 255, 4], false)]);
    let raw = unpack(&file).unwrap();
    let repacked = pack(&raw[8 + "mimetype".len() + MIME.len()..]).unwrap();
    assert_eq!(unpack(&repacked).unwrap(), raw);
    assert!(unpack(&file[..file.len() - 4]).is_err());
    assert!(pack(&raw).is_err());
    assert!(check_name("../x").is_err());
}
