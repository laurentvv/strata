//! Deleted files of an NTFS volume: the records of its Master File Table that are no longer in use,
//! with the name they had, their folder, their size and the place their data still lies.
//! Reading only: nothing here writes to the volume. A recovered file is copied somewhere else.

use super::mft::{apply_fixups, filetime_to_unix, parse_runs, u16_at, u32_at, u64_at, FastScanError, Mft, ReadAt};
use super::{mft, Notice, Progress};
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const ATTR_STD_INFO: u32 = 0x10;
const ATTR_ATTRIBUTE_LIST: u32 = 0x20;
const ATTR_FILE_NAME: u32 = 0x30;
const ATTR_DATA: u32 = 0x80;
const ATTR_END: u32 = 0xFFFF_FFFF;
const FLAG_IN_USE: u16 = 0x0001;
const FLAG_DIR: u16 = 0x0002;
const ROOT_RECORD: u64 = 5;
const BITMAP_RECORD: u64 = 6;
const RECORD_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;

/// Most deleted files kept from one volume, and most pieces of data for one of them: a corrupt table
/// must not exhaust memory.
pub const MAX_DELETED: usize = 200_000;
const MAX_RUNS: usize = 4096;
/// Folder levels walked to rebuild one path.
const MAX_DEPTH: usize = 256;
const CHUNK: usize = 4 << 20;

/// One deleted file, as its record in the Master File Table still describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct DeletedFile {
    /// Record number in the table, and the sequence number that tells whether it was reused since.
    pub record: u64,
    pub sequence: u16,
    pub parent: u64,
    pub parent_sequence: u16,
    pub name: String,
    /// Folders that held the file, from the root of the volume; a leading `…` when the chain is broken.
    pub folder: String,
    pub size: u64,
    pub modified: i64,
    pub data: DeletedData,
    pub state: DataState,
}

/// Where the data of a deleted file is.
#[derive(Debug, Clone, PartialEq)]
pub enum DeletedData {
    /// Small enough to be stored in the record itself: the bytes are here.
    Resident(Vec<u8>),
    /// Pieces of the file in file order; a hole (zeros) has no place on the volume.
    Extents(Vec<Piece>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    /// Offset in the file.
    pub at: u64,
    /// Offset on the volume; `None` for a hole.
    pub offset: Option<u64>,
    pub len: u64,
}

/// What the allocation bitmap of the volume says about the clusters of a deleted file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataState {
    /// The bitmap could not be read.
    Unknown,
    /// No cluster has been given to another file since: the data should still be there (a solid-state
    /// drive may have erased it anyway).
    Free,
    /// Some clusters hold another file now.
    PartlyReused,
    /// Every cluster is in use again.
    Reused,
}

/// What the first bytes of a record say, once its fixups are undone.
struct Head {
    sequence: u16,
    flags: u16,
    base: u64,
    used: usize,
    first: usize,
}

fn head(buf: &mut [u8], rs: usize) -> Option<Head> {
    apply_fixups(buf, rs)?;
    let sequence = u16_at(buf, 0x10)?;
    let used = (u32_at(buf, 0x18)? as usize).min(rs);
    let first = u16_at(buf, 0x14)? as usize;
    if sequence == 0 || first < 0x30 || first > used || first % 8 != 0 {
        return None;
    }
    Some(Head { sequence, flags: u16_at(buf, 0x16)?, base: u64_at(buf, 0x20)? & RECORD_MASK, used, first })
}

/// Walk the attributes of a record: `visit` returns `false` to stop, and nothing may then be taken
/// from the record. `false` when an attribute is malformed or the list is not terminated.
fn attributes<'a>(buf: &'a [u8], head: &Head, mut visit: impl FnMut(&'a [u8], u32, bool) -> bool) -> bool {
    let mut off = head.first;
    while off + 8 <= head.used {
        let (Some(ty), Some(len)) = (u32_at(buf, off), u32_at(buf, off + 4)) else { return false };
        if ty == ATTR_END {
            return true;
        }
        let len = len as usize;
        if len < 16 || off.checked_add(len).is_none_or(|end| end > head.used) {
            return false;
        }
        let attr = &buf[off..off + len];
        if !visit(attr, ty, attr[8] == 0) {
            return false;
        }
        off += len;
    }
    false
}

/// Value of a resident attribute.
fn value(attr: &[u8]) -> Option<&[u8]> {
    let at = u16_at(attr, 0x14)? as usize;
    let len = u32_at(attr, 0x10)? as usize;
    if at < 0x18 {
        return None;
    }
    attr.get(at..at + len)
}

/// Parent reference, name and namespace rank of a `$FILE_NAME` attribute: Win32 names (1, 3) first.
fn file_name(attr: &[u8]) -> Option<(u8, u64, String)> {
    let c = value(attr)?;
    if c.len() < 0x42 {
        return None;
    }
    let n = *c.get(0x40)? as usize;
    let ns = *c.get(0x41)?;
    if n == 0 || ns > 3 {
        return None;
    }
    let raw = c.get(0x42..0x42 + n * 2)?;
    let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|p| u16::from_le_bytes(*p)).collect();
    let name = String::from_utf16(&units).ok()?;
    if name.is_empty() || name.chars().any(|ch| ch.is_control() || matches!(ch, '/' | '\\')) || matches!(name.as_str(), "." | "..") {
        return None;
    }
    Some((match ns { 1 | 3 => 3, 0 => 2, _ => 1 }, u64_at(c, 0)?, name))
}

/// The best name met so far in a record.
fn better(best: &mut Option<(u8, u64, String)>, found: (u8, u64, String)) {
    if best.as_ref().is_none_or(|b| found.0 > b.0) {
        *best = Some(found);
    }
}

/// A folder as its record names it, to rebuild the path of a deleted file.
#[derive(Debug, Clone)]
struct Folder {
    sequence: u16,
    /// The folder is deleted too.
    free: bool,
    parent: u64,
    parent_sequence: u16,
    name: String,
}

fn folder(buf: &[u8], head: &Head) -> Option<Folder> {
    let mut best: Option<(u8, u64, String)> = None;
    if !attributes(buf, head, |attr, ty, resident| {
        if ty == ATTR_FILE_NAME && resident {
            if let Some(found) = file_name(attr) {
                better(&mut best, found);
            }
        }
        true
    }) {
        return None;
    }
    let (_, parent, name) = best?;
    Some(Folder { sequence: head.sequence, free: head.flags & FLAG_IN_USE == 0, parent: parent & RECORD_MASK, parent_sequence: (parent >> 48) as u16, name })
}

