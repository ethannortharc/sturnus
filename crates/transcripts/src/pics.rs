//! Pictures in a conversation: their data taken out of a line and marked, what they are, and what the record keeps
//! of them.

use serde_json::Value;
use sha1::{Digest, Sha1};

use crate::changes;
use crate::convs::stamp;
use crate::items::line_items;
use crate::py::{self, Obj, a2b_base64, blank, loads, truthy};
use crate::read::{NOT_TALK, PIC_DATA, PIC_MOST};

/// Where a picture's data lies in its file, how long it is, and the data (base64).
pub type Spot = (i64, i64, Vec<u8>);

/// KEEP(name, bytes): keeps a picture the person sent with the record; whether it did. An error is as the Python's
/// OSError: the picture is then not kept, and not shown.
pub type Keep<'a> = dyn Fn(&str, &[u8]) -> std::io::Result<bool> + 'a;

/// A conversation line (bytes; BASE is where it begins in its file) with its pictures' data taken out, each leaving
/// the mark @pic<i> in its place: (the line, [(where the data begins in the file, how long it is, the data)]). The line
/// is then short enough to read, and a picture can be read from the file again when it is looked at.
pub fn pics_out(line: &[u8], base: i64) -> (Vec<u8>, Vec<Spot>) {
    let mut spots: Vec<Spot> = vec![];
    let has = |w: &[u8]| line.windows(w.len()).any(|x| x == w);
    if !(has(b"\"data\"") || has(b"\"image_url\"")) {
        return (line.to_vec(), spots);
    }
    let out = PIC_DATA.replace_all(line, |c: &regex::bytes::Captures| {
        let m = c.get(2).expect("the pattern has a second group");
        spots.push((
            base + m.start() as i64,
            (m.end() - m.start()) as i64,
            m.as_bytes().to_vec(),
        ));
        let mut r = c[1].to_vec();
        r.extend_from_slice(format!("@pic{}\"", spots.len() - 1).as_bytes());
        r
    });
    (out.into_owned(), spots)
}

fn be(b: &[u8]) -> i64 {
    b.iter().fold(0, |n, x| (n << 8) | *x as i64)
}

fn le(b: &[u8]) -> i64 {
    b.iter().rev().fold(0, |n, x| (n << 8) | *x as i64)
}

/// What picture these first bytes begin, and its size where they say it: (png|jpeg|gif|webp, width, height; 0 when
/// not found), or None for what is no picture a page shows.
pub fn pic_kind(head: &[u8]) -> Option<(&'static str, i64, i64)> {
    let n = head.len();
    if head.starts_with(b"\x89PNG\r\n\x1a\n") && n >= 24 {
        return Some(("png", be(&head[16..20]), be(&head[20..24])));
    }
    if (head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a")) && n >= 10 {
        return Some(("gif", le(&head[6..8]), le(&head[8..10])));
    }
    if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        let kind = head.get(12..16);
        if kind == Some(b"VP8X") && n >= 30 {
            return Some(("webp", 1 + le(&head[24..27]), 1 + le(&head[27..30])));
        }
        if kind == Some(b"VP8 ") && n >= 30 {
            return Some((
                "webp",
                le(&head[26..28]) & 0x3fff,
                le(&head[28..30]) & 0x3fff,
            ));
        }
        if kind == Some(b"VP8L") && n >= 25 {
            let b = le(&head[21..25]);
            return Some(("webp", 1 + (b & 0x3fff), 1 + ((b >> 14) & 0x3fff)));
        }
        return Some(("webp", 0, 0));
    }
    if head.starts_with(b"\xff\xd8") {
        let mut i = 2;
        // (segment after segment, to the one that says the frame's size)
        while i + 9 <= n && head[i] == 0xff {
            let m = head[i + 1];
            if m == 0xff {
                i += 1;
            } else if (0xc0..=0xcf).contains(&m) && ![0xc4, 0xc8, 0xcc].contains(&m) {
                return Some(("jpeg", be(&head[i + 7..i + 9]), be(&head[i + 5..i + 7])));
            } else if m == 0xda {
                break;
            } else {
                i += 2 + be(&head[i + 2..i + 4]) as usize;
            }
        }
        return Some(("jpeg", 0, 0));
    }
    None
}

