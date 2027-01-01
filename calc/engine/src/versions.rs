//! Make a separate ODS download containing an additional stored version.
use crate::{ods, xml::{self, Ev, Reader}, zip::{self, Zip}};
use std::collections::BTreeSet;

const VL: &str = "http://openoffice.org/2001/versions-list";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const MAX_INDEX: usize = 1 << 20;
const MAX_VERSION: usize = 64 << 20;

fn read_index(text: &str) -> Result<BTreeSet<String>, String> {
    let mut reader = Reader::new(text);
    let mut titles = BTreeSet::new();
    let (mut root, mut closed) = (false, false);
    while let Some(event) = reader.next()? {
        match event {
            Ev::Start { name: "VL:version-list", attrs, empty: false } if !root => {
                if xml::attr(attrs, "xmlns:VL").as_deref() != Some(VL)
                    || xml::attr(attrs, "xmlns:dc").as_deref() != Some(DC) {
                    return Err("Unsupported version list namespace.".into());
                }
                root = true;
            }
            Ev::Start { name: "VL:version-entry", attrs, empty: true } if root && !closed => {
                let title = xml::attr(attrs, "VL:title").ok_or("A stored version has no title.")?;
                let path = format!("Versions/{title}");
                if !ods::history_member(&path)? || title.is_empty() || !titles.insert(path) {
                    return Err("Invalid or repeated stored version.".into());
                }
            }
            Ev::End { name: "VL:version-list" } if root && !closed => closed = true,
            Ev::Text(s) if s.trim().is_empty() => {}
            _ => return Err("Unsupported version list. No copy was made.".into()),
        }
    }
    if !closed { return Err("Incomplete version list.".into()); }
    Ok(titles)
}