/// The pieces of an uncompressed, non-sparse, fully initialised unnamed `$DATA`, or `None` when the
/// data cannot be copied exactly as stored.
fn data_pieces(attr: &[u8], mft: &Mft) -> Option<(u64, Vec<Piece>)> {
    if attr.len() < 0x40 || u16_at(attr, 12)? != 0 || u64_at(attr, 0x10)? != 0 {
        return None;
    }
    let size = u64_at(attr, 0x30)?;
    // Windows clears the size of the initialised data when a file is deleted: nothing is left of
    // whether the tail of the file was ever written. A size in between is something else.
    let initialised = u64_at(attr, 0x38)?;
    if size == 0 || (initialised != 0 && initialised != size) {
        return None;
    }
    let runs = parse_runs(attr.get(u16_at(attr, 0x20)? as usize..)?);
    if runs.is_empty() || runs.len() > MAX_RUNS {
        return None;
    }
    let mut pieces = Vec::new();
    let mut end = 0u64;
    for run in runs {
        let len = run.len.checked_mul(mft.cluster)?;
        let offset = match run.lcn {
            None => None,
            Some(lcn) => {
                if lcn.checked_add(run.len)? > mft.clusters {
                    return None;
                }
                Some(lcn.checked_mul(mft.cluster)?)
            }
        };
        if len == 0 {
            return None;
        }
        pieces.push(Piece { at: end, offset, len });
        end = end.checked_add(len)?;
    }
    // A file is not larger than the volume it lies on, and its size never exceeds its extents.
    if end > mft.bytes {
        return None;
    }
    // The last cluster of a file may be only partly used: nothing past its size is copied.
    let slack = end.checked_sub(size)?;
    let last = pieces.last_mut()?;
    if slack >= last.len {
        return None;
    }
    last.len -= slack;
    Some((size, pieces))
}

/// The deleted file a record still describes: `None` for anything else (in use, a folder, an
/// extension record, compressed or sparse data, data held through an attribute list).
fn deleted(buf: &[u8], mft: &Mft, head: Head) -> Option<DeletedFile> {
    if head.flags != 0 || head.base != 0 {
        return None;
    }
    let (mut modified, mut best, mut resident, mut extents) = (0i64, None, None, None);
    if !attributes(buf, &head, |attr, ty, is_resident| {
        match ty {
            ATTR_ATTRIBUTE_LIST => return false,
            ATTR_STD_INFO if is_resident => modified = value(attr).and_then(|c| u64_at(c, 8)).map_or(0, filetime_to_unix),
            ATTR_FILE_NAME if is_resident => {
                if let Some(found) = file_name(attr) {
                    better(&mut best, found);
                }
            }
            ATTR_DATA if attr[9] == 0 => {
                if resident.is_some() || extents.is_some() {
                    return false;
                }
                if is_resident {
                    let Some(c) = value(attr) else { return false };
                    if c.is_empty() {
                        return false;
                    }
                    resident = Some(c.to_vec());
                } else {
                    extents = data_pieces(attr, mft);
                }
            }
            _ => {}
        }
        true
    }) {
        return None;
    }
    let (_, parent, name) = best?;
    let (size, data) = match (resident, extents) {
        (Some(bytes), None) => (bytes.len() as u64, DeletedData::Resident(bytes)),
        (None, Some((size, pieces))) => (size, DeletedData::Extents(pieces)),
        _ => return None,
    };
    Some(DeletedFile {
        record: 0,
        sequence: head.sequence,
        parent: parent & RECORD_MASK,
        parent_sequence: (parent >> 48) as u16,
        name,
        folder: String::new(),
        size,
        modified,
        data,
        state: DataState::Unknown,
    })
}

/// The allocation bitmap of the volume (`$Bitmap`, record 6): bit n set means cluster n is in use.
fn read_bitmap<V: ReadAt + ?Sized>(vol: &mut V, mft: &Mft) -> Option<Vec<u8>> {
    let mut buf = mft.read_record(vol, BITMAP_RECORD).ok()??;
    let rec = mft::parse_record(&mut buf, mft.record_size, true)?;
    let size = rec.size?;
    if size == 0 || size > 256 << 20 {
        return None;
    }
    // The volume serves whole sectors only: the bitmap is read padded to its reading unit, then cut.
    let unit = mft.unit as u64;
    let padded = size.div_ceil(unit) * unit;
    let mut data = vec![0u8; padded as usize];
    let mut done = 0u64;
    for run in rec.runs {
        let Some(lcn) = run.lcn else { continue };
        let take = run.len.checked_mul(mft.cluster)?.min(padded - done);
        if take == 0 {
            continue;
        }
        vol.read_at(lcn.checked_mul(mft.cluster)?, &mut data[done as usize..(done + take) as usize]).ok()?;
        done += take;
    }
    if done < size {
        return None;
    }
    data.truncate(size as usize);
    Some(data)
}

/// Place the pieces of a file against the bitmap.
fn data_state(pieces: &[Piece], bitmap: Option<&[u8]>, cluster: u64) -> DataState {
    let Some(bitmap) = bitmap else { return DataState::Unknown };
    let (mut stored, mut used) = (0u64, 0u64);
    for piece in pieces {
        let Some(offset) = piece.offset else { continue };
        for lcn in offset / cluster..(offset + piece.len - 1) / cluster + 1 {
            let Some(byte) = bitmap.get((lcn / 8) as usize) else { return DataState::Unknown };
            stored += 1;
            used += u64::from(byte >> (lcn % 8) & 1);
        }
    }
    match (stored, used) {
        (0, _) => DataState::Unknown,
        (_, 0) => DataState::Free,
        (s, u) if s == u => DataState::Reused,
        _ => DataState::PartlyReused,
    }
}

/// Folders that held the file, from the root of the volume. A folder record that was reused since
/// stops the walk: what could be rebuilt is kept, behind a leading `…`.
fn folder_path(file: &DeletedFile, folders: &HashMap<u64, Folder>) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let (mut record, mut sequence) = (file.parent, file.parent_sequence);
    let mut complete = false;
    for _ in 0..MAX_DEPTH {
        if record == ROOT_RECORD {
            complete = true;
            break;
        }
        let Some(f) = folders.get(&record) else { break };
        // Deleting a folder adds one to the sequence number of its record; the reference kept by the
        // file still names that folder as long as the record stays free.
        let same = f.sequence == sequence || (f.free && f.sequence == sequence.wrapping_add(1));
        if !same {
            break;
        }
        parts.push(&f.name);
        (record, sequence) = (f.parent, f.parent_sequence);
    }
    parts.reverse();
    let mut path = parts.join("\\");
    if !complete {
        path.insert(0, '…');
    }
    path
}

/// What the search for deleted files found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeletedScan {
    pub files: Vec<DeletedFile>,
    /// `files` was cut at `MAX_DELETED`: the volume holds more deleted files than listed.
    pub truncated: bool,
    /// The allocation bitmap could be read: the states of the data are known.
    pub bitmap: bool,
    pub records: u64,
    pub cancelled: bool,
    pub elapsed: Duration,
}

/// Look for the deleted files of a volume whose Master File Table `mft` describes. `progress` counts
/// the deleted files found in `files` and the records read in `dirs`.
pub fn scan_deleted<V: ReadAt + ?Sized>(vol: &mut V, mft: &Mft, progress: &Progress, cancel: &AtomicBool) -> io::Result<DeletedScan> {
    scan_deleted_up_to(vol, mft, progress, cancel, MAX_DELETED)
}

