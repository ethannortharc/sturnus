//! A session's conversations copied into the record and read from it: for its page, for a search, for the agent
//! that takes it on. (`keep_talk` 6106, `keep_whole` 6143, `keep_again` 6180, `keep_loop` 6207, `handover` 6217,
//! `kept_items` 6298, `kept_pic` 6325, `kept_said` 6348.)

use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};

use std::sync::{Arc, Mutex, Weak};

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sturnus_base::{py, py_slice, tx};
use sturnus_transcripts::{PIC_MOST, PIC_TYPES, said_of, transcript_items};

use super::{Keep, rows_at, seg_file};
use crate::api::Obj;
use crate::sessions::{at, has, text_at};
use crate::util::{git, record_trouble};

/// `os.path.getsize(path)`
fn size_of(path: &str) -> std::io::Result<i64> {
    Ok(std::fs::metadata(path)?.len() as i64)
}

/// `data.find(b'\n')` and `data.rfind(b'\n')`: -1 for none.
fn find(data: &[u8], from_end: bool) -> i64 {
    let at = if from_end {
        data.iter().rposition(|b| *b == b'\n')
    } else {
        data.iter().position(|b| *b == b'\n')
    };
    at.map_or(-1, |i| i as i64)
}

/// `base64.b64decode(raw, validate=True)`: nothing outside the alphabet, at most two pads at the end.
fn b64_strict(raw: &[u8]) -> Option<Vec<u8>> {
    let body = raw
        .strip_suffix(b"==")
        .or_else(|| raw.strip_suffix(b"="))
        .unwrap_or(raw);
    if !body
        .iter()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/'))
    {
        return None;
    }
    py::a2b_base64(raw)
}