/// What the record keeps of one picture in a conversation file: where its data lies (p, o, l), a digest of it (h),
/// what it is (t) and its size (w, ht). KEEP(name, bytes), given for a picture the person sent, keeps the picture
/// itself with the record (k: it did). None for what is no picture.
pub fn pic_seen(spot: &Spot, path: &str, keep: Option<&Keep>) -> Option<Obj> {
    let (o, l, raw) = spot;
    if *l > PIC_MOST {
        return None;
    }
    // (its beginning says what it is)
    let (t, w, ht) = pic_kind(&a2b_base64(&raw[..raw.len().min(1 << 17)])?)?;
    let h: String = Sha1::digest(raw)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()[..16]
        .to_owned();
    let mut pic = Obj::new();
    pic.insert("p".into(), path.into());
    pic.insert("o".into(), (*o).into());
    pic.insert("l".into(), (*l).into());
    pic.insert("h".into(), h.clone().into());
    pic.insert("t".into(), t.into());
    pic.insert("w".into(), w.into());
    pic.insert("ht".into(), ht.into());
    if let Some(keep) = keep {
        // (b64decode(validate=True): the data is only of the alphabet, as the pattern that found it is)
        let data = a2b_base64(raw)?;
        if keep(&format!("{h}.{t}"), &data).ok()? {
            pic.insert("k".into(), 1.into());
        }
    }
    Some(pic)
}

/// Whole lines of a conversation file (bytes; AT is where they begin in the file) as the items the record keeps of
/// them: {who, text, at (seconds)}, with pics where pictures came with the words or with a step's result (pic_seen),
/// and beside each step what it changed (made: `changes`), read of the whole of what its tool was given.
/// KEEP(name, bytes) is given the pictures the person sent.
pub fn said_of(data: &[u8], path: &str, at: i64, keep: Option<&Keep>) -> Vec<Obj> {
    let (mut rows, mut pos): (Vec<(String, Vec<Spot>)>, i64) = (vec![], 0);
    for l in data.split(|b| *b == b'\n') {
        let base = at + pos;
        pos += l.len() as i64 + 1;
        if blank(l) || NOT_TALK.is_match(l) {
            continue;
        }
        let (l, spots) = pics_out(l, base);
        if l.len() <= 300_000 {
            rows.push((String::from_utf8_lossy(&l).into_owned(), spots));
        }
    }
    let mut items = vec![];
    for (l, spots) in rows {
        let Some(d) = loads(&l) else {
            continue;
        };
        let mut made = d.as_object().map_or(vec![], changes::of_line).into_iter();
        for mut it in line_items(&d) {
            if py::at(&it, "who").as_str() == Some("tool") {
                let made = made.next().unwrap_or_default();
                it.insert("made".into(), made.into());
            }
            if let Some(Value::Array(marks)) = it.get("pics") {
                let user = py::at(&it, "who").as_str() == Some("user");
                let pics: Vec<Value> = marks
                    .iter()
                    .filter_map(|i| i.as_i64())
                    .filter(|i| *i >= 0 && (*i as usize) < spots.len())
                    .filter_map(|i| {
                        pic_seen(&spots[i as usize], path, if user { keep } else { None })
                    })
                    .map(Value::Object)
                    .collect();
                if pics.is_empty() {
                    it.shift_remove("pics");
                } else {
                    it.insert("pics".into(), pics.into());
                }
            }
            if truthy(py::at(&it, "text")) || truthy(py::at(&it, "pics")) {
                items.push(it);
            }
        }
    }
    for it in &mut items {
        let a = py::at(it, "at").clone();
        if a.is_string() {
            it.insert("at".into(), stamp(&a).map_or(Value::Null, Value::from));
        }
    }
    items
}