fn scan_deleted_up_to<V: ReadAt + ?Sized>(vol: &mut V, mft: &Mft, progress: &Progress, cancel: &AtomicBool, limit: usize) -> io::Result<DeletedScan> {
    let start = Instant::now();
    let bitmap = read_bitmap(vol, mft);
    let (mut files, mut folders) = (Vec::new(), HashMap::new());
    let mut scan = DeletedScan { bitmap: bitmap.is_some(), ..Default::default() };
    let (rs, total) = (mft.record_size, mft.total_records as u64);
    let mut seen = 0u64;
    let mut chunk_buf = vec![0u8; CHUNK];
    'outer: for run in &mft.runs {
        let bytes = run.len.checked_mul(mft.cluster).filter(|b| b.is_multiple_of(rs as u64)).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "an MFT extent of an odd size"))?;
        let Some(lcn) = run.lcn else {
            seen = (seen + bytes / rs as u64).min(total);
            continue;
        };
        let mut done = 0u64;
        while done < bytes {
            if cancel.load(Ordering::Relaxed) {
                scan.cancelled = true;
                break 'outer;
            }
            let n = (bytes - done).min(CHUNK as u64) as usize;
            let at = lcn.checked_mul(mft.cluster).and_then(|at| at.checked_add(done)).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "an MFT extent outside the volume"))?;
            vol.read_at(at, &mut chunk_buf[..n])?;
            for (k, rec) in chunk_buf[..n].chunks_exact_mut(rs).enumerate() {
                let number = seen + k as u64;
                if number >= total {
                    break;
                }
                // Most free records are empty or stale: a record that is not one costs nothing more.
                if !rec.starts_with(b"FILE") || u32_at(rec, 0x2C) != Some(number as u32) {
                    continue;
                }
                let Some(head) = head(rec, rs) else { continue };
                if head.flags & FLAG_DIR != 0 {
                    if let Some(f) = folder(rec, &head) {
                        folders.insert(number, f);
                    }
                } else if head.flags == 0 && head.base == 0 {
                    if let Some(mut file) = deleted(rec, mft, head) {
                        if files.len() >= limit {
                            scan.truncated = true;
                            seen = number;
                            break 'outer;
                        }
                        file.record = number;
                        files.push(file);
                    }
                }
            }
            seen = (seen + n as u64 / rs as u64).min(total);
            done += n as u64;
            progress.files.store(files.len() as u64, Ordering::Relaxed);
            progress.dirs.store(seen, Ordering::Relaxed);
        }
    }
    scan.records = seen;
    for file in &mut files {
        file.state = match &file.data {
            DeletedData::Extents(pieces) => data_state(pieces, bitmap.as_deref(), mft.cluster),
            DeletedData::Resident(_) => DataState::Free,
        };
        file.folder = folder_path(file, &folders);
    }
    scan.files = files;
    scan.elapsed = start.elapsed();
    Ok(scan)
}

/// What came out of recovering one deleted file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recovered {
    pub record: u64,
    pub size: u64,
    /// Everything read was zeros: erased by the drive, or overwritten with zeros.
    pub zero_filled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoverError {
    /// The record is in use again or changed: nothing was written.
    Reused,
    /// Reading the volume failed there.
    Unreadable(String),
    /// Writing the destination failed.
    Write(String),
    Cancelled,
}

impl std::fmt::Display for RecoverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecoverError::Reused => write!(f, "the record was reused by another file"),
            RecoverError::Unreadable(what) => write!(f, "unreadable: {what}"),
            RecoverError::Write(what) => write!(f, "cannot write: {what}"),
            RecoverError::Cancelled => write!(f, "cancelled"),
        }
    }
}

fn write_zeros<W: Write + ?Sized>(out: &mut W, mut len: u64) -> Result<(), RecoverError> {
    let zeros = vec![0u8; CHUNK];
    while len > 0 {
        let n = len.min(CHUNK as u64) as usize;
        out.write_all(&zeros[..n]).map_err(|e| RecoverError::Write(e.to_string()))?;
        len -= n as u64;
    }
    Ok(())
}

/// Bytes written so far, and how many of them were zeros.
#[derive(Default)]
struct Tally {
    written: u64,
    zeros: u64,
}

impl Tally {
    fn put<W: Write + ?Sized>(&mut self, out: &mut W, data: &[u8]) -> Result<(), RecoverError> {
        out.write_all(data).map_err(|e| RecoverError::Write(e.to_string()))?;
        self.written += data.len() as u64;
        self.zeros += data.iter().filter(|&&b| b == 0).count() as u64;
        Ok(())
    }

    fn hole<W: Write + ?Sized>(&mut self, out: &mut W, len: u64) -> Result<(), RecoverError> {
        write_zeros(out, len)?;
        self.written += len;
        self.zeros += len;
        Ok(())
    }
}

/// Copy the data of a deleted file to `out`, after reading its record again: a record reused since
/// the scan gives `Reused` and nothing is written.
pub fn recover<V: ReadAt + ?Sized, W: Write + ?Sized>(vol: &mut V, mft: &Mft, file: &DeletedFile, out: &mut W, cancel: &AtomicBool) -> Result<Recovered, RecoverError> {
    let unreadable = |e: std::io::Error| RecoverError::Unreadable(e.to_string());
    let mut buf = mft.read_record(vol, file.record).map_err(unreadable)?.ok_or(RecoverError::Reused)?;
    let head = head(&mut buf, mft.record_size).ok_or(RecoverError::Reused)?;
    let now = deleted(&buf, mft, head).ok_or(RecoverError::Reused)?;
    if now.sequence != file.sequence || now.size != file.size {
        return Err(RecoverError::Reused);
    }
    let mut tally = Tally::default();
    match &now.data {
        DeletedData::Resident(bytes) => tally.put(out, bytes)?,
        DeletedData::Extents(pieces) => {
            // The volume serves whole sectors only: the end of a piece is read padded to one.
            let sector = mft.sector as u64;
            let mut chunk = vec![0u8; CHUNK + mft.sector];
            for piece in pieces {
                if cancel.load(Ordering::Relaxed) {
                    return Err(RecoverError::Cancelled);
                }
                let Some(offset) = piece.offset else {
                    tally.hole(out, piece.len)?;
                    continue;
                };
                let mut done = 0u64;
                while done < piece.len {
                    let want = (piece.len - done).min(CHUNK as u64);
                    let fetch = want.div_ceil(sector) * sector;
                    vol.read_at(offset + done, &mut chunk[..fetch as usize]).map_err(unreadable)?;
                    tally.put(out, &chunk[..want as usize])?;
                    done += want;
                }
            }
        }
    }
    if tally.written != now.size {
        return Err(RecoverError::Unreadable("the record describes a different size".into()));
    }
    Ok(Recovered { record: file.record, size: tally.written, zero_filled: tally.written >= 512 && tally.zeros == tally.written })
}