impl Keep {
    fn copy_lock(&self, kid: &str) -> Arc<Mutex<()>> {
        let mut copies = self.copies.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lock) = copies.get(kid).and_then(Weak::upgrade) {
            return lock;
        }
        copies.retain(|_, lock| lock.strong_count() != 0);
        let lock = Arc::new(Mutex::new(()));
        copies.insert(kid.to_string(), Arc::downgrade(&lock));
        lock
    }

    /// How a picture of a session's conversation is kept with the record (`functools.partial(self.book.pic_keep, kid)`).
    fn keeper<'a>(&'a self, kid: &'a str) -> impl Fn(&str, &[u8]) -> std::io::Result<bool> + 'a {
        move |name, data| {
            self.book
                .pic_keep(kid, name, data)
                .map_err(std::io::Error::other)
        }
    }

    /// Each session's latest conversation, copied into the record as far as its file has grown (kept.py's said): at
    /// most ROOM bytes of a file a pass. A long file first met is read from its last six megabytes on. The
    /// conversation before the latest is read to its end too: its last words may not have been read when it was left.
    pub fn keep_talk(&self, only: Option<&str>, room: i64) -> anyhow::Result<()> {
        let mut left = 3 * room;
        let pairs: Vec<_> = match only {
            Some(kid) => {
                let k = self.book.get(kid)?.unwrap_or_default();
                let segs: Vec<_> = rows_at(&k, "segs").collect();
                segs[segs.len().saturating_sub(2)..]
                    .iter()
                    .map(|&seg| (kid.to_string(), seg.clone()))
                    .collect()
            }
            None => self
                .book
                .recent_segments()?
                .into_iter()
                .map(|seg| (text_at(&seg, "kept").to_string(), seg))
                .collect(),
        };
        // A snapshot lets a background pass skip unchanged files without opening one
        // connection per file. Always re-read the offset under the session lock before a write.
        let offsets = if only.is_none() && !pairs.is_empty() {
            Some(self.book.readings()?)
        } else {
            None
        };
        for (kid, seg) in pairs {
            if left <= 0 {
                break;
            }
            let Some(path) = seg_file(&seg).filter(|p| !p.ends_with("/store.db")) else {
                continue;
            };
            if let Some(off) = offsets
                .as_ref()
                .and_then(|m| m.get(&path))
                .and_then(|row| row.get("off"))
                .and_then(Value::as_i64)
                && size_of(&path).ok() == Some(off)
            {
                continue;
            }
            let n = py::num0(at(&seg, "n")) as i64;
            // (the conversation this segment is now: `say_for` writes nothing where it is another's by then)
            let of = Some((text_at(&seg, "kind"), text_at(&seg, "conv")));
            let copying = self.copy_lock(&kid);
            let _one = copying.lock().unwrap_or_else(|e| e.into_inner());
            // (an error of the system on the file: this one is left for the next pass)
            let Ok(size) = size_of(&path) else { continue };
            let r = self.book.reading(&path)?;
            let (off, first) = match &r {
                Some(r) => (py::num0(at(r, "off")) as i64, false),
                None => ((size - 6 * (1 << 20)).max(0), true),
            };
            if size < off {
                // (the file was cut short or written anew: on from its end as it is, not from the middle of a line later)
                self.book.say_for(of, &kid, n, &path, size, &[], 0, false)?;
            }
            if size <= off {
                continue;
            }
            let read = || -> std::io::Result<Vec<u8>> {
                let mut f = std::fs::File::open(&path)?;
                f.seek(SeekFrom::Start(off as u64))?;
                let mut data = vec![];
                f.take((size - off).min(room) as u64)
                    .read_to_end(&mut data)?;
                Ok(data)
            };
            let Ok(data) = read() else { continue };
            left -= data.len() as i64;
            let clipped = i64::from(first && off > 0);
            // (begun in the middle of a line: from the next one)
            let head = if first && off != 0 {
                find(&data, false) + 1
            } else {
                0
            };
            let end = find(&data, true);
            if end < head {
                if data.len() as i64 == room {
                    // (one line longer than a pass reads: past it)
                    self.book.say_for(
                        of,
                        &kid,
                        n,
                        &path,
                        off + data.len() as i64,
                        &[],
                        clipped,
                        false,
                    )?;
                }
                continue;
            }
            let keep = self.keeper(&kid);
            let items: Vec<Value> = said_of(
                &data[head as usize..end as usize],
                &path,
                off + head,
                Some(&keep),
            )
            .into_iter()
            .map(Value::Object)
            .collect();
            self.book
                .say_for(of, &kid, n, &path, off + end + 1, &items, clipped, false)?;
        }
        Ok(())
    }

    /// One of a session's conversations read again from its file's start, and the record's copy of it replaced in
    /// one step: for a long file first read from near its end, when the page is asked for what came before; and for
    /// a copy an older reading made (kept.py's SAID_V). A file longer than ROOM is read from ROOM before its end. A
    /// file that now holds less than the copy does leaves the copy as it is: fewer items than the copy has — or, for
    /// a copy an older reading made (SINCE: how far into the file that one had read), a file shorter than that, since
    /// a newer reading may well keep fewer of the same lines. Returns whether the copy was made.
    pub fn keep_whole(
        &self,
        kid: &str,
        seg: &Obj,
        room: i64,
        since: Option<i64>,
    ) -> anyhow::Result<bool> {
        let Some(path) = seg_file(seg).filter(|p| !p.ends_with("/store.db")) else {
            return Ok(false);
        };
        let n = py::num0(at(seg, "n")) as i64;
        let of = Some((text_at(seg, "kind"), text_at(seg, "conv")));
        let _large = self.rebuilding.lock().unwrap_or_else(|e| e.into_inner());
        let copying = self.copy_lock(kid);
        let _one = copying.lock().unwrap_or_else(|e| e.into_inner());
        let keep = self.keeper(kid);
        let read = || -> std::io::Result<(i64, i64, i64, Vec<Obj>)> {
            let (mut items, mut carry, mut done): (Vec<Obj>, Vec<u8>, i64) = (vec![], vec![], 0);
            let size = size_of(&path)?;
            let mut f = BufReader::new(std::fs::File::open(&path)?);
            let mut base = (size - room).max(0);
            f.seek(SeekFrom::Start(base as u64))?;
            if base > 0 {
                // (begun in the middle of a line: from the next one)
                base += f.read_until(b'\n', &mut vec![])? as i64;
            }
            while base + done + (carry.len() as i64) < size {
                let want = (8i64 << 20).min(size - base - done - carry.len() as i64);
                let had = carry.len();
                let mut data = std::mem::take(&mut carry);
                f.by_ref().take(want as u64).read_to_end(&mut data)?;
                let end = find(&data, true);
                if end < 0 {
                    if data.len() == had {
                        break; // (the file is shorter than it said)
                    }
                    carry = data; // (a line longer than one read: more of it)
                    continue;
                }
                items.extend(said_of(
                    &data[..end as usize],
                    &path,
                    base + done,
                    Some(&keep),
                ));
                done += end + 1;
                carry = data[end as usize + 1..].to_vec();
            }
            Ok((size, base, done, items))
        };
        let Ok((size, base, done, items)) = read() else {
            return Ok(false);
        };
        let items: Vec<Value> = items.into_iter().map(Value::Object).collect();
        // (the record's copy outlasts the file: a file cut short or written anew since it was read has less than the
        // copy, which then stays)
        let less = match since {
            Some(since) => size < since,
            None => {
                (items.iter().filter(|it| sturnus_store::worth(it)).count() as i64)
                    < self.book.said_in(kid, n)?
            }
        };
        if less {
            return Ok(false);
        }
        // (2: from as far back as is read at all)
        self.book.say_for(
            of,
            kid,
            n,
            &path,
            base + done,
            &items,
            if base > 0 { 2 } else { 0 },
            true,
        )?;
        Ok(true)
    }

    /// The copies an older reading made, made again, a few each pass (ROOM bytes of files at most, one file at
    /// least): sessions running now first, then the latest. A file that is gone keeps the copy it has.
    pub fn keep_again(&self, mut room: i64) -> anyhow::Result<()> {
        let mut rows = self.book.stale()?;
        if rows.is_empty() {
            return Ok(());
        }
        let kept: Vec<Obj> = self.book.all()?;
        let of = |r: &Obj| kept.iter().find(|k| at(k, "id") == at(r, "kept"));
        // (`rows.sort(key=lambda r: (not live, -at))`)
        let key = |r: &Obj| {
            let k = of(r);
            (
                !k.is_some_and(|k| has(k, "live")),
                -k.map_or(0.0, |k| py::num0(at(k, "at"))),
            )
        };
        rows.sort_by(|a, b| {
            key(a)
                .partial_cmp(&key(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut done = false;
        for r in rows {
            let (kid, path) = (text_at(&r, "kept"), text_at(&r, "path"));
            let k = if of(&r).is_some() {
                self.book.get(kid)?
            } else {
                None
            };
            let seg = k.as_ref().and_then(|k| {
                rows_at(k, "segs")
                    .find(|x| at(x, "n") == at(&r, "seg"))
                    .cloned()
            });
            let size = size_of(path).ok();
            let (Some(mut seg), Some(size)) = (seg.filter(|s| !s.is_empty()), size) else {
                self.book.reread(path)?;
                continue;
            };
            if has(&seg, "path") && text_at(&seg, "path") != path {
                self.book.reread(path)?;
                continue;
            }
            if size > room && done {
                break; // (too much for what is left of this pass: the next one begins with it)
            }
            seg.insert("path".into(), path.into());
            if !self.keep_whole(kid, &seg, 512 << 20, Some(py::num0(at(&r, "off")) as i64))? {
                self.book.reread(path)?;
            }
            room -= size;
            done = true;
            if room <= 0 {
                break;
            }
        }
        Ok(())
    }

    /// One pass of `keep_loop`: the conversations copied, the old copies made again. What fails is said on the page.
    pub fn keep_pass(&self) -> f64 {
        if let Err(e) = self
            .keep_talk(None, 8 << 20)
            .and_then(|()| self.keep_again(256 << 20))
        {
            let e = crate::util::repr_of(&e);
            self.sessions.note(
                tx(
                    &format!("抄录对话出错：{e}"),
                    &format!("Copying the conversations failed: {e}"),
                ),
                false,
            );
        }
        15.0
    }

    /// A session's conversations one after another, as items for the page ({who, text, at, seg}): the last of them,
    /// from the record's own copy (brought up to date first); from the files themselves while it has none.
    pub fn kept_items(&self, kid: &str, limit: i64) -> anyhow::Result<Vec<Obj>> {
        let copied = self
            .keep_talk(Some(kid), 8 << 20)
            .and_then(|()| self.book.said(kid, limit, false));
        match copied {
            Ok(got) if !got.is_empty() => return Ok(got),
            Ok(_) => {}
            Err(e) if record_trouble(&e) => {}
            Err(e) => return Err(e),
        }
        self.file_items(kid, limit)
    }

    fn file_items(&self, kid: &str, limit: i64) -> anyhow::Result<Vec<Obj>> {
        let mut out: Vec<Obj> = vec![];
        let k = self.book.get(kid)?.unwrap_or_default();
        for seg in rows_at(&k, "segs") {
            let Some(path) = seg_file(seg) else { continue };
            let Ok(st) = std::fs::metadata(&path) else {
                continue;
            };
            let sig = (st.len(), py::mtime(&st));
            let mut items = self.items.lock().unwrap_or_else(|e| e.into_inner());
            if items.get(&path).is_none_or(|hit| hit.0 != sig) {
                if items.len() > 200 {
                    items.clear();
                }
                items.insert(path.clone(), (sig, transcript_items(&path, limit)));
            }
            for it in &items[&path].1 {
                let mut it = it.clone();
                it.insert("seg".into(), at(seg, "n").clone());
                it.insert("kind".into(), at(seg, "kind").clone());
                out.push(it);
            }
        }
        // (`out[-limit:]`)
        let from = if limit > 0 {
            out.len().saturating_sub(limit as usize)
        } else {
            0
        };
        Ok(out.split_off(from))
    }

    /// One picture of a session's conversation: (png|jpeg|gif|webp, its bytes), or None when it is not there any
    /// more. A picture the person sent is kept with the record; another (what a step showed the agent) is read from
    /// where it lies in the agent's own file, and is there as long as that file holds it.
    pub fn kept_pic(
        &self,
        kid: &str,
        seg: i64,
        n: i64,
        i: i64,
        h: &str,
    ) -> anyhow::Result<Option<(String, Vec<u8>)>> {
        let Some(p) = self.book.pic(kid, seg, n, i)?.filter(py::truthy) else {
            return Ok(None);
        };
        let p = p.as_object().cloned().unwrap_or_default();
        let (t, ph) = (text_at(&p, "t"), text_at(&p, "h"));
        if !PIC_TYPES.iter().any(|(x, _)| *x == t)
            || (!h.is_empty() && at(&p, "h").as_str() != Some(h))
        {
            return Ok(None);
        }
        // (`except (OSError, ValueError, KeyError, TypeError): return None`)
        let read = || -> Option<Vec<u8>> {
            let own = if has(&p, "k") {
                self.book.pic_kept(kid, &format!("{ph}.{t}"))
            } else {
                None
            };
            if let Some(own) = own {
                return std::fs::read(own).ok();
            }
            let (l, o) = (at(&p, "l").as_i64()?, at(&p, "o").as_i64()?);
            if !(0 < l && l <= PIC_MOST) {
                return None;
            }
            let mut f = std::fs::File::open(at(&p, "p").as_str()?).ok()?;
            f.seek(SeekFrom::Start(u64::try_from(o).ok()?)).ok()?;
            let mut raw = vec![];
            f.take(l as u64).read_to_end(&mut raw).ok()?;
            let digest: String = Sha1::digest(&raw)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            // (the file is not what it was when this was read)
            if raw.len() as i64 != l || at(&p, "h").as_str() != Some(&digest[..16]) {
                return None;
            }
            b64_strict(&raw)
        };
        Ok(read().map(|data| (t.to_string(), data)))
    }

    fn expand_clipped(&self, kid: &str, clipped: &[String]) -> anyhow::Result<()> {
        if clipped.is_empty() {
            return Ok(());
        }
        let readings = self.book.readings()?;
        // (`{r['path']: r['seg'] for r in readings.values() if r['kept'] == kid}`)
        let seg_of = |path: &str| {
            let r = readings.get(path).and_then(Value::as_object);
            r.filter(|r| at(r, "kept").as_str() == Some(kid))
                .map(|r| at(r, "seg").clone())
        };
        for path in clipped {
            let want = seg_of(path);
            let k = self.book.get(kid)?.unwrap_or_default();
            let seg = rows_at(&k, "segs")
                .find(|x| Some(at(x, "n")) == want.as_ref())
                .cloned();
            let whole = match seg.filter(|s| !s.is_empty()) {
                Some(mut seg) => {
                    seg.insert("path".into(), path.as_str().into());
                    self.keep_whole(kid, &seg, 512 << 20, None)?
                }
                None => false,
            };
            if !whole {
                self.book.reread(path)?; // (its beginning cannot be read: not asked for again)
            }
        }
        Ok(())
    }

    /// Read a bounded page before an exclusive (segment, sequence) cursor. Rebuilding
    /// a clipped segment renumbers its messages, so replace the initial page in that case.
    pub fn history_page(
        &self,
        kid: &str,
        before: Option<(i64, i64)>,
    ) -> anyhow::Result<(Vec<Obj>, bool, bool)> {
        match self.saved_page(kid, before) {
            Ok((items, _, _)) if before.is_none() && items.is_empty() => {}
            Err(e) if before.is_none() && record_trouble(&e) => {}
            result => return result,
        }
        // Raw files have no durable cursor. Never append this fallback to an older page.
        Ok((self.file_items(kid, 200)?, false, false))
    }

    fn saved_page(
        &self,
        kid: &str,
        before: Option<(i64, i64)>,
    ) -> anyhow::Result<(Vec<Obj>, bool, bool)> {
        self.keep_talk(Some(kid), 8 << 20)?;
        let clipped = self.book.clipped_paths(kid, false)?;
        let reset = before.is_some() && !clipped.is_empty();
        if reset {
            self.expand_clipped(kid, &clipped)?;
        }
        let limit = if reset {
            600
        } else if before.is_some() {
            400
        } else {
            200
        };
        let mut items = self
            .book
            .said_before(kid, limit + 1, if reset { None } else { before })?;
        let more = items.len() as i64 > limit;
        if more {
            items.remove(0);
        }
        Ok((items, more || (!reset && !clipped.is_empty()), reset))
    }

    /// The last LIMIT of what was said in a session, and whether there is more before it: (items, more). Asked for
    /// more than the record holds of a conversation that was first read from near its end, the whole file is read
    /// now, once.
    pub fn kept_said(&self, kid: &str, limit: i64) -> anyhow::Result<(Vec<Obj>, bool)> {
        let limit = (if limit == 0 { 200 } else { limit }).clamp(50, 20000);
        let mut items = self.kept_items(kid, limit)?;
        let more = (|| -> anyhow::Result<bool> {
            let (mut n, mut clipped) = self.book.said_n(kid)?;
            if !clipped.is_empty() && limit > 200 && n < limit {
                self.expand_clipped(kid, &clipped)?;
                items = self.kept_items(kid, limit)?;
                (n, clipped) = self.book.said_n(kid)?;
            }
            Ok(limit < 20000 && (n > items.len() as i64 || !clipped.is_empty()))
        })();
        match more {
            Ok(more) => Ok((items, more)),
            Err(e) if record_trouble(&e) => Ok((items, false)),
            Err(e) => Err(e),
        }
    }

    /// What another agent is told when it takes a session on: what the session is for, what was settled, where it
    /// stands, the last of what was said, and the file with all of it (written now). In the agents' working
    /// language. Returns (note, file).
    pub fn handover(&self, kid: &str, words: &str) -> anyhow::Result<(String, String)> {
        self.handover_how(kid, words, false)
    }

    /// `handover`; BESIDE: the note is for a new session that goes on beside this one (new after 0.52), which is
    /// left as it is: it says so, whether this one is still open and by which name it can be asked, the project the
    /// work is on, and how the record of that project is asked.
    pub fn handover_how(
        &self,
        kid: &str,
        words: &str,
        beside: bool,
    ) -> anyhow::Result<(String, String)> {
        let Some(k) = self.book.get(kid)?.filter(|k| !k.is_empty()) else {
            return Ok((String::new(), String::new()));
        };
        self.keep_talk(Some(kid), 8 << 20)?;
        let en = py::or(&self.cfg.get("work_lang"), "zh") == json!("en");
        let w = |zh: &str, e: &str| if en { e.to_string() } else { zh.to_string() };
        let full = |kind: &str| match kind {
            "claude" => "Claude Code".to_string(),
            "codex" => "Codex".to_string(),
            "cursor" => "Cursor".to_string(),
            other => other.to_string(),
        };
        self.expand_clipped(kid, &self.book.clipped_paths(kid, false)?)?;
        // A reread must not renumber this session between batches, but other
        // sessions can keep copying and writing while the file is exported.
        let copying = self.copy_lock(kid);
        let stable = copying.lock().unwrap_or_else(|e| e.into_inner());
        let partial = !self.book.clipped_paths(kid, true)?.is_empty();
        let said = self.book.said(kid, 14, true)?;
        let folder = self
            .book
            .path
            .parent()
            .unwrap_or(std::path::Path::new(""))
            .join("handover");
        py::makedirs(&folder, 0o700)?;
        let f = folder
            .join(format!("{kid}.md"))
            .to_string_lossy()
            .into_owned();
        let who = |it: &Obj| match text_at(it, "who") {
            "user" => w("用户", "The person"),
            "assistant" => w("助手", "The agent"),
            other => other.to_string(),
        };
        let (title, at_folder) = (text_at(&k, "title"), py::py_str(at(&k, "folder")));
        let mut text = format!("# {}\n\n", if title.is_empty() { kid } else { title });
        text += &w(
            &format!("目录：{at_folder}\n\n"),
            &format!("Folder: {at_folder}\n\n"),
        );
        let (record_zh, record_en) = if partial {
            text += &w(
                "部分早期记录不可用。以下仅包含已保存的对话。\n",
                "Some earlier messages are unavailable. Only saved messages follow.\n",
            );
            ("已保存的部分记录", "available partial record")
        } else {
            text += &w(
                "以下是这条会话到目前为止说过的话，按先后。\n",
                "Everything said in this session so far, in order.\n",
            );
            ("完整记录", "full record")
        };
        let temp = folder.join(format!(".{}.tmp", sturnus_mail::uid(16)));
        let export = || -> anyhow::Result<()> {
            let mut writer = std::io::BufWriter::new(std::fs::File::create_new(&temp)?);
            writer.write_all(text.as_bytes())?;
            self.book.each_turn(kid, |it, pics| {
                let mut text = String::new();
                text += &format!("\n## {}", who(it));
                if text_at(it, "who") == "assistant" {
                    text += &format!("（{}）", full(text_at(it, "kind")));
                }
                if has(it, "at") {
                    text += &format!(" {}", py::day_text(py::num0(at(it, "at")), true));
                }
                text += &format!("\n\n{}\n", py::py_str(at(it, "text")));
                if pics > 0 {
                    text += &w(
                        &format!("\n（附了 {pics} 张图片）\n"),
                        &format!(
                            "\n({pics} picture{} came with this)\n",
                            if pics > 1 { "s" } else { "" }
                        ),
                    );
                }
                writer.write_all(text.as_bytes())?;
                Ok(())
            })?;
            writer.flush()?;
            std::fs::rename(&temp, &f)?;
            Ok(())
        };
        if let Err(e) = export() {
            let _ = std::fs::remove_file(&temp);
            return Err(e);
        }
        drop(stable);
        let ids: Vec<String> = rows_at(&k, "segs")
            .map(|x| {
                format!(
                    "{}:{}",
                    py::py_str(at(x, "kind")),
                    py::py_str(at(x, "conv"))
                )
            })
            .collect();
        let name = text_at(&k, "name");
        let state = self.sessions.state();
        let tasks: Vec<&Obj> = at(&state, "tasks")
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .filter(|t| {
                !matches!(text_at(t, "shown"), "done" | "dropped" | "backlog")
                    && rows_at(t, "sessions").any(|l| {
                        at(l, "sid")
                            .as_str()
                            .is_some_and(|sid| ids.iter().any(|i| i == sid))
                            || (!name.is_empty() && at(l, "name").as_str() == Some(name))
                    })
            })
            .take(3)
            .collect();
        let stories = self.summaries.stories();
        let story_at = |i: &String| stories.get(i).map_or(0.0, |s| py::num0(at(&s, "at")));
        // (`sorted(ids, key=lambda i: -at)`: a set in the Python, so each conversation once)
        let mut by_story: Vec<&String> = vec![];
        for i in &ids {
            if !by_story.contains(&i) {
                by_story.push(i);
            }
        }
        by_story.sort_by(|a, b| {
            story_at(b)
                .partial_cmp(&story_at(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let topics: Vec<Obj> = by_story
            .iter()
            .flat_map(|sid| {
                stories
                    .get(sid)
                    .map(|s| rows_at(&s, "topics").cloned().collect::<Vec<_>>())
                    .unwrap_or_default()
            })
            .take(12)
            .collect();
        let work = py::or_ref(at(&k, "work"), at(&k, "folder"))
            .as_str()
            .unwrap_or("")
            .to_string();
        let dirty = if py::isdir(&work) {
            py::splitlines(&git(&work, &["status", "--porcelain"]).unwrap_or_default()).len()
        } else {
            0
        };
        let (mut last, mut room): (Vec<String>, i64) = (vec![], 5000);
        for it in said[said.len().saturating_sub(14)..].iter().rev() {
            let said = py::split(text_at(it, "text")).join(" ");
            let line = format!("{}: {}", who(it), py_slice(&said, 0, 700));
            let n = line.chars().count() as i64;
            if room - n < 0 {
                break;
            }
            room -= n;
            last.insert(0, line);
        }
        let kind = text_at(&k, "kind");
        let was = full(if kind.is_empty() { "?" } else { kind });
        let (branch, nothing) = (text_at(&k, "branch"), String::new());
        // (the project the session's work is on, as the desk has it: said to a session that goes on beside it. Where
        // its work is now: what it said since the record was last gone through counts)
        let project = if beside {
            self.matters
                .get()
                .and_then(|m| {
                    let record = m.record();
                    let _ = record.index_one(kid, None);
                    record.of_sessions().ok()
                })
                .and_then(|of| of.get(kid).map(|m| py::text(py::get(m, "title"))))
                .filter(|t| !t.is_empty())
        } else {
            None
        };
        let first = if beside {
            let open = self.kept_live(kid).is_some();
            let (zh, en) = match (open, name.is_empty()) {
                (true, false) => (
                    format!("它还开着，在 amail 上叫 {name}，有要问它的可以发消息"),
                    format!(
                        "it is still open, on amail as {name}: what you need to ask it, send it"
                    ),
                ),
                (true, true) => ("它还开着".to_string(), "it is still open".to_string()),
                (false, _) => ("它已经停了".to_string(), "it has stopped".to_string()),
            };
            w(
                &format!(
                    "你来接着做另一条会话在做的事。那条会话由 {was} 在做，{zh}；你是在同一个目录里新开的一条会话。下面是交接说明；要细节时读{record_zh}：{f}"
                ),
                &format!(
                    "You go on with what another session was doing. That session was done by {was}; {en}. You are a new session in the same folder. Below is the handover; for detail, read the {record_en}: {f}"
                ),
            )
        } else {
            w(
                &format!(
                    "你来接手一条进行中的会话，之前由 {was} 在做。下面是交接说明；要细节时读{record_zh}：{f}"
                ),
                &format!(
                    "You are taking on a session under way, so far done by {was}. Below is the handover; for detail, read the {record_en}: {f}"
                ),
            )
        };
        let (for_zh, for_en) = if beside {
            ("那条会话在做的事", "What that session is for")
        } else {
            ("这条会话在做的事", "What this session is for")
        };
        let mut out = vec![
            first,
            w(
                &format!(
                    "{for_zh}：{}",
                    if title.is_empty() {
                        "（没有名字）"
                    } else {
                        title
                    }
                ),
                &format!(
                    "{for_en}: {}",
                    if title.is_empty() {
                        "(not named)"
                    } else {
                        title
                    }
                ),
            ),
            w(
                &format!("目录：{at_folder}"),
                &format!("Folder: {at_folder}"),
            ) + &(if branch.is_empty() {
                nothing.clone()
            } else {
                w(&format!("，分支 {branch}"), &format!(", branch {branch}"))
            }) + &(if dirty == 0 {
                nothing
            } else {
                w(
                    &format!("，有 {dirty} 个文件还没提交"),
                    &format!(", {dirty} file(s) not committed"),
                )
            }),
        ];
        if let Some(p) = &project {
            out.push(w(&format!("项目：{p}"), &format!("Project: {p}")));
        }
        let or_dash = |t: &Obj, key: &str| {
            if has(t, key) {
                py::py_str(at(t, key))
            } else {
                "—".to_string()
            }
        };
        for t in tasks {
            let (title, now, next) = (
                py::py_str(at(t, "title")),
                or_dash(t, "now"),
                or_dash(t, "next"),
            );
            out.push(w(
                &format!("任务「{title}」：现状 {now}；接着做 {next}"),
                &format!("Task “{title}”: now {now}; next {next}"),
            ));
        }
        if !topics.is_empty() {
            out.push(w("已经定下的事：", "Settled so far:"));
            for x in &topics {
                let why = if has(x, "why") {
                    format!("（{}）", py::py_str(at(x, "why")))
                } else {
                    String::new()
                };
                out.push(format!(
                    "- {}: {}{why}",
                    py::py_str(at(x, "topic")),
                    py::py_str(at(x, "now"))
                ));
            }
        }
        if !last.is_empty() {
            out.push(w(
                &format!("最近说过的话（更早的在{record_zh}里）："),
                &format!("The last of what was said (earlier words are in the {record_en}):"),
            ));
            out.extend(last);
        }
        if project.is_some() {
            out.push(w(
                "这个项目以前记下的事（做过什么、定过什么、踩过的坑）可以查：amail find --here 关键词",
                "What was kept of this project before (what was done, settled, learned) can be looked up: amail find --here WORDS",
            ));
        }
        let words = py::strip(words);
        let next = if words.is_empty() {
            w(
                &format!("先读{record_zh}里和现状有关的部分，再说你打算怎么接着做，等用户确认。"),
                &format!(
                    "read what bears on where things stand in the {record_en}, then say how you mean to go on, and wait for the person to confirm."
                ),
            )
        } else {
            words.to_string()
        };
        out.push(w("接下来：", "Next: ") + &next);
        Ok((out.join("\n"), f))
    }
}
