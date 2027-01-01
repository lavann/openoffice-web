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

// Remove just the selected version from a separate copy. The other
// streams retain their titles, byte contents and order in the version list.
pub(crate) fn excluding(bytes: &[u8], number: u32) -> Result<Vec<u8>, String> {
    if number == 0 { return Err("Select a stored version.".into()); }
    let pkg = Zip::open(bytes)?;
    let raw = pkg.read("VersionList.xml", MAX_INDEX)?.ok_or("The version list is missing.")?;
    let index = std::str::from_utf8(&raw).map_err(|_| "The version list must be UTF-8.")?;
    let index = index.strip_prefix('\u{feff}').unwrap_or(index);
    let titles = read_index(index)?;
    let title = format!("Version{number}");
    let path = format!("Versions/{title}");
    if !titles.contains(&path) {
        return Err("That version is no longer listed.".into());
    }
    let mut previous = BTreeSet::new();
    for name in pkg.names() {
        if name.starts_with("META-INF/") && name.ends_with("signatures.xml") {
            return Err("This export does not support signed files.".into());
        }
        if ods::history_member(name)? && name != "VersionList.xml" && name != "Versions/" {
            previous.insert(name.to_string());
        }
    }
    if previous != titles {
        return Err("The stored versions and the version list disagree.".into());
    }
    let mut rd = Reader::new(index);
    let mut span = None;
    while let Some(event) = rd.next()? {
        if let Ev::Start { name:tag @ "VL:version-entry", attrs, empty:true } = event {
            if xml::attr(attrs,"VL:title").as_deref()==Some(title.as_str()) {
                let start = tag.as_ptr() as usize - index.as_ptr() as usize - 1;
                span=Some(start..rd.pos());
                break;
            }
        }
    }
    let mut new_index=index.to_string();
    new_index.replace_range(span.ok_or("Could not find the selected version.")?, "");
    let last = titles.len() == 1;
    let mut parts = Vec::new();
    let mut total = 0usize;
    if !pkg.names().any(|n| n == "META-INF/manifest.xml") {
        return Err("The manifest is missing.".into());
    }
    for name in pkg.names() {
        if name == path || (last && (name == "VersionList.xml" || name == "Versions/")) { continue; }
        let payload = match name {
            "VersionList.xml" => new_index.as_bytes().to_vec(),
            "META-INF/manifest.xml" => {
                let data=pkg.read(name,16<<20)?.ok_or("Missing manifest.")?;
                let text=std::str::from_utf8(&data).map_err(|_| "Invalid manifest.")?;
                ods::filter_history_manifest(text, if last { None } else { Some(&path) })?.into_bytes()
            }
            _ => pkg.read(name,ods::MAX_XML)?.ok_or("Missing package entry.")?,
        };
        total=total.checked_add(payload.len()).ok_or("Workbook too large.")?;
        if total>ods::MAX_XML { return Err("The expanded package is too large.".into()); }
        parts.push((name,payload));
    }
    let refs:Vec<_>=parts.iter().map(|(n,data)|(*n,data.as_slice(),*n=="mimetype")).collect();
    Ok(zip::write(&refs))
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
    fn omit_a_single_snapshot_without_renumbering_the_rest() {
        let one = append(&book(), "", "one", STAMP).unwrap();
        let two = append(&one, "", "two", STAMP).unwrap();
        let three = append(&two, "", "three", STAMP).unwrap();
        let filtered = excluding(&three, 2).unwrap();
        let before = Zip::open(&three).unwrap();
        let after = Zip::open(&filtered).unwrap();
        for keep in ["Versions/Version1", "Versions/Version3", "content.xml"] {
            assert_eq!(before.read(keep, MAX_VERSION).unwrap(), after.read(keep, MAX_VERSION).unwrap());
        }
        assert_eq!(after.read("Versions/Version2", MAX_VERSION).unwrap(), None);
        for stream in ["VersionList.xml", "META-INF/manifest.xml"] {
            let data = String::from_utf8(after.read(stream, MAX_INDEX).unwrap().unwrap()).unwrap();
            assert!(data.contains("Version1") && data.contains("Version3") && !data.contains("Version2"));
        }
        assert!(excluding(&filtered, 2).is_err());
        assert!(excluding(&filtered, 0).is_err());
        let four = append(&filtered, "", "four", STAMP).unwrap();
        assert!(Zip::open(&four).unwrap().names().any(|n| n=="Versions/Version4"));
    }

    #[test]
    fn excluding_the_last_version_clears_index_and_manifest() {
        let one = append(&book(), "", "one", STAMP).unwrap();
        let filtered = excluding(&one, 1).unwrap();
        let after = Zip::open(&filtered).unwrap();
        assert!(!after.names().any(|n| n.starts_with("Version")));
        let data = String::from_utf8(after.read("META-INF/manifest.xml", MAX_INDEX).unwrap().unwrap()).unwrap();
        assert!(!data.contains("Version"));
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