/// `CON`, `NUL`, `COM1`... (also with superscript digits), recognised before the first dot.
fn reserved(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    let numbered = |prefix: &str| upper.strip_prefix(prefix).is_some_and(|d| matches!(d, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"));
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
}

/// A name Windows gives a new file: invalid characters and reserved device names are made safe,
/// trailing dots and spaces are dropped, and it is cut to 255 UTF-16 units.
pub fn safe_name(name: &str) -> String {
    let mut out: String = name.chars().map(|c| if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') { '_' } else { c }).collect();
    if reserved(out.split('.').next().unwrap_or("")) {
        out.insert(0, '_');
    }
    let mut units = 0usize;
    out = out
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= 255
        })
        .collect();
    while out.ends_with(['.', ' ']) {
        out.pop();
    }
    if out.is_empty() {
        out.push('_');
    }
    out
}

/// Path of `name` under `dir`, with " (n)" before its extension while something is already there.
pub fn unused_path(dir: &Path, name: &str, exists: &impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(name);
    if !exists(&first) {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    (2..=99_999).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !exists(p)).unwrap_or_else(|| {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        dir.join(format!("{stem} ({}-{nanos}){ext}", std::process::id()))
    })
}

/// Relative path of a recovered file under the destination folder: the folders it had, made of safe
/// names (a broken chain gives `_lost_` on top), then a safe name of its own that is not taken.
pub fn target_path(file: &DeletedFile, exists: &impl Fn(&Path) -> bool) -> PathBuf {
    let top = if file.folder.starts_with('…') { PathBuf::from("_lost_") } else { PathBuf::new() };
    let dir = file.folder.trim_start_matches('…').split('\\').filter(|p| !p.is_empty()).fold(top, |d, p| d.join(safe_name(p)));
    unused_path(&dir, &safe_name(&file.name), exists)
}

/// `Err` text when `dest` lies on the volume of `root`: recovered data must never be written on the
/// drive it is read from.
pub fn destination_problem(root: &Path, dest: &Path) -> Result<(), String> {
    if let (Some(a), Some(b)) = (volume_id(root), volume_id(dest)) {
        if a == b {
            return Err("the destination is on the drive being read: recovering there could overwrite the very files to recover; choose a folder on another drive".into());
        }
    }
    Ok(())
}

/// Name of the volume a path is on, from the nearest of its folders that exists.
fn volume_id(path: &Path) -> Option<String> {
    let mut current = path.to_path_buf();
    loop {
        if let Ok(canonical) = std::fs::canonicalize(&current) {
            let text = canonical.to_string_lossy().into_owned();
            let parts: Vec<&str> = text.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
            // `\\?\Volume{…}\folder`, `\\?\C:\folder`, or the first folder of a plain path.
            return match parts.as_slice() {
                ["?", volume, ..] => Some((*volume).to_string()),
                [first, ..] => Some((*first).to_string()),
                _ => None,
            };
        }
        if !current.pop() {
            return None;
        }
    }
}

/// Where recovered files are written.
pub trait Sink {
    /// A file (or folder) is already there.
    fn exists(&self, path: &Path) -> bool;
    /// Create a new file, never over one that exists, and hand out a writer for it.
    fn create(&mut self, path: &Path) -> io::Result<Box<dyn Write>>;
    /// Remove a file that was started and must not stay (its record was reused: nothing was written).
    fn remove(&mut self, path: &Path);
    /// Give a recovered file the date it had.
    fn set_modified(&mut self, path: &Path, modified: i64);
}

/// Recovered files go to a folder of the real file system, each as a new file.
pub struct FolderSink {
    pub root: PathBuf,
}

impl Sink for FolderSink {
    fn exists(&self, path: &Path) -> bool {
        self.root.join(path).exists()
    }

    fn create(&mut self, path: &Path) -> io::Result<Box<dyn Write>> {
        let full = self.root.join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&full)?;
        Ok(Box::new(file))
    }

    fn remove(&mut self, path: &Path) {
        let _ = std::fs::remove_file(self.root.join(path));
    }

    fn set_modified(&mut self, path: &Path, modified: i64) {
        use std::time::{Duration, SystemTime};
        if let Ok(file) = std::fs::OpenOptions::new().write(true).open(self.root.join(path)) {
            if modified > 0 {
                let at = SystemTime::UNIX_EPOCH + Duration::from_secs(modified as u64);
                let _ = file.set_times(std::fs::FileTimes::new().set_modified(at));
            }
        }
    }
}

/// One recovered file, with its path under the destination folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoverSummary {
    pub recovered: usize,
    /// Recovered files that came out as zeros only.
    pub zero_filled: usize,
    /// Records reused since the search: nothing was written for them.
    pub reused: usize,
    pub failed: usize,
    pub bytes: u64,
    pub cancelled: bool,
}

/// Copy deleted files to `sink`. Each file is reported as it ends, with its path; `progress` counts
/// the files done in `files` and the bytes written in `bytes`.
pub fn recover_all<V: ReadAt + ?Sized, S: Sink + ?Sized>(vol: &mut V, mft: &Mft, files: &[DeletedFile], sink: &mut S, progress: &Progress, cancel: &AtomicBool, mut report: impl FnMut(PathBuf, Result<Recovered, RecoverError>)) -> RecoverSummary {
    let mut summary = RecoverSummary { recovered: 0, zero_filled: 0, reused: 0, failed: 0, bytes: 0, cancelled: false };
    for file in files {
        if cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            break;
        }
        let path = target_path(file, &|p| sink.exists(p));
        let outcome = match sink.create(&path) {
            Err(e) => Err(RecoverError::Write(e.to_string())),
            Ok(mut out) => recover(vol, mft, file, out.as_mut(), cancel),
        };
        match &outcome {
            Ok(recovered) => {
                summary.recovered += 1;
                summary.bytes += recovered.size;
                summary.zero_filled += usize::from(recovered.zero_filled);
                sink.set_modified(&path, file.modified);
            }
            Err(RecoverError::Reused) => {
                summary.reused += 1;
                sink.remove(&path);
            }
            Err(_) => summary.failed += 1,
        }
        progress.files.fetch_add(1, Ordering::Relaxed);
        progress.bytes.store(summary.bytes, Ordering::Relaxed);
        report(path, outcome);
    }
    summary
}

/// The deleted files of the drive of `root`, read on the calling thread.
pub fn list_deleted(root: &Path, progress: &Progress, cancel: &AtomicBool) -> Result<DeletedScan, FastScanError> {
    #[cfg(windows)]
    {
        let mut volume = mft::Volume::open(root)?;
        let mft = volume.mft.clone();
        scan_deleted(&mut volume, &mft, progress, cancel).map_err(|e| FastScanError::Volume(format!("reading the Master File Table: {e}")))
    }
    #[cfg(not(windows))]
    {
        let _ = (root, progress, cancel);
        Err(mft::FastScanError::OnlyWindows)
    }
}

/// Copy `files` of the drive of `root` to `dest`, on the calling thread, reporting each one.
pub fn copy_deleted(
    root: &Path,
    files: &[DeletedFile],
    dest: &Path,
    progress: &Progress,
    cancel: &AtomicBool,
    report: impl FnMut(PathBuf, Result<Recovered, RecoverError>),
) -> Result<RecoverSummary, FastScanError> {
    #[cfg(windows)]
    {
        let mut volume = mft::Volume::open(root)?;
        let mft = volume.mft.clone();
        let mut sink = FolderSink { root: dest.to_path_buf() };
        Ok(recover_all(&mut volume, &mft, files, &mut sink, progress, cancel, report))
    }
    #[cfg(not(windows))]
    {
        let _ = (root, files, dest, progress, cancel, report);
        Err(mft::FastScanError::OnlyWindows)
    }
}

/// A message of the search for deleted files.
pub enum DeletedMsg {
    Done(Box<DeletedScan>),
    /// The drive could not be read (not elevated, not a whole drive, not NTFS...).
    Refused(Notice),
    /// The search stopped on an internal error, already written to the crash log.
    Failed(String),
}