fn index_entry(number: u32, author: &str, comment: &str, stamp: &str) -> Result<String, String> {
    if author.chars().count() > 128 || comment.chars().count() > 4096 {
        return Err("The author or comment is too long.".into());
    }
    if stamp.len() != 19 || !stamp.bytes().zip(b"0000-00-00T00:00:00").all(|(c, &pattern)|
        if pattern == b'0' { c.is_ascii_digit() } else { c == pattern }) {
        return Err("Invalid version time.".into());
    }
    let mut entry = format!(r#"<VL:version-entry VL:title="Version{number}" VL:comment=""#);
    xml::escape(comment, &mut entry);
    entry.push_str(r#"" VL:creator=""#);
    xml::escape(author, &mut entry);
    entry.push_str(&format!(r#"" dc:date-time="{stamp}"/>"#));
    Ok(entry)
}

pub(crate) fn append(bytes: &[u8], author: &str, comment: &str, stamp: &str) -> Result<Vec<u8>, String> {
    let pkg = Zip::open(bytes)?;
    let mut index = match pkg.read("VersionList.xml", MAX_INDEX)? {
        Some(data) => String::from_utf8(data).map_err(|_| "The version list must be UTF-8.")?,
        None => format!(r#"<?xml version="1.0" encoding="UTF-8"?><VL:version-list xmlns:dc="{DC}" xmlns:VL="{VL}"></VL:version-list>"#),
    };
    let mut titles = read_index(&index)?;
    if titles.len() >= 1000 { return Err("This file has reached 1,000 versions.".into()); }
    let mut last = 0u32;
    for title in &titles {
        let id = title.strip_prefix("Versions/Version").ok_or("Unsupported version identifier.")?;
        last = last.max(id.parse().map_err(|_| "Invalid version number.")?);
    }
    let number = last.checked_add(1).ok_or("No available version number.")?;
    let path = format!("Versions/Version{number}");
    let end = index.rfind("</VL:version-list>").ok_or("Missing version list end.")?;
    index.insert_str(end, &index_entry(number, author, comment, stamp)?);
    if index.len() > MAX_INDEX { return Err("The new version list would be too large.".into()); }

    let mut manifest = String::from_utf8(pkg.read("META-INF/manifest.xml", 16<<20)?
        .ok_or("Missing package manifest.")?).map_err(|_| "The package manifest must be UTF-8.")?;
    let clean_manifest = ods::manifest_without_history(&manifest)?;
    let mut streams = Vec::new();
    let mut history = Vec::new();
    let mut total = 0usize;
    for name in pkg.names() {
        if name == "VersionList.xml" { continue; }
        if name.starts_with("META-INF/") && name.ends_with("signatures.xml") {
            return Err("Version export does not support signed files.".into());
        }
        let previous = ods::history_member(name)?;
        if previous && name != "Versions/" && !titles.remove(name) {
            return Err("The stored versions and the version list disagree.".into());
        }
        let data = pkg.read(name, if previous { MAX_VERSION } else { ods::MAX_XML })?
            .ok_or("Missing package entry.")?;
        total = total.checked_add(data.len()).ok_or("Workbook too large.")?;
        if total > ods::MAX_XML { return Err("The expanded package is too large for a versioned copy.".into()); }
        if previous { history.push((name,data)); }
        else { streams.push((name,data)); }
    }
    if !titles.is_empty() { return Err("A listed version is missing. No copy was made.".into()); }
    // The snapshot is a complete current ODS *without* the older snapshots.
    let inner: Vec<_> = streams.iter().map(|(name,data)| {
        let payload = if *name == "META-INF/manifest.xml" { clean_manifest.as_bytes() } else { data.as_slice() };
        (*name,payload,*name=="mimetype")
    }).collect();
    let snapshot = zip::write(&inner);
    if snapshot.len() > MAX_VERSION { return Err("The new version exceeds 64 MiB.".into()); }

    let mut additions = String::new();
    if !pkg.names().any(|n| n == "VersionList.xml") {
        additions.push_str(r#"<manifest:file-entry manifest:full-path="VersionList.xml" manifest:media-type="text/xml"/>"#);
    }
    additions.push_str(&format!(r#"<manifest:file-entry manifest:full-path="{path}" manifest:media-type=""/>"#));
    let finish = manifest.rfind("</manifest:manifest>").ok_or("Missing manifest end.")?;
    manifest.insert_str(finish, &additions);
    let mut outer: Vec<_> = streams.iter().chain(history.iter()).map(|(name,data)| {
        let payload = if *name == "META-INF/manifest.xml" { manifest.as_bytes() } else { data.as_slice() };
        (*name,payload,*name=="mimetype")
    }).collect();
    outer.push(("VersionList.xml",index.as_bytes(),false));
    outer.push((&path,&snapshot,false));
    Ok(zip::write(&outer))
}

#[cfg(test)]
mod tests {
    use super::*;
    const STAMP: &str = "2027-01-01T11:22:33";
    fn book() -> Vec<u8> {
        zip::write(&[
            ("mimetype", b"application/vnd.oasis.opendocument.spreadsheet", true),
            ("content.xml", b"<sheet/>", false),
            ("META-INF/manifest.xml", b"<manifest:manifest><manifest:file-entry manifest:full-path='content.xml'/></manifest:manifest>", false),
        ])
    }

    #[test]
    fn versions_do_not_nest_and_old_bytes_are_kept() {
        let first = append(&book(), "A & B", "Review <draft>", STAMP).unwrap();
        let second = append(&first, "C", "Next", STAMP).unwrap();
        let pkg = Zip::open(&second).unwrap();
        let xml = String::from_utf8(pkg.read("VersionList.xml", MAX_INDEX).unwrap().unwrap()).unwrap();
        assert_eq!(read_index(&xml).unwrap().len(),2);
        assert!(xml.contains("A &amp; B") && xml.contains("Review &lt;draft&gt;"));
        assert_eq!(pkg.read("Versions/Version1", MAX_VERSION).unwrap(),
                   Zip::open(&first).unwrap().read("Versions/Version1", MAX_VERSION).unwrap());
        let old = pkg.read("Versions/Version2", MAX_VERSION).unwrap().unwrap();
        let inner = Zip::open(&old).unwrap();
        assert!(!inner.names().any(|name| name.starts_with("Version")));
    }

    #[test]
    fn refuse_invalid_version_inputs() {
        assert!(append(&book(), "", "", "bad").is_err());
        assert!(append(&book(), &"a".repeat(129), "", STAMP).is_err());
        assert!(read_index("<anything/>").is_err());
        let xml = format!(r#"<VL:version-list xmlns:dc="{DC}" xmlns:VL="{VL}"><VL:version-entry VL:title="Version1"/><VL:version-entry VL:title="Version1"/></VL:version-list>"#);
        assert!(read_index(&xml).is_err());
    }
}
