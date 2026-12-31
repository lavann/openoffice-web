// Minimal XML pull reader. It never resolves DTD entities or external
// resources, so hostile documents cannot make it read or fetch anything.
use std::borrow::Cow;

pub enum Ev<'a> {
    Start { name: &'a str, attrs: &'a str, empty: bool },
    End { name: &'a str },
    Text(&'a str),
    CData(&'a str),
}

pub struct Reader<'a> {
    s: &'a str,
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(s: &'a str) -> Reader<'a> {
        Reader { s: s.strip_prefix('\u{feff}').unwrap_or(s), pos: 0 }
    }

    // Byte offset of the next unread character.
    pub fn pos(&self) -> usize {
        self.pos
    }

    pub(crate) fn since(&self, start: usize) -> &'a str {
        &self.s[start..self.pos]
    }

    pub fn next(&mut self) -> Result<Option<Ev<'a>>, String> {
        loop {
            if self.pos >= self.s.len() {
                return Ok(None);
            }
            let rest = &self.s[self.pos..];
            if !rest.starts_with('<') {
                let end = rest.find('<').unwrap_or(rest.len());
                self.pos += end;
                return Ok(Some(Ev::Text(&rest[..end])));
            }
            if rest.starts_with("<!--") {
                let end = rest.find("-->").ok_or("unterminated comment")?;
                self.pos += end + 3;
                continue;
            }
            if rest.starts_with("<![CDATA[") {
                let end = rest.find("]]>").ok_or("unterminated CDATA section")?;
                self.pos += end + 3;
                return Ok(Some(Ev::CData(&rest[9..end])));
            }
            if rest.starts_with("<?") {
                let end = rest.find("?>").ok_or("unterminated processing instruction")?;
                self.pos += end + 2;
                continue;
            }
            if rest.starts_with("<!") {
                let mut depth = 0i32;
                let mut end = None;
                for (i, c) in rest.bytes().enumerate() {
                    match c {
                        b'[' => depth += 1,
                        b']' => depth -= 1,
                        b'>' if depth <= 0 => {
                            end = Some(i);
                            break;
                        }
                        _ => {}
                    }
                }
                self.pos += end.ok_or("unterminated declaration")? + 1;
                continue;
            }
            if rest.starts_with("</") {
                let end = rest.find('>').ok_or("unterminated end tag")?;
                self.pos += end + 1;
                return Ok(Some(Ev::End { name: rest[2..end].trim() }));
            }
            let b = rest.as_bytes();
            let mut i = 1;
            let mut quote = 0u8;
            while i < b.len() {
                let c = b[i];
                if quote != 0 {
                    if c == quote {
                        quote = 0;
                    }
                } else if c == b'"' || c == b'\'' {
                    quote = c;
                } else if c == b'>' {
                    break;
                }
                i += 1;
            }
            if i >= b.len() {
                return Err("unterminated tag".to_string());
            }
            let empty = b[i - 1] == b'/';
            let inner = &rest[1..if empty { i - 1 } else { i }];
            let name_end = inner.find(|c: char| c.is_ascii_whitespace()).unwrap_or(inner.len());
            self.pos += i + 1;
            return Ok(Some(Ev::Start { name: &inner[..name_end], attrs: &inner[name_end..], empty }));
        }
    }

    // Skips the remainder of the element whose start tag was just read.
    pub fn skip(&mut self) -> Result<(), String> {
        let mut depth = 1;
        while depth > 0 {
            match self.next()? {
                Some(Ev::Start { empty: false, .. }) => depth += 1,
                Some(Ev::End { .. }) => depth -= 1,
                None => return Err("document ends inside an element".to_string()),
                _ => {}
            }
        }
        Ok(())
    }
}

pub struct Attrs<'a> {
    s: &'a str,
}

pub fn attrs(s: &str) -> Attrs<'_> {
    Attrs { s }
}

impl<'a> Iterator for Attrs<'a> {
    type Item = (&'a str, &'a str);

    fn next(&mut self) -> Option<(&'a str, &'a str)> {
        let s = self.s.trim_start();
        let eq = s.find('=')?;
        let name = s[..eq].trim_end();
        let rest = s[eq + 1..].trim_start();
        let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let end = rest[1..].find(quote)?;
        self.s = &rest[end + 2..];
        Some((name, &rest[1..end + 1]))
    }
}

pub fn attr<'a>(all: &'a str, name: &str) -> Option<Cow<'a, str>> {
    attrs(all).find(|(k, _)| *k == name).map(|(_, v)| unescape(v))
}

pub fn unescape(s: &str) -> Cow<'_, str> {
    if !s.contains('&') {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = match rest.find(';') {
            Some(e) if e <= 12 => e,
            _ => {
                out.push('&');
                rest = &rest[1..];
                continue;
            }
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => ent
                .strip_prefix("#x")
                .or_else(|| ent.strip_prefix("#X"))
                .map(|h| u32::from_str_radix(h, 16))
                .or_else(|| ent.strip_prefix('#').map(|d| d.parse::<u32>()))
                .and_then(|r| r.ok())
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

pub fn escape(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
}