/// Handle to a running search.
pub struct DeletedHandle {
    pub progress: Arc<Progress>,
    pub cancel: Arc<AtomicBool>,
    pub rx: crossbeam_channel::Receiver<DeletedMsg>,
}

/// Look for the deleted files of a whole drive on a worker thread (administrator rights needed).
pub fn spawn_deleted(root: &Path) -> DeletedHandle {
    let (tx, rx) = crossbeam_channel::bounded(1);
    let progress = Arc::new(Progress::default());
    let cancel = Arc::new(AtomicBool::new(false));
    let root = root.to_path_buf();
    let (p, c) = (progress.clone(), cancel.clone());
    std::thread::spawn(move || {
        // The view waits for this answer: a worker that panics must still give one.
        let _ = tx.send(crate::diag::guarded(|| run_deleted(&root, &p, &c)).unwrap_or_else(DeletedMsg::Failed));
    });
    DeletedHandle { progress, cancel, rx }
}

fn run_deleted(root: &Path, progress: &Progress, cancel: &AtomicBool) -> DeletedMsg {
    match list_deleted(root, progress, cancel) {
        Ok(scan) => DeletedMsg::Done(Box::new(scan)),
        Err(e) => DeletedMsg::Refused(Notice::FastScan(e)),
    }
}

/// A message of a recovery.
pub enum RecoverMsg {
    /// One file was written (or refused): its path under the destination folder and what came out.
    Item(PathBuf, Result<Recovered, RecoverError>),
    Done(Box<RecoverSummary>),
    /// The drive could not be read.
    Refused(Notice),
    /// The recovery stopped on an internal error, already written to the crash log.
    Failed(String),
}

/// Handle to a running recovery.
pub struct RecoverHandle {
    pub progress: Arc<Progress>,
    pub cancel: Arc<AtomicBool>,
    pub rx: crossbeam_channel::Receiver<RecoverMsg>,
}

/// Copy `files` (found on the drive of `root`) under `dest` on a worker thread. [`destination_problem`]
/// must have said that `dest` is on another volume.
pub fn spawn_recover(root: &Path, files: Vec<DeletedFile>, dest: PathBuf) -> RecoverHandle {
    let (tx, rx) = crossbeam_channel::bounded(64);
    let progress = Arc::new(Progress::default());
    let cancel = Arc::new(AtomicBool::new(false));
    let root = root.to_path_buf();
    let (p, c) = (progress.clone(), cancel.clone());
    std::thread::spawn(move || {
        // The view waits for this answer: a worker that panics must still give one.
        let _ = tx.send(crate::diag::guarded(|| run_recover(&root, &files, &dest, &p, &c, &tx)).unwrap_or_else(RecoverMsg::Failed));
    });
    RecoverHandle { progress, cancel, rx }
}

fn run_recover(root: &Path, files: &[DeletedFile], dest: &Path, progress: &Progress, cancel: &AtomicBool, tx: &crossbeam_channel::Sender<RecoverMsg>) -> RecoverMsg {
    let report = |path, outcome| {
        let _ = tx.send(RecoverMsg::Item(path, outcome));
    };
    match copy_deleted(root, files, dest, progress, cancel, report) {
        Ok(summary) => RecoverMsg::Done(Box::new(summary)),
        Err(e) => RecoverMsg::Refused(Notice::FastScan(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::io::Write;
    use std::rc::Rc;

    use DataState::*;
    use DeletedData::*;

    const RS: usize = 1024;
    const CLUSTER: u64 = 512;
    const VOLUME_BYTES: u64 = 512 * CLUSTER;
    const MTIME: i64 = 1_700_000_000;
    static NO_CANCEL: AtomicBool = AtomicBool::new(false);

    fn attr_resident(ty: u32, content: &[u8]) -> Vec<u8> {
        let len = (24 + content.len()).div_ceil(8) * 8;
        let mut a = vec![0u8; len];
        a[0..4].copy_from_slice(&ty.to_le_bytes());
        a[4..8].copy_from_slice(&(len as u32).to_le_bytes());
        a[16..20].copy_from_slice(&(content.len() as u32).to_le_bytes());
        a[20..22].copy_from_slice(&24u16.to_le_bytes());
        a[24..24 + content.len()].copy_from_slice(content);
        a
    }

    fn std_info(unix: i64) -> Vec<u8> {
        let mut c = vec![0u8; 72];
        c[8..16].copy_from_slice(&((unix + 11_644_473_600) as u64 * 10_000_000).to_le_bytes());
        attr_resident(ATTR_STD_INFO, &c)
    }

    /// A `$FILE_NAME` whose parent reference carries a sequence number, as on a volume.
    fn file_name(parent: u64, sequence: u16, name: &str, ns: u8) -> Vec<u8> {
        let u: Vec<u16> = name.encode_utf16().collect();
        let mut c = vec![0u8; 0x42 + u.len() * 2];
        c[0..8].copy_from_slice(&(parent | ((sequence as u64) << 48)).to_le_bytes());
        c[0x40] = u.len() as u8;
        c[0x41] = ns;
        for (i, w) in u.iter().enumerate() {
            c[0x42 + 2 * i..0x44 + 2 * i].copy_from_slice(&w.to_le_bytes());
        }
        attr_resident(ATTR_FILE_NAME, &c)
    }

    /// Unnamed non-resident `$DATA` of `size` bytes in `runs`, as a deleted file has it: Windows
    /// clears the size of its initialised data.
    fn data(size: u64, runs: &[u8]) -> Vec<u8> {
        data_flagged(0, size, runs)
    }

    /// The same in a file that is still in use: fully initialised.
    fn data_alive(size: u64, runs: &[u8]) -> Vec<u8> {
        let mut a = data(size, runs);
        a[0x38..0x40].copy_from_slice(&size.to_le_bytes());
        a
    }

    fn data_flagged(flags: u16, size: u64, runs: &[u8]) -> Vec<u8> {
        let len = (0x40 + runs.len()).div_ceil(8) * 8;
        let mut a = vec![0u8; len];
        a[0..4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        a[4..8].copy_from_slice(&(len as u32).to_le_bytes());
        a[8] = 1;
        a[12..14].copy_from_slice(&flags.to_le_bytes());
        a[0x20..0x22].copy_from_slice(&0x40u16.to_le_bytes());
        a[0x28..0x30].copy_from_slice(&(size.div_ceil(CLUSTER) * CLUSTER).to_le_bytes());
        a[0x30..0x38].copy_from_slice(&size.to_le_bytes());
        a[0x38..0x40].copy_from_slice(&0u64.to_le_bytes());
        a[0x40..0x40 + runs.len()].copy_from_slice(runs);
        a
    }

    /// Build record `number` with a valid update sequence array (fixups applied "on disk").
    fn record(number: u32, sequence: u16, flags: u16, base: u64, attrs: Vec<Vec<u8>>) -> Vec<u8> {
        let mut r = vec![0u8; RS];
        r[0..4].copy_from_slice(b"FILE");
        r[4..6].copy_from_slice(&0x30u16.to_le_bytes());
        r[6..8].copy_from_slice(&3u16.to_le_bytes());
        r[0x10..0x12].copy_from_slice(&sequence.to_le_bytes());
        r[0x14..0x16].copy_from_slice(&0x38u16.to_le_bytes());
        r[0x16..0x18].copy_from_slice(&flags.to_le_bytes());
        r[0x20..0x28].copy_from_slice(&base.to_le_bytes());
        r[0x2C..0x30].copy_from_slice(&number.to_le_bytes());
        let mut off = 0x38;
        for a in attrs {
            r[off..off + a.len()].copy_from_slice(&a);
            off += a.len();
        }
        assert!(off + 8 <= RS, "test record overflows");
        r[off..off + 4].copy_from_slice(&ATTR_END.to_le_bytes());
        r[off + 4..off + 8].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        r[0x18..0x1C].copy_from_slice(&((off + 8) as u32).to_le_bytes());
        // fixups: the real last two bytes of each sector are stashed in the update sequence array
        let check = [0x34u8, 0x12];
        r[0x30..0x32].copy_from_slice(&check);
        for i in 1..3 {
            let end = i * 512;
            let (a, b) = (r[end - 2], r[end - 1]);
            r[0x30 + 2 * i] = a;
            r[0x30 + 2 * i + 1] = b;
            r[end - 2..end].copy_from_slice(&check);
        }
        r
    }

    /// The data of `notes.txt`: long enough to cross a sector end of its record.
    fn notes() -> Vec<u8> {
        (0..300).map(|i| (i * 7) as u8).collect()
    }

    /// A volume in memory: 512-byte sectors and clusters, 1 KB records, a Master File Table of 72
    /// records with a hole in its middle (records 32..39), a bitmap, and the clusters of deleted files.
    struct Image {
        bytes: Vec<u8>,
        mft: Mft,
    }

    impl ReadAt for Image {
        fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
            // Like a volume handle: whole sectors only, at sector boundaries.
            if !offset.is_multiple_of(512) || !buf.len().is_multiple_of(512) {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "a volume serves whole sectors only"));
            }
            let past = || io::Error::new(io::ErrorKind::UnexpectedEof, "past the image");
            let at = usize::try_from(offset).map_err(|_| past())?;
            let src = self.bytes.get(at..at + buf.len()).ok_or_else(past)?;
            buf.copy_from_slice(src);
            Ok(())
        }
    }

    fn image(records: &[(u64, Vec<u8>)], clusters: &[(u64, Vec<u8>)]) -> Image {
        let mut bytes = vec![0u8; VOLUME_BYTES as usize];
        bytes[3..11].copy_from_slice(b"NTFS    ");
        bytes[0x0B..0x0D].copy_from_slice(&512u16.to_le_bytes());
        bytes[0x0D] = 1;
        bytes[0x28..0x30].copy_from_slice(&(VOLUME_BYTES / 512).to_le_bytes());
        bytes[0x30..0x38].copy_from_slice(&8u64.to_le_bytes());
        bytes[0x40] = 0xF6;
        // $MFT: 64 clusters at 8 (records 0..31), a hole of 16 clusters, 64 clusters more (records 40..71).
        let mft_record = record(0, 1, 1, 0, vec![data_alive(72 * RS as u64, &[0x21, 0x40, 0x08, 0x00, 0x01, 0x10, 0x21, 0x40, 0x50, 0x00])]);
        let boot = mft::parse_boot(&bytes).unwrap();
        let mft = Mft::new(&boot, &mft::parse_record(&mut mft_record.clone(), RS, true).unwrap(), VOLUME_BYTES).unwrap();
        assert_eq!((mft.total_records, mft.record_offset(36)), (72, None), "the hole holds no record");
        let mut all = vec![(0, mft_record)];
        all.extend_from_slice(records);
        for (number, rec) in all {
            let at = mft.record_offset(number).expect("record in the table") as usize;
            bytes[at..at + RS].copy_from_slice(&rec);
        }
        for (lcn, content) in clusters {
            let at = (*lcn * CLUSTER) as usize;
            bytes[at..at + content.len()].copy_from_slice(content);
        }
        Image { bytes, mft }
    }

    /// Deleted files among living ones: `notes.txt` (resident data), `big.bin` (two extents, the last
    /// one given to another file since), `x.txt` in a deleted folder, `orphan.txt` whose folder is
    /// reused, `new.txt` in a deleted folder (its sequence grew by one, as Windows does), `old.txt`
    /// under a folder in use again, `zero.bin` after the hole of the table, `holey.bin` with a hole.
    fn a_volume() -> Image {
        let mut bitmap = vec![0u8; 128];
        for lcn in [0, 8, 71, 88, 151, 200, 340] {
            bitmap[lcn / 8] |= 1 << (lcn % 8);
        }
        let records = vec![
            (5, record(5, 5, 3, 0, vec![file_name(5, 5, ".", 3)])),
            (6, record(6, 6, 1, 0, vec![data_alive(128, &[0x21, 0x01, 0xC8, 0x00])])),
            (7, record(7, 4, 3, 0, vec![file_name(5, 5, "docs", 1)])),
            (8, record(8, 9, 0, 0, vec![std_info(MTIME), file_name(7, 4, "notes.txt", 1), attr_resident(ATTR_DATA, &notes())])),
            (9, record(9, 3, 0, 0, vec![std_info(MTIME), file_name(5, 5, "big.bin", 1), data(1200, &[0x21, 0x02, 0x2C, 0x01, 0x21, 0x01, 0x28, 0x00])])),
            (10, record(10, 7, 2, 0, vec![file_name(5, 5, "old", 1)])),
            (11, record(11, 2, 0, 0, vec![file_name(10, 7, "x.txt", 1), attr_resident(ATTR_DATA, b"x")])),
            (12, record(12, 5, 0, 0, vec![file_name(7, 99, "orphan.txt", 1), attr_resident(ATTR_DATA, b"o")])),
            (13, record(13, 2, 1, 0, vec![file_name(5, 5, "alive.txt", 1), attr_resident(ATTR_DATA, b"still here")])),
            (14, record(14, 2, 0, 0, vec![file_name(5, 5, "sparse.bin", 1), data_flagged(0x8000, 1200, &[0x21, 0x02, 0x2C, 0x01])])),
            (15, record(15, 2, 0, 0, vec![attr_resident(0x20, &[0u8; 32]), file_name(5, 5, "listed.bin", 1), attr_resident(ATTR_DATA, b"never")])),
            (16, record(16, 2, 0, 0, vec![file_name(5, 5, "packed.bin", 1), data_flagged(0x0001, 1200, &[0x21, 0x02, 0x2C, 0x01])])),
            (17, record(17, 3, 0, 9, vec![file_name(5, 5, "extra.bin", 1), attr_resident(ATTR_DATA, b"ext")])),
            (18, record(18, 2, 0, 0, vec![file_name(5, 5, "outside.bin", 1), data(1200, &[0x21, 0x02, 0x58, 0x02])])),
            (21, record(21, 5, 2, 0, vec![file_name(5, 5, "recent", 1)])),
            (22, record(22, 3, 0, 0, vec![file_name(21, 4, "new.txt", 1), attr_resident(ATTR_DATA, b"n")])),
            (23, record(23, 6, 3, 0, vec![file_name(5, 5, "back", 1)])),
            (24, record(24, 3, 0, 0, vec![file_name(23, 5, "old.txt", 1), attr_resident(ATTR_DATA, b"O")])),
            (48, record(48, 1, 0, 0, vec![file_name(5, 5, "zero.bin", 1), data(1024, &[0x21, 0x02, 0x68, 0x01])])),
            (49, record(49, 4, 0, 0, vec![file_name(5, 5, "holey.bin", 1), data(1024, &[0x01, 0x01, 0x21, 0x01, 0x72, 0x01])])),
        ];
        let data = vec![
            (200, bitmap),
            (300, vec![0xAA; 512]),
            (301, vec![0xBB; 512]),
            (340, (0..512).map(|i| i as u8).collect()),
            (360, vec![0; 512]),
            (361, vec![0; 512]),
            (370, vec![0xDD; 512]),
        ];
        image(&records, &data)
    }

    fn search(volume: &mut Image) -> DeletedScan {
        let mft = volume.mft.clone();
        scan_deleted(volume, &mft, &Progress::default(), &NO_CANCEL).unwrap()
    }

    fn a_file(folder: &str, name: &str) -> DeletedFile {
        DeletedFile {
            record: 9,
            sequence: 3,
            parent: 5,
            parent_sequence: 5,
            name: name.to_string(),
            folder: folder.to_string(),
            size: 1200,
            modified: MTIME,
            data: DeletedData::Resident(Vec::new()),
            state: DataState::Free,
        }
    }

    #[test]
    fn deleted_files_are_listed_with_their_folder_and_the_place_of_their_data() {
        let scan = search(&mut a_volume());
        assert_eq!((scan.bitmap, scan.truncated, scan.cancelled, scan.records), (true, false, false, 72));
        let listed: Vec<(u64, &str, &str, u64, DataState)> = scan.files.iter().map(|f| (f.record, f.folder.as_str(), f.name.as_str(), f.size, f.state)).collect();
        assert_eq!(
            listed,
            vec![
                (8, "docs", "notes.txt", 300, Free),
                (9, "", "big.bin", 1200, PartlyReused),
                (11, "old", "x.txt", 1, Free),
                (12, "…", "orphan.txt", 1, Free),
                (22, "recent", "new.txt", 1, Free),
                (24, "…", "old.txt", 1, Free),
                (48, "", "zero.bin", 1024, Free),
                (49, "", "holey.bin", 1024, Free),
            ],
            "in use, folders, extension records, sparse, compressed, listed and out-of-volume data are left out; a folder in use again is not walked through"
        );
        let big = &scan.files[1];
        assert_eq!(big.data, Extents(vec![Piece { at: 0, offset: Some(300 * CLUSTER), len: 1024 }, Piece { at: 1024, offset: Some(340 * CLUSTER), len: 176 }]), "the last extent is cut at the size of the file");
        assert_eq!((big.sequence, big.parent, big.parent_sequence, big.modified), (3, 5, 5, MTIME));
        assert_eq!(scan.files[0].data, Resident(notes()), "resident data crossing a sector end of the record is read whole");
        assert_eq!(scan.files[2].modified, 0, "no $STANDARD_INFORMATION: no date");
        assert_eq!(scan.files[6].data, Extents(vec![Piece { at: 0, offset: Some(360 * CLUSTER), len: 1024 }]), "found after the hole of the table");
        assert_eq!(scan.files[7].data, Extents(vec![Piece { at: 0, offset: None, len: 512 }, Piece { at: 512, offset: Some(370 * CLUSTER), len: 512 }]));
    }

    #[test]
    fn a_torn_record_is_not_listed() {
        let mut volume = a_volume();
        let at = volume.mft.record_offset(8).unwrap() as usize + 510;
        volume.bytes[at] ^= 0xFF;
        let scan = search(&mut volume);
        assert_eq!(scan.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["big.bin", "x.txt", "orphan.txt", "new.txt", "old.txt", "zero.bin", "holey.bin"]);
    }

    #[test]
    fn recovered_files_hold_what_their_records_describe() {
        let mut volume = a_volume();
        let mft = volume.mft.clone();
        let files = search(&mut volume).files;
        let mut out = Vec::new();
        let mut expected = vec![0xAA; 512];
        expected.extend(vec![0xBB; 512]);
        expected.extend((0..176).map(|i| i as u8));
        assert_eq!(recover(&mut volume, &mft, &files[1], &mut out, &NO_CANCEL), Ok(Recovered { record: 9, size: 1200, zero_filled: false }));
        assert_eq!(out, expected);
        out.clear();
        recover(&mut volume, &mft, &files[0], &mut out, &NO_CANCEL).unwrap();
        assert_eq!(out, notes());
        out.clear();
        assert!(!recover(&mut volume, &mft, &files[2], &mut out, &NO_CANCEL).unwrap().zero_filled, "a one-byte file is not called zero-filled");
        assert_eq!(out, b"x");
        out.clear();
        assert!(recover(&mut volume, &mft, &files[6], &mut out, &NO_CANCEL).unwrap().zero_filled, "erased by the drive");
        assert_eq!(out, vec![0; 1024]);
        out.clear();
        recover(&mut volume, &mft, &files[7], &mut out, &NO_CANCEL).unwrap();
        let mut expected = vec![0; 512];
        expected.extend(vec![0xDD; 512]);
        assert_eq!(out, expected, "a hole is made of zeros");
    }

    #[test]
    fn a_record_reused_since_the_search_gives_nothing() {
        let mut volume = a_volume();
        let mft = volume.mft.clone();
        let files = search(&mut volume).files;
        let mut stale = files[1].clone();
        stale.sequence += 1;
        let mut out = Vec::new();
        assert_eq!(recover(&mut volume, &mft, &stale, &mut out, &NO_CANCEL), Err(RecoverError::Reused));
        let mut stale = files[1].clone();
        stale.size += 1;
        assert_eq!(recover(&mut volume, &mft, &stale, &mut out, &NO_CANCEL), Err(RecoverError::Reused));
        assert!(out.is_empty());
    }

    #[test]
    fn without_the_bitmap_no_state_is_claimed() {
        let mut volume = a_volume();
        let at = volume.mft.record_offset(6).unwrap() as usize;
        volume.bytes[at..at + RS].fill(0);
        let scan = search(&mut volume);
        assert!(!scan.bitmap);
        assert!(scan.files.iter().filter(|f| matches!(f.data, Extents(_))).all(|f| f.state == DataState::Unknown));
        assert!(scan.files.iter().filter(|f| matches!(f.data, Resident(_))).all(|f| f.state == DataState::Free), "resident data lies in the record itself");
        assert_eq!(scan.files.len(), 8, "the files are still listed");
    }

    #[test]
    fn the_search_stops_at_its_bound_and_when_cancelled() {
        let mut volume = a_volume();
        let mft = volume.mft.clone();
        let cut = scan_deleted_up_to(&mut volume, &mft, &Progress::default(), &NO_CANCEL, 2).unwrap();
        assert!(cut.truncated);
        assert_eq!((cut.files.len(), cut.records), (2, 11), "nothing is kept past the bound");
        let cancelled = scan_deleted(&mut volume, &mft, &Progress::default(), &AtomicBool::new(true)).unwrap();
        assert!(cancelled.cancelled);
        assert!(cancelled.files.is_empty());
    }

    #[test]
    fn recovered_names_are_safe_and_never_taken_twice() {
        assert_eq!(safe_name("a:b?.txt"), "a_b_.txt");
        assert_eq!(safe_name("CON"), "_CON");
        assert_eq!(safe_name("com1.txt"), "_com1.txt");
        assert_eq!(safe_name("LPT¹"), "_LPT¹");
        assert_eq!(safe_name("NUL.tar.gz"), "_NUL.tar.gz");
        assert_eq!(safe_name("report. . "), "report");
        assert_eq!(safe_name("..."), "_");
        assert_eq!(safe_name(&"é".repeat(300)).encode_utf16().count(), 255);
        assert_eq!(safe_name(&"𝄞".repeat(200)).encode_utf16().count(), 254, "cut on a whole character");
        let taken: Vec<PathBuf> = ["photos/a.txt", "photos/a (2).txt", "photos/README", ".gitignore"].iter().map(PathBuf::from).collect();
        let exists = |p: &Path| taken.iter().any(|t| t.as_path() == p);
        let none = |_: &Path| false;
        assert_eq!(unused_path(Path::new("photos"), "a.txt", &exists), PathBuf::from("photos/a (3).txt"));
        assert_eq!(unused_path(Path::new("photos"), "a.txt", &none), PathBuf::from("photos/a.txt"));
        assert_eq!(unused_path(Path::new("photos"), "README", &exists), PathBuf::from("photos/README (2)"));
        assert_eq!(unused_path(Path::new(""), ".gitignore", &exists), PathBuf::from(".gitignore (2)"));
        let file = a_file("…Program Files:b", "CON.txt");
        let taken_once = |p: &Path| p == Path::new("_lost_/Program Files_b/_CON.txt");
        assert_eq!(target_path(&file, &taken_once), PathBuf::from("_lost_/Program Files_b/_CON (2).txt"));
        assert_eq!(target_path(&a_file("docs", "notes.txt"), &none), PathBuf::from("docs/notes.txt"));
    }

    #[test]
    fn recovering_onto_the_same_volume_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let later = dir.path().join("not/created/yet");
        assert!(destination_problem(dir.path(), &later).is_err(), "a folder that does not exist yet is placed by its nearest existing parent");
        assert!(destination_problem(&std::env::temp_dir(), dir.path()).is_err());
        assert!(destination_problem(Path::new("no/such/root"), Path::new("no/dest/either")).is_ok(), "nothing to compare");
    }

    type Written = Rc<RefCell<HashMap<PathBuf, Vec<u8>>>>;

    /// Recovered files kept in memory, by their path.
    #[derive(Default)]
    struct MemorySink(Written);

    struct Collecting {
        into: Written,
        path: PathBuf,
        buf: Vec<u8>,
    }

    impl Write for Collecting {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.buf.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Drop for Collecting {
        fn drop(&mut self) {
            self.into.borrow_mut().insert(self.path.clone(), std::mem::take(&mut self.buf));
        }
    }

    impl Sink for MemorySink {
        fn exists(&self, path: &Path) -> bool {
            self.0.borrow().contains_key(path)
        }

        fn create(&mut self, path: &Path) -> io::Result<Box<dyn Write>> {
            Ok(Box::new(Collecting { into: self.0.clone(), path: path.to_path_buf(), buf: Vec::new() }))
        }

        fn remove(&mut self, path: &Path) {
            self.0.borrow_mut().remove(path);
        }

        fn set_modified(&mut self, _: &Path, _: i64) {}
    }

    /// A destination that cannot be written.
    struct ClosedSink;

    impl Sink for ClosedSink {
        fn exists(&self, _: &Path) -> bool {
            false
        }

        fn create(&mut self, _: &Path) -> io::Result<Box<dyn Write>> {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "full"))
        }

        fn remove(&mut self, _: &Path) {}

        fn set_modified(&mut self, _: &Path, _: i64) {}
    }

    #[test]
    fn recovering_a_selection_reports_each_file() {
        let mut volume = a_volume();
        let mft = volume.mft.clone();
        let mut files = search(&mut volume).files;
        files[2].sequence += 1; // its record was reused since the search
        let mut sink = MemorySink::default();
        let mut reported = Vec::new();
        let summary = recover_all(&mut volume, &mft, &files, &mut sink, &Progress::default(), &NO_CANCEL, |path, outcome| reported.push((path, outcome)));
        assert_eq!(summary, RecoverSummary { recovered: 7, zero_filled: 1, reused: 1, failed: 0, bytes: 300 + 1200 + 1 + 1 + 1 + 1024 + 1024, cancelled: false });
        let slashes = |p: &Path| p.to_string_lossy().replace('\\', "/");
        let paths: Vec<String> = reported.iter().map(|(p, _)| slashes(p)).collect();
        assert_eq!(paths, ["docs/notes.txt", "big.bin", "old/x.txt", "_lost_/orphan.txt", "recent/new.txt", "_lost_/old.txt", "zero.bin", "holey.bin"]);
        assert_eq!(reported[2].1, Err(RecoverError::Reused));
        assert!(reported[6].1.as_ref().unwrap().zero_filled);
        let written = sink.0.borrow();
        let mut names: Vec<String> = written.keys().map(|k| slashes(k)).collect();
        names.sort();
        assert_eq!(names, ["_lost_/old.txt", "_lost_/orphan.txt", "big.bin", "docs/notes.txt", "holey.bin", "recent/new.txt", "zero.bin"], "the file whose record was reused is not left behind");
        assert_eq!(written[Path::new("docs/notes.txt")], notes());
        assert_eq!(written[Path::new("_lost_/orphan.txt")], b"o");
        drop(written);

        let summary = recover_all(&mut volume, &mft, &files[..2], &mut ClosedSink, &Progress::default(), &NO_CANCEL, |_, outcome| assert!(matches!(outcome, Err(RecoverError::Write(_)))));
        assert_eq!((summary.recovered, summary.failed), (0, 2));
        let summary = recover_all(&mut volume, &mft, &files, &mut MemorySink::default(), &Progress::default(), &AtomicBool::new(true), |_, _| panic!("cancelled before the first file"));
        assert!(summary.cancelled);
    }

    #[test]
    fn corrupt_records_never_panic() {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let pristine = a_volume();
        for _ in 0..3000 {
            let mut volume = Image { bytes: pristine.bytes.clone(), mft: pristine.mft.clone() };
            let mft = volume.mft.clone();
            let at = mft.record_offset([8, 9, 11, 12, 48, 49][(next() % 6) as usize]).unwrap() as usize;
            for _ in 0..=next() % 3 {
                volume.bytes[at + (next() % RS as u64) as usize] = (next() & 0xFF) as u8;
            }
            let scan = search(&mut volume);
            let mut out = Vec::new();
            for file in &scan.files {
                if recover(&mut volume, &mft, file, &mut out, &NO_CANCEL).is_ok() {
                    assert_eq!(out.len() as u64, file.size, "exactly the size the record announces");
                    assert!(out.len() <= VOLUME_BYTES as usize);
                }
                out.clear();
            }
        }
    }
}
