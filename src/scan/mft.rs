//! NTFS fast scan: read the Master File Table of a whole volume directly instead of walking it.
//!
//! The record parser and the tree builder are pure and unit-tested on synthetic records.
//! The raw volume reader (`\\.\X:`) needs an elevated process and has NOT been exercised against a
//! real volume in CI (no elevation there): treat it as untested on real volumes. When the process is
//! not elevated, or anything fails, the caller falls back to the regular walker.
//!
//! Known limits: sizes held only in `$ATTRIBUTE_LIST`
//! extension records are merged when the extension record is found, otherwise reported as 0;
//! allocated size for resident data equals the logical size; reparse points are listed, never followed.
//!
//! Everything read here comes from the volume, so nothing is trusted twice: the geometry of the boot
//! sector is validated before any offset is computed from it, the size of the `$MFT` must agree with the
//! extents that hold it and with the volume, and every sum of untrusted values is checked. A volume that
//! fails a check is refused (the caller falls back to the walker), never read with a wrong geometry.

use super::model::{Node, NodeId, Tree, NONE};
use super::walker::{Progress, ScanError, ScanResult};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Smallest sector a record can be written for (and the unit of the record size).
const SECTOR: usize = 512;
/// Boot sector read size: a whole number of sectors whichever the volume uses (512 to 4096 bytes),
/// since a raw volume only serves whole sectors.
const BOOT_BYTES: usize = 4096;
const ATTR_STD_INFO: u32 = 0x10;
const ATTR_FILE_NAME: u32 = 0x30;
const ATTR_DATA: u32 = 0x80;
const ATTR_END: u32 = 0xFFFF_FFFF;
const FLAG_IN_USE: u16 = 0x0001;
const FLAG_DIR: u16 = 0x0002;
const ROOT_RECORD: u64 = 5;
const FIRST_USER_RECORD: u64 = 24;
const REPARSE: u32 = 0x400;

pub(super) fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
pub(super) fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}
pub(super) fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

/// FILETIME (100 ns since 1601) to Unix seconds.
pub fn filetime_to_unix(ft: u64) -> i64 {
    if ft == 0 {
        return 0;
    }
    (ft / 10_000_000) as i64 - 11_644_473_600
}

/// One run of the `$DATA` run list: `lcn == None` for a sparse hole.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub lcn: Option<u64>,
    pub len: u64,
}

/// Decode an NTFS mapping-pairs run list.
pub fn parse_runs(b: &[u8]) -> Vec<Run> {
    let mut runs = Vec::new();
    let (mut i, mut lcn) = (0usize, 0i64);
    while i < b.len() && b[i] != 0 {
        let (ls, os) = ((b[i] & 0x0F) as usize, (b[i] >> 4) as usize);
        i += 1;
        if ls == 0 || ls > 8 || os > 8 || i + ls + os > b.len() {
            break;
        }
        let mut len = 0u64;
        for k in 0..ls {
            len |= (b[i + k] as u64) << (8 * k);
        }
        i += ls;
        if os == 0 {
            runs.push(Run { lcn: None, len });
        } else {
            let mut off = 0u64;
            for k in 0..os {
                off |= (b[i + k] as u64) << (8 * k);
            }
            if b[i + os - 1] & 0x80 != 0 && os < 8 {
                off |= u64::MAX << (8 * os); // sign-extend
            }
            i += os;
            lcn = lcn.wrapping_add(off as i64);
            runs.push(Run { lcn: Some(lcn as u64), len });
        }
    }
    runs
}

/// Parsed fields of one MFT record. Fields from extension records are merged by the builder.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Record {
    pub in_use: bool,
    pub is_dir: bool,
    /// Record number of the base record, 0 for a base record itself.
    pub base: u64,
    pub parent: Option<u64>,
    pub name: Option<String>,
    /// Further directory entries of the same file (hard links): (parent record, name).
    pub links: Vec<(u64, String)>,
    pub size: Option<u64>,
    pub alloc: Option<u64>,
    pub modified: Option<i64>,
    pub attrs: Option<u32>,
    /// Run list of the unnamed `$DATA` (only when requested; used to locate the MFT itself).
    pub runs: Vec<Run>,
}

/// Directory entries that are hard links are stored in the child lists as `record | (k << LINK_SHIFT)`.
const LINK_SHIFT: u32 = 48;
const LINK_MASK: u64 = (1 << LINK_SHIFT) - 1;

/// Name of directory entry `k` of a record: 0 is its primary name, k >= 1 its (k-1)-th hard link.
fn entry_name(r: &Record, k: u64) -> Option<&String> {
    if k == 0 {
        r.name.as_ref()
    } else {
        r.links.get(k as usize - 1).map(|(_, n)| n)
    }
}

/// Size of the pieces the update sequence protects: one entry per piece. 512 bytes on every volume
/// met so far, 4K-native drives included (they keep 1 KB records with 512-byte fixups); anything else
/// is not an NTFS record.
fn sector_size(record_size: usize, usa_count: usize) -> Option<usize> {
    let sectors = usa_count.checked_sub(1)?;
    if sectors == 0 || !record_size.is_multiple_of(sectors) {
        return None;
    }
    matches!(record_size / sectors, 512 | 4096).then(|| record_size / sectors)
}

/// Undo the update-sequence-array protection. `None` when the record is torn/corrupt.
pub(super) fn apply_fixups(buf: &mut [u8], record_size: usize) -> Option<()> {
    if buf.len() < record_size || !record_size.is_multiple_of(SECTOR) || buf.get(0..4)? != b"FILE" {
        return None;
    }
    let usa_off = u16_at(buf, 4)? as usize;
    // Taken from the record itself rather than assumed: the check of every sector tail below is what
    // proves it right.
    let sector = sector_size(record_size, u16_at(buf, 6)? as usize)?;
    let usa_cnt = record_size / sector + 1;
    if usa_off + usa_cnt * 2 > record_size {
        return None;
    }
    let check = [buf[usa_off], buf[usa_off + 1]];
    for i in 1..usa_cnt {
        let end = i * sector;
        if buf[end - 2..end] != check {
            return None;
        }
        let (a, b) = (buf[usa_off + 2 * i], buf[usa_off + 2 * i + 1]);
        buf[end - 2] = a;
        buf[end - 1] = b;
    }
    Some(())
}

/// Parse one record (modifies `buf` to undo fixups). `None` for non-FILE/corrupt records.
pub fn parse_record(buf: &mut [u8], record_size: usize, want_runs: bool) -> Option<Record> {
    apply_fixups(buf, record_size)?;
    let flags = u16_at(buf, 0x16)?;
    let mut rec = Record {
        in_use: flags & FLAG_IN_USE != 0,
        is_dir: flags & FLAG_DIR != 0,
        base: u64_at(buf, 0x20)? & 0x0000_FFFF_FFFF_FFFF,
        ..Default::default()
    };
    if !rec.in_use {
        return Some(rec);
    }
    let used = (u32_at(buf, 0x18)? as usize).min(record_size);
    let mut off = u16_at(buf, 0x14)? as usize;
    let mut names: Vec<(i32, u64, String)> = Vec::new();
    while off + 16 <= used {
        let ty = u32_at(buf, off)?;
        if ty == ATTR_END {
            break;
        }
        let len = u32_at(buf, off + 4)? as usize;
        if len < 16 || off + len > used {
            break;
        }
        let attr = &buf[off..off + len];
        let nonres = attr[8] != 0;
        let name_len = attr[9];
        match ty {
            ATTR_STD_INFO if !nonres => {
                let co = u16_at(attr, 20)? as usize;
                let c = attr.get(co..)?;
                rec.modified = Some(filetime_to_unix(u64_at(c, 8)?));
                rec.attrs = Some(u32_at(c, 32)?);
            }
            ATTR_FILE_NAME if !nonres => {
                let co = u16_at(attr, 20)? as usize;
                let c = attr.get(co..)?;
                let ns = *c.get(0x41)? as i32;
                // Every directory entry of the file is kept (hard links have one $FILE_NAME each);
                // the DOS-only short name (2) is not an entry of its own. Win32 (1) / Win32+DOS (3)
                // names are listed before POSIX (0) ones, so the primary name is the Win32 one.
                if ns != 2 {
                    let n = *c.get(0x40)? as usize;
                    let raw = c.get(0x42..0x42 + n * 2)?;
                    let u: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|p| u16::from_le_bytes(*p)).collect();
                    let parent = u64_at(c, 0)? & 0x0000_FFFF_FFFF_FFFF;
                    let name = String::from_utf16_lossy(&u);
                    if !names.iter().any(|(_, p, n)| *p == parent && *n == name) {
                        names.push((if ns == 0 { 0 } else { 1 }, parent, name));
                    }
                }
            }
            ATTR_DATA if name_len == 0 => {
                if nonres {
                    let start_vcn = u64_at(attr, 16)?;
                    if start_vcn == 0 {
                        // Both compressed (0x0001) and sparse (0x8000) non-resident attributes carry
                        // their actual allocated size at offset 0x40.
                        let has_comp_size = u16_at(attr, 12)? & 0x8001 != 0 && attr.len() >= 0x48;
                        rec.alloc = Some(if has_comp_size { u64_at(attr, 0x40)? } else { u64_at(attr, 0x28)? });
                        rec.size = Some(u64_at(attr, 0x30)?);
                    }
                    if want_runs {
                        let mo = u16_at(attr, 0x20)? as usize;
                        rec.runs.extend(parse_runs(attr.get(mo..)?));
                    }
                } else {
                    let cl = u32_at(attr, 16)? as u64;
                    rec.size = Some(cl);
                    rec.alloc = Some(cl);
                }
            }
            _ => {}
        }
        off += len;
    }
    names.sort_by_key(|(rank, ..)| std::cmp::Reverse(*rank));
    let mut names = names.into_iter();
    if let Some((_, parent, name)) = names.next() {
        rec.parent = Some(parent);
        rec.name = Some(name);
    }
    rec.links = names.map(|(_, parent, name)| (parent, name)).collect();
    Some(rec)
}

/// Volume geometry from the NTFS boot sector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boot {
    pub bytes_per_sector: usize,
    pub bytes_per_cluster: u64,
    pub mft_lcn: u64,
    pub record_size: usize,
    /// Size of the volume in sectors (the reader checks that it fits the drive).
    pub total_sectors: u64,
}

/// Length of the read that fetches the first MFT record: a volume only serves whole sectors, and a
/// record may be shorter than one (Windows keeps 1 KB records on 4K-native drives). Both sizes are
/// powers of two, so the larger one is a whole number of both.
pub fn read_unit(record_size: usize, bytes_per_sector: usize) -> usize {
    record_size.max(bytes_per_sector)
}

pub fn parse_boot(b: &[u8]) -> Option<Boot> {
    if b.len() < 0x48 || b.get(3..11)? != b"NTFS    " {
        return None;
    }
    // Only real geometries are accepted: every offset below is computed from these, so a torn or foreign
    // sector must stop here instead of sending reads to random places.
    let bps = u16_at(b, 0x0B)? as u64;
    let spc = *b.get(0x0D)? as u64;
    if !matches!(bps, 512 | 1024 | 2048 | 4096) || !spc.is_power_of_two() {
        return None;
    }
    let bpc = bps * spc;
    let c = b[0x40] as i8;
    let record_size = if c > 0 {
        c as u64 * bpc
    } else if (-63..=-1).contains(&c) {
        1u64 << (-c as u32)
    } else {
        return None;
    };
    // The record size is always a power of two (clusters per record when positive, a shift when negative).
    if record_size < SECTOR as u64 || !record_size.is_multiple_of(SECTOR as u64) || record_size > 64 * 1024 || !record_size.is_power_of_two() {
        return None;
    }
    let total_sectors = u64_at(b, 0x28)?;
    (total_sectors > 0).then_some(Boot { bytes_per_sector: bps as usize, bytes_per_cluster: bpc, mft_lcn: u64_at(b, 0x30)?, record_size: record_size as usize, total_sectors })
}

/// Number of records of the `$MFT`, from the size of its `$DATA`. That size is read from the volume, so
/// it must agree with the extents that hold it (they are never shorter than the data) and both must fit
/// in `room`, the bytes the volume has left after the start of the `$MFT`: a corrupt value must never
/// make the reader reserve memory for records that cannot exist.
pub fn mft_records(mft_size: u64, extent_bytes: u64, record_size: usize, room: u64) -> Result<usize, String> {
    if mft_size == 0 || mft_size > extent_bytes {
        return Err("$MFT size disagrees with its extents".into());
    }
    if extent_bytes > room {
        return Err("$MFT is larger than its volume".into());
    }
    usize::try_from(mft_size / record_size as u64).map_err(|_| "$MFT holds more records than can be counted".to_string())
}

/// Build the arena tree from parsed records (index = record number). `volume_root` names node 0.
/// Metadata files (records below 24) are skipped, and so are orphans whose parent chain is broken.
pub fn build_tree(records: Vec<Option<Record>>, volume_root: &str) -> Tree {
    let mut recs = records;
    // Merge extension records into their base record.
    let exts: Vec<(usize, Record)> = recs
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.as_ref().filter(|r| r.in_use && r.base != 0).map(|r| (i, r.clone())))
        .collect();
    for (i, e) in exts {
        recs[i] = None;
        if let Some(Some(b)) = recs.get_mut(e.base as usize) {
            b.size = b.size.or(e.size);
            b.alloc = b.alloc.or(e.alloc);
            // Names found in an extension record: the first becomes the primary name when the base
            // record has none, every other one is a further hard link.
            let mut extra = e.links;
            if let (Some(p), Some(n)) = (e.parent, e.name) {
                extra.insert(0, (p, n));
            }
            if b.name.is_none() && !extra.is_empty() {
                let (p, n) = extra.remove(0);
                b.parent = Some(p);
                b.name = Some(n);
            }
            b.links.extend(extra);
            b.modified = b.modified.or(e.modified);
            b.attrs = b.attrs.or(e.attrs);
        }
    }
    let mut kids: HashMap<u64, Vec<u64>> = HashMap::new();
    for (i, r) in recs.iter().enumerate() {
        let i = i as u64;
        let Some(r) = r else { continue };
        if !r.in_use || i == ROOT_RECORD || i < FIRST_USER_RECORD {
            continue;
        }
        if let (Some(p), Some(_)) = (r.parent, &r.name) {
            if p != i {
                kids.entry(p).or_default().push(i);
            }
        }
        // Further hard links: entry k (1-based) is stored with k in the high bits.
        for (k, (p, _)) in r.links.iter().enumerate() {
            if *p != i {
                kids.entry(*p).or_default().push(i | ((k as u64 + 1) << LINK_SHIFT));
            }
        }
    }
    // Exact reservation: every kept record becomes one node, one child link and one name.
    let (mut n_nodes, mut n_names) = (1usize, volume_root.len());
    for list in kids.values() {
        n_nodes += list.len();
        for &c in list {
            n_names += recs.get((c & LINK_MASK) as usize).and_then(|r| r.as_ref()).and_then(|r| entry_name(r, c >> LINK_SHIFT)).map_or(0, |n| n.len());
        }
    }
    let mut tree = Tree::with_capacity(n_nodes, n_names, n_nodes);
    let root_rec = recs.get(ROOT_RECORD as usize).and_then(|r| r.as_ref());
    tree.push_node(
        volume_root,
        Node {
            modified: root_rec.and_then(|r| r.modified).unwrap_or(0),
            attrs: root_rec.and_then(|r| r.attrs).unwrap_or(0),
            ..Node::blank(NONE, true)
        },
    );
    let mut visited = vec![false; recs.len()];
    let mut stack: Vec<(u64, NodeId)> = vec![(ROOT_RECORD, 0)];
    while let Some((rn, nid)) = stack.pop() {
        let Some(list) = kids.get(&rn) else { continue };
        // The children of one directory get consecutive ids and are appended to the flat child array together.
        let start = tree.kids.len();
        for &entry in list {
            let (c, k) = (entry & LINK_MASK, entry >> LINK_SHIFT);
            let Some(Some(r)) = recs.get(c as usize) else { continue };
            // A directory is placed once (cycle guard); a file shows under each of its names.
            if r.is_dir && std::mem::replace(&mut visited[c as usize], true) {
                continue;
            }
            let attrs = r.attrs.unwrap_or(0);
            let is_link = attrs & REPARSE != 0 && r.is_dir;
            let n = Node {
                size: if r.is_dir { 0 } else { r.size.unwrap_or(0) },
                alloc: if r.is_dir { 0 } else { r.alloc.unwrap_or(0) },
                modified: r.modified.unwrap_or(0),
                attrs,
                is_link,
                is_hardlink_dup: !r.is_dir && k > 0,
                ..Node::blank(nid, r.is_dir)
            };
            let id = tree.push_node(entry_name(r, k).map_or("", |n| n.as_str()), n);
            tree.kids.push(id);
            if r.is_dir && !is_link {
                stack.push((c, id));
            }
        }
        let count = (tree.kids.len() - start) as u32;
        let p = &mut tree.nodes[nid as usize];
        p.child_start = start as u32;
        p.child_len = count;
    }
    // Aggregate bottom-up: parents always have a smaller index than their children. The sizes come from
    // the volume: a corrupt one is clamped rather than allowed to wrap the total.
    for i in (1..tree.nodes.len()).rev() {
        let (p, size, alloc, files, dirs, is_dir) = {
            let n = &tree.nodes[i];
            (n.parent as usize, n.size, n.alloc, n.files, n.dirs, n.is_dir)
        };
        let pn = &mut tree.nodes[p];
        pn.size = pn.size.saturating_add(size);
        pn.alloc = pn.alloc.saturating_add(alloc);
        if is_dir {
            pn.files += files;
            pn.dirs += dirs + 1;
        } else {
            pn.files += 1;
        }
    }
    tree
}

/// Is the current process elevated (Windows token elevation)? Always false elsewhere.
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        // SAFETY: standard token query; all out pointers reference valid locals and the handle is closed.
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut ret = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut e as *mut _ as *mut _,
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret,
            );
            CloseHandle(token);
            ok != 0 && e.TokenIsElevated != 0
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Drive letter of a volume root such as `C:\` or `c:`; `None` for any other path.
pub fn volume_letter(root: &Path) -> Option<char> {
    let s = root.to_string_lossy();
    let b = s.as_bytes();
    let ok = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && s[2..].chars().all(|c| c == '\\' || c == '/');
    ok.then(|| (b[0] as char).to_ascii_uppercase())
}

/// Why the fast path cannot be used (`Err`); callers fall back to the walker and say so. Each caller
/// words it (the command line in English, the interface in the user's language).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FastScanError {
    OnlyWindows,
    /// It needs a whole drive (a volume root such as `C:\`).
    NeedsDrive,
    NeedsAdmin,
    /// The volume could not be read as NTFS; what was found.
    Volume(String),
}

/// The fast scan, when it can be used (`Ok`); otherwise why not.
pub fn try_fast_scan(root: &Path, progress: &Progress, cancel: &AtomicBool, excludes: &[PathBuf]) -> Result<ScanResult, FastScanError> {
    if !cfg!(windows) {
        return Err(FastScanError::OnlyWindows);
    }
    #[cfg(windows)]
    {
        let mut volume = Volume::open(root)?;
        scan_volume(&mut volume, root, progress, cancel, excludes)
    }
    #[cfg(not(windows))]
    {
        let _ = (root, progress, cancel, excludes);
        unreachable!()
    }
}

/// Reading a volume at byte offsets. A real one serves whole sectors only.
pub trait ReadAt {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<()>;
}

/// Where the records of the Master File Table lie on a volume.
#[derive(Debug, Clone, PartialEq)]
pub struct Mft {
    pub record_size: usize,
    pub sector: usize,
    /// Bytes read at once from the volume: a whole number of its sectors and of its records.
    pub unit: usize,
    pub cluster: u64,
    /// Size of the volume in bytes and in clusters: nothing may lie past its end.
    pub bytes: u64,
    pub clusters: u64,
    /// Byte offset of record 0.
    pub start: u64,
    /// Extents of the table, in record order (a hole holds unused records).
    pub runs: Vec<Run>,
    pub total_records: usize,
}

impl Mft {
    /// The table as its first record describes it, checked against the size of the volume.
    pub(super) fn new(boot: &Boot, first: &Record, volume_bytes: u64) -> Result<Mft, String> {
        let (rs, cluster) = (boot.record_size, boot.bytes_per_cluster);
        let start = boot.mft_lcn.checked_mul(cluster).filter(|&at| at < volume_bytes).ok_or("$MFT starts outside the volume")?;
        if first.runs.is_empty() {
            return Err("$MFT has no data runs".into());
        }
        if first.runs.iter().any(|r| r.lcn.is_some_and(|lcn| lcn.checked_mul(cluster).is_none_or(|at| at >= volume_bytes))) {
            return Err("$MFT extents do not fit the volume".into());
        }
        let extents = run_bytes(&first.runs, cluster).ok_or("$MFT extents do not fit the volume")?;
        let total_records = mft_records(first.size.ok_or("$MFT has no data size")?, extents, rs, volume_bytes - start + BOOT_SLACK)?;
        Ok(Mft { record_size: rs, sector: boot.bytes_per_sector, unit: read_unit(rs, boot.bytes_per_sector), cluster, bytes: volume_bytes, clusters: volume_bytes / cluster, start, runs: first.runs.clone(), total_records })
    }

    /// Byte offset of record `n`: `None` past the table, or in a hole of it (an unused record).
    pub fn record_offset(&self, n: u64) -> Option<u64> {
        if n >= self.total_records as u64 {
            return None;
        }
        let mut first_record = 0u64;
        for run in &self.runs {
            let count = run.len.checked_mul(self.cluster)? / self.record_size as u64;
            if n < first_record.saturating_add(count) {
                let at = run.lcn?.checked_mul(self.cluster)?;
                return Some(at + (n - first_record) * self.record_size as u64);
            }
            first_record += count;
        }
        None
    }

    /// Read record `n` with the sectors that hold it: `Ok(None)` for an unused record or past the table.
    pub fn read_record<V: ReadAt + ?Sized>(&self, vol: &mut V, n: u64) -> std::io::Result<Option<Vec<u8>>> {
        let Some(at) = self.record_offset(n) else { return Ok(None) };
        let aligned = at - at % self.unit as u64;
        let mut buf = vec![0u8; self.unit];
        vol.read_at(aligned, &mut buf)?;
        let skip = (at - aligned) as usize;
        Ok(Some(buf[skip..skip + self.record_size].to_vec()))
    }
}

/// An NTFS volume opened for reading only, with its checked geometry and its Master File Table.
#[cfg(windows)]
pub struct Volume {
    file: std::fs::File,
    pub mft: Mft,
}

#[cfg(windows)]
impl Volume {
    /// Open the volume of a drive root such as `C:\`, read its boot sector and the first record of
    /// its MFT, and refuse what does not add up. Needs administrator rights.
    pub fn open(root: &Path) -> Result<Volume, FastScanError> {
        use std::io::{Read, Seek, SeekFrom};
        let bad = |what: &str| FastScanError::Volume(what.to_string());
        let Some(letter) = volume_letter(root) else { return Err(FastScanError::NeedsDrive) };
        if !is_elevated() {
            return Err(FastScanError::NeedsAdmin);
        }
        let mut file = std::fs::File::open(format!("\\\\.\\{letter}:")).map_err(|e| bad(&e.to_string()))?;
        let mut sector0 = vec![0u8; BOOT_BYTES];
        file.read_exact(&mut sector0).map_err(|e| bad(&e.to_string()))?;
        let boot = parse_boot(&sector0).ok_or_else(|| bad("not an NTFS volume"))?;
        // The drive bounds everything read below: no part of the MFT can lie past its end.
        let volume_bytes = super::volume_total_bytes(root).ok_or_else(|| bad("cannot measure the volume"))?;
        let mft_at = boot.mft_lcn.checked_mul(boot.bytes_per_cluster).filter(|&at| at < volume_bytes).ok_or_else(|| bad("$MFT starts outside the volume"))?;
        // Record 0 describes the MFT itself. The volume serves whole sectors only: read enough of them to
        // hold the record (found on a real 4K-native volume, where a 1 KB read is refused).
        let unit = read_unit(boot.record_size, boot.bytes_per_sector);
        let mut buf = vec![0u8; unit];
        file.seek(SeekFrom::Start(mft_at)).map_err(|e| bad(&e.to_string()))?;
        file.read_exact(&mut buf).map_err(|e| bad(&e.to_string()))?;
        let rs = boot.record_size;
        let first = parse_record(&mut buf[..rs], rs, true).filter(|r| r.in_use && r.base == 0).ok_or_else(|| bad("cannot parse $MFT record"))?;
        // A record says which one it is: the one at that address must be the first.
        if u32_at(&buf[..rs], 0x2C) != Some(0) {
            return Err(bad("the volume does not hold the start of its MFT where it says"));
        }
        let mft = Mft::new(&boot, &first, volume_bytes).map_err(|m| bad(&m))?;
        Ok(Volume { file, mft })
    }
}

#[cfg(windows)]
impl ReadAt for Volume {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        use std::io::{Read, Seek, SeekFrom};
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.read_exact(buf)
    }
}

/// Total length in bytes of the extents of a run list, or `None` when it overflows.
pub fn run_bytes(runs: &[Run], cluster: u64) -> Option<u64> {
    runs.iter().try_fold(0u64, |sum, r| r.len.checked_mul(cluster).and_then(|b| sum.checked_add(b)))
}

/// The free-space figure of a drive leaves out its boot region, which is not made of clusters: room
/// allowed for it when the volume is used as the bound of what can lie on it.
const BOOT_SLACK: u64 = 16 << 20;

#[cfg(windows)]
fn scan_volume(vol: &mut Volume, root: &Path, progress: &Progress, cancel: &AtomicBool, excludes: &[PathBuf]) -> Result<ScanResult, FastScanError> {
    let start = std::time::Instant::now();
    let bad = |what: &str| FastScanError::Volume(what.to_string());
    let (rs, cluster, total_records) = (vol.mft.record_size, vol.mft.cluster, vol.mft.total_records);
    let mut records: Vec<Option<Record>> = Vec::with_capacity(total_records);
    let chunk: usize = 4 << 20; // multiple of every legal record size
    let mut chunk_buf = vec![0u8; chunk];
    'outer: for i in 0..vol.mft.runs.len() {
        let run = vol.mft.runs[i].clone();
        let bytes = run.len.checked_mul(cluster).ok_or_else(|| bad("$MFT extents do not fit the volume"))?;
        let Some(lcn) = run.lcn else {
            records.resize(((records.len() as u64).saturating_add(bytes / rs as u64).min(total_records as u64)) as usize, None);
            continue;
        };
        let run_at = lcn.checked_mul(cluster).filter(|&at| at < vol.mft.bytes).ok_or_else(|| bad("$MFT extents do not fit the volume"))?;
        let mut done = 0u64;
        while done < bytes {
            if cancel.load(Ordering::Relaxed) || records.len() >= total_records {
                break 'outer;
            }
            let n = (bytes - done).min(chunk as u64) as usize;
            let pos = run_at.checked_add(done).ok_or_else(|| bad("$MFT extents do not fit the volume"))?;
            vol.read_at(pos, &mut chunk_buf[..n]).map_err(|e| bad(&e.to_string()))?;
            for rec in chunk_buf[..n].chunks_exact_mut(rs) {
                if records.len() >= total_records {
                    break;
                }
                let r = parse_record(rec, rs, false);
                if let Some(r) = &r {
                    if r.in_use && r.base == 0 {
                        if r.is_dir {
                            progress.dirs.fetch_add(1, Ordering::Relaxed);
                        } else {
                            progress.files.fetch_add(1, Ordering::Relaxed);
                            progress.bytes.fetch_add(r.size.unwrap_or(0), Ordering::Relaxed);
                        }
                    }
                }
                records.push(r);
            }
            done += n as u64;
        }
    }
    let cancelled = cancel.load(Ordering::Relaxed);
    let mut tree = build_tree(records, &root.to_string_lossy());
    let root_norm = root.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
    for ex in excludes {
        let ex_norm = ex.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
        let Some(rest) = ex_norm.strip_prefix(&root_norm) else { continue };
        let rest = rest.trim_start_matches(['\\', '/']);
        if rest.is_empty() {
            continue;
        }
        let mut cur = Some(Tree::ROOT);
        for comp in rest.split(['\\', '/']).filter(|c| !c.is_empty()) {
            cur = cur.and_then(|c| tree.children(c).iter().copied().find(|&k| tree.name(k).eq_ignore_ascii_case(comp)));
        }
        if let Some(id) = cur {
            tree.remove_subtree(id);
        }
    }
    let errors: Vec<ScanError> = Vec::new();
    Ok(ScanResult { root: root.to_path_buf(), tree, errors, cancelled, elapsed: start.elapsed() })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RS: usize = 1024;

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

    fn attr_data_nonres(alloc: u64, size: u64, runs: &[u8]) -> Vec<u8> {
        let len = (0x48 + runs.len()).div_ceil(8) * 8;
        let mut a = vec![0u8; len];
        a[0..4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        a[4..8].copy_from_slice(&(len as u32).to_le_bytes());
        a[8] = 1;
        a[0x20..0x22].copy_from_slice(&0x40u16.to_le_bytes());
        a[0x28..0x30].copy_from_slice(&alloc.to_le_bytes());
        a[0x30..0x38].copy_from_slice(&size.to_le_bytes());
        a[0x40..0x40 + runs.len()].copy_from_slice(runs);
        a
    }

    fn std_info(unix: i64, attrs: u32) -> Vec<u8> {
        let mut c = vec![0u8; 72];
        let ft = (unix as u64 + 11_644_473_600) * 10_000_000;
        c[8..16].copy_from_slice(&ft.to_le_bytes());
        c[32..36].copy_from_slice(&attrs.to_le_bytes());
        attr_resident(ATTR_STD_INFO, &c)
    }

    fn file_name(parent: u64, name: &str, ns: u8) -> Vec<u8> {
        let u: Vec<u16> = name.encode_utf16().collect();
        let mut c = vec![0u8; 0x42 + u.len() * 2];
        c[0..8].copy_from_slice(&(parent | (1 << 48)).to_le_bytes()); // sequence number in high bits
        c[0x40] = u.len() as u8;
        c[0x41] = ns;
        for (i, w) in u.iter().enumerate() {
            c[0x42 + 2 * i..0x44 + 2 * i].copy_from_slice(&w.to_le_bytes());
        }
        attr_resident(ATTR_FILE_NAME, &c)
    }

    /// Build a record with a valid update sequence array (fixups applied "on disk").
    fn record(flags: u16, base: u64, attrs: Vec<Vec<u8>>) -> Vec<u8> {
        let mut r = vec![0u8; RS];
        r[0..4].copy_from_slice(b"FILE");
        r[4..6].copy_from_slice(&0x30u16.to_le_bytes());
        r[6..8].copy_from_slice(&3u16.to_le_bytes());
        r[0x14..0x16].copy_from_slice(&0x38u16.to_le_bytes());
        r[0x16..0x18].copy_from_slice(&flags.to_le_bytes());
        r[0x20..0x28].copy_from_slice(&base.to_le_bytes());
        let mut off = 0x38;
        for a in attrs {
            r[off..off + a.len()].copy_from_slice(&a);
            off += a.len();
        }
        r[off..off + 4].copy_from_slice(&ATTR_END.to_le_bytes());
        r[0x18..0x1C].copy_from_slice(&((off + 8) as u32).to_le_bytes());
        // fixups: stash the real last two bytes of each sector in the USA, put the check value on disk
        let check = [0x34u8, 0x12];
        r[0x30..0x32].copy_from_slice(&check);
        for i in 1..3 {
            let end = i * SECTOR;
            let (a, b) = (r[end - 2], r[end - 1]);
            r[0x30 + 2 * i] = a;
            r[0x30 + 2 * i + 1] = b;
            r[end - 2..end].copy_from_slice(&check);
        }
        r
    }

    fn file_rec(parent: u64, name: &str, size: u64, mtime: i64) -> Vec<u8> {
        record(1, 0, vec![std_info(mtime, 0x20), file_name(parent, name, 1), attr_data_nonres(size.div_ceil(4096) * 4096, size, &[0x11, 0x01, 0x10, 0])])
    }

    fn dir_rec(parent: u64, name: &str) -> Vec<u8> {
        record(3, 0, vec![std_info(1_000, 0x10), file_name(parent, name, 1)])
    }

    #[test]
    fn runlist_decoding() {
        // 0x21: len 1 byte, offset 2 bytes; then a negative relative offset; then a sparse run.
        let r = parse_runs(&[0x21, 0x18, 0x34, 0x12, 0x11, 0x08, 0xF0, 0x01, 0x05, 0x00]);
        assert_eq!(r[0], Run { lcn: Some(0x1234), len: 0x18 });
        assert_eq!(r[1], Run { lcn: Some(0x1234 - 16), len: 8 });
        assert_eq!(r[2], Run { lcn: None, len: 5 });
        assert_eq!(r.len(), 3);
        assert!(parse_runs(&[]).is_empty());
        assert!(parse_runs(&[0x41, 1, 2]).len() <= 1); // truncated: no panic
    }

    #[test]
    fn filetime_conversion() {
        assert_eq!(filetime_to_unix(0), 0);
        assert_eq!(filetime_to_unix(116_444_736_000_000_000), 0);
        assert_eq!(filetime_to_unix((1_700_000_000u64 + 11_644_473_600) * 10_000_000), 1_700_000_000);
    }

    #[test]
    fn parses_file_record_with_fixups() {
        let mut r = file_rec(5, "report.pdf", 5000, 1_700_000_000);
        let rec = parse_record(&mut r, RS, true).unwrap();
        assert!(rec.in_use && !rec.is_dir);
        assert_eq!(rec.name.as_deref(), Some("report.pdf"));
        assert_eq!(rec.parent, Some(5));
        assert_eq!((rec.size, rec.alloc), (Some(5000), Some(8192)));
        assert_eq!(rec.modified, Some(1_700_000_000));
        assert_eq!(rec.attrs, Some(0x20));
        assert_eq!(rec.runs, vec![Run { lcn: Some(16), len: 1 }]);
    }

    #[test]
    fn corrupt_and_free_records() {
        let mut r = file_rec(5, "a", 1, 0);
        r[510] ^= 0xFF; // torn write: check value no longer matches
        assert!(parse_record(&mut r, RS, false).is_none());
        let mut junk = vec![0u8; RS];
        assert!(parse_record(&mut junk, RS, false).is_none());
        let mut free = record(0, 0, vec![]);
        let rec = parse_record(&mut free, RS, false).unwrap();
        assert!(!rec.in_use);
    }

    #[test]
    fn prefers_win32_name_over_dos_name() {
        let mut r = record(1, 0, vec![file_name(5, "LONGFI~1.TXT", 2), file_name(5, "long file name.txt", 1)]);
        let rec = parse_record(&mut r, RS, false).unwrap();
        assert_eq!(rec.name.as_deref(), Some("long file name.txt"));
    }

    #[test]
    fn hard_links_keep_every_name_but_not_the_dos_short_name() {
        let mut r = record(
            1,
            0,
            vec![file_name(24, "LINK~1.BIN", 2), file_name(24, "link one.bin", 1), file_name(25, "link two.bin", 1), file_name(24, "link three.bin", 1), file_name(25, "link two.bin", 1)],
        );
        let rec = parse_record(&mut r, RS, false).unwrap();
        assert_eq!(rec.name.as_deref(), Some("link one.bin"));
        assert_eq!(rec.parent, Some(24));
        assert_eq!(rec.links, vec![(25, "link two.bin".to_string()), (24, "link three.bin".to_string())], "a repeated name is kept once");
    }

    /// A boot sector of `bytes_per_sector` with `total_sectors` sectors and 8 sectors per cluster.
    fn a_boot_sector(bytes_per_sector: u16, total_sectors: u64) -> Vec<u8> {
        let mut b = vec![0u8; BOOT_BYTES];
        b[3..11].copy_from_slice(b"NTFS    ");
        b[0x0B..0x0D].copy_from_slice(&bytes_per_sector.to_le_bytes());
        b[0x0D] = 8;
        b[0x28..0x30].copy_from_slice(&total_sectors.to_le_bytes());
        b[0x30..0x38].copy_from_slice(&786_432u64.to_le_bytes());
        b[0x40] = 0xF6; // -10 => 1024-byte records
        b
    }

    #[test]
    fn boot_sector() {
        let b = a_boot_sector(512, 61_440_000);
        let boot = parse_boot(&b).unwrap();
        assert_eq!(boot, Boot { bytes_per_sector: 512, bytes_per_cluster: 4096, mft_lcn: 786_432, record_size: 1024, total_sectors: 61_440_000 });
        let mut b = b;
        b[0x40] = 1; // 1 cluster per record => 4096
        assert_eq!(parse_boot(&b).unwrap().record_size, 4096);
        // Malformed negative shifts (0x80 = -128, 0xC0 = -64, 0x00 = 0) must return None without panicking.
        for bad in [0x00u8, 0x80, 0xC0, 0xBF] {
            b[0x40] = bad;
            assert!(parse_boot(&b).is_none(), "0x{bad:02X}");
        }
        b[0x40] = 0xF6;
        b[3] = b'X';
        assert!(parse_boot(&b).is_none());
    }

    #[test]
    fn only_real_geometries_are_accepted() {
        // A 4K-native drive: 4096-byte sectors, one sector per cluster, a 4096-byte record (-12).
        let mut b = a_boot_sector(4096, 7_680_000);
        b[0x0D] = 1;
        b[0x40] = 0xF4;
        assert_eq!(parse_boot(&b), Some(Boot { bytes_per_sector: 4096, bytes_per_cluster: 4096, mft_lcn: 786_432, record_size: 4096, total_sectors: 7_680_000 }));
        // What Windows actually writes on such a drive (seen on a real volume): 1 KB records.
        b[0x40] = 0xF6;
        let boot = parse_boot(&b).unwrap();
        assert_eq!((boot.bytes_per_sector, boot.record_size), (4096, 1024));
        // Every offset is computed from these fields, so none of them may be an odd value.
        for (bps, spc, why) in [(1000u16, 8u8, "sector size"), (512, 3, "sectors per cluster"), (512, 0, "no clusters"), (0, 8, "zero sector")] {
            let mut odd = a_boot_sector(bps, 1000);
            odd[0x0D] = spc;
            assert!(parse_boot(&odd).is_none(), "{why}: bps={bps} spc={spc}");
        }
        assert!(parse_boot(&a_boot_sector(512, 0)).is_none(), "an empty volume");
        let mut odd = a_boot_sector(512, 1000);
        odd[0x40] = 3; // 3 clusters per record: not a power of two
        assert!(parse_boot(&odd).is_none());
        // Too short to hold the fields, or all zeros: refused.
        assert!(parse_boot(&[0u8; 0x47]).is_none());
        assert!(parse_boot(&[0u8; BOOT_BYTES]).is_none());
    }

    #[test]
    fn the_first_record_is_read_in_whole_sectors() {
        // A volume only serves whole sectors, and the read must hold a whole record too.
        let units = [read_unit(1024, 512), read_unit(4096, 512), read_unit(1024, 4096), read_unit(4096, 4096), read_unit(1024, 1024)];
        assert_eq!(units, [1024, 4096, 4096, 4096, 1024]);
        for (record, sector) in [(1024usize, 512usize), (1024, 4096), (4096, 512)] {
            let unit = read_unit(record, sector);
            assert!(unit.is_multiple_of(record) && unit.is_multiple_of(sector));
        }
        // A 1 KB record of a 4K-native volume, read inside its 4 KB sector: the rest of the sector is not its.
        let mut sector = vec![0u8; read_unit(RS, 4096)];
        sector[..RS].copy_from_slice(&file_rec(5, "notes.txt", 900, 1_700_000_000));
        let rec = parse_record(&mut sector[..RS], RS, true).unwrap();
        assert_eq!((rec.in_use, rec.name.as_deref(), rec.size), (true, Some("notes.txt"), Some(900)));
    }

    #[test]
    fn the_sector_size_comes_from_the_record() {
        assert_eq!(sector_size(1024, 3), Some(512), "1024-byte records: two 512-byte sectors");
        assert_eq!(sector_size(4096, 9), Some(512), "4096-byte records on 512-byte sectors");
        assert_eq!(sector_size(4096, 2), Some(4096), "4096-byte records on a 4K-native drive");
        // Anything else is not a geometry NTFS writes.
        assert_eq!(sector_size(1024, 2), None, "1024-byte sectors");
        assert_eq!(sector_size(1024, 1), None, "no sector to protect");
        assert_eq!(sector_size(1024, 0), None);
        assert_eq!(sector_size(1024, 5), None, "256-byte sectors");
        assert_eq!(sector_size(4096, 3), None, "2048-byte sectors");
    }

    #[test]
    fn records_written_for_4k_sectors_are_parsed() {
        // A 4096-byte record made of one 4096-byte sector: one fix-up pair protects its last two bytes.
        let mut r = vec![0u8; 4096];
        r[0..4].copy_from_slice(b"FILE");
        r[4..6].copy_from_slice(&0x30u16.to_le_bytes()); // update sequence at 0x30
        r[6..8].copy_from_slice(&2u16.to_le_bytes()); // USA count: one sector plus the check value
        r[0x2C..0x30].copy_from_slice(&0u32.to_le_bytes()); // record number 0
        r[0x14..0x16].copy_from_slice(&0x34u16.to_le_bytes()); // first attribute, after the USA
        r[0x16..0x18].copy_from_slice(&1u16.to_le_bytes());
        let name = file_name(5, "on a 4K drive.txt", 1);
        r[0x30 + 4..0x30 + 4 + name.len()].copy_from_slice(&name);
        r[0x30 + 4 + name.len()..0x30 + 8 + name.len()].copy_from_slice(&ATTR_END.to_le_bytes());
        r[0x18..0x1C].copy_from_slice(&((0x30 + 8 + name.len()) as u32).to_le_bytes());
        let (check, saved) = ([0x78u8, 0x56], [r[4094], r[4095]]);
        r[0x30..0x32].copy_from_slice(&check);
        r[0x32..0x34].copy_from_slice(&saved);
        r[4094..4096].copy_from_slice(&check);
        let rec = parse_record(&mut r, 4096, false).unwrap();
        assert_eq!(rec.name.as_deref(), Some("on a 4K drive.txt"));
        let mut torn = r.clone();
        torn[4094] ^= 0xFF;
        assert!(parse_record(&mut torn, 4096, false).is_none(), "torn sector");
    }

    #[test]
    fn the_mft_size_must_agree_with_its_extents_and_fit_the_volume() {
        // 1 GiB of MFT on a volume with room for it: a million records of 1024 bytes.
        assert_eq!(mft_records(1 << 30, 1 << 30, 1024, 100 << 30), Ok(1 << 20));
        // Extents are never shorter than the data they hold: a size beyond them is a corrupt value.
        assert_eq!(mft_records(500 << 30, 4 << 30, 1024, 900 << 30), Err("$MFT size disagrees with its extents".into()));
        // Nothing on the volume can be larger than the volume.
        assert_eq!(mft_records(4 << 30, 4 << 30, 1024, 1 << 30), Err("$MFT is larger than its volume".into()));
        assert_eq!(mft_records(0, 1 << 30, 1024, 1 << 30), Err("$MFT size disagrees with its extents".into()));
        assert_eq!(mft_records(1 << 30, u64::MAX, 1024, u64::MAX), Ok(1 << 20), "extents as large as numbers go still fit an endless volume");
    }

    #[test]
    fn extent_lengths_are_added_without_wrapping() {
        let run = |len| Run { lcn: Some(1), len };
        assert_eq!(run_bytes(&[run(2), run(3)], 4096), Some(5 * 4096));
        assert_eq!(run_bytes(&[run(u64::MAX), run(4096)], 4096), None);
        assert_eq!(run_bytes(&[], 4096), Some(0));
    }

    #[test]
    fn sizes_of_a_corrupt_volume_are_clamped_not_wrapped() {
        let mut recs: Vec<Option<Record>> = vec![None; 40];
        recs[5] = parsed(dir_rec(5, "."));
        let huge = (1u64 << 63) + 5; // two of them do not fit in a total
        recs[24] = parsed(file_rec(5, "a", huge, 0));
        recs[25] = parsed(file_rec(5, "b", huge, 0));
        let t = build_tree(recs, "F:\\");
        assert_eq!(t.root().unwrap().size, u64::MAX, "the folder total saturates instead of wrapping to a small number");
    }

    #[test]
    fn sparse_nonresident_data_uses_compressed_size_field() {
        let mut a = vec![0u8; 0x50];
        a[0..4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        a[4..8].copy_from_slice(&(0x50u32).to_le_bytes());
        a[8] = 1; // non-resident
        a[12..14].copy_from_slice(&0x8000u16.to_le_bytes()); // FLAG_SPARSE
        a[0x20..0x22].copy_from_slice(&0x48u16.to_le_bytes());
        a[0x28..0x30].copy_from_slice(&(1024 * 1024u64).to_le_bytes()); // AllocatedSize
        a[0x30..0x38].copy_from_slice(&(1024 * 1024u64).to_le_bytes()); // DataSize
        a[0x40..0x48].copy_from_slice(&4096u64.to_le_bytes()); // CompressedSize (actual on disk)
        a[0x48..0x4C].copy_from_slice(&[0x11, 0x01, 0x10, 0]);
        let mut raw = record(1, 0, vec![std_info(10, 0x200), file_name(5, "sparse.img", 1), a]);
        let rec = parse_record(&mut raw, RS, false).unwrap();
        assert_eq!((rec.size, rec.alloc), (Some(1024 * 1024), Some(4096)));
    }

    fn parsed(mut raw: Vec<u8>) -> Option<Record> {
        parse_record(&mut raw, RS, false)
    }

    #[test]
    fn builds_tree_with_aggregation() {
        // 5 root, 24 docs (dir in root), 25 a.txt in docs, 26 b.bin in root, 27 sub in docs, 28 c in sub, 29 orphan
        let mut recs: Vec<Option<Record>> = vec![None; 40];
        recs[5] = parsed(dir_rec(5, "."));
        recs[24] = parsed(dir_rec(5, "docs"));
        recs[25] = parsed(file_rec(24, "a.txt", 100, 10));
        recs[26] = parsed(file_rec(5, "b.bin", 4000, 20));
        recs[27] = parsed(dir_rec(24, "sub"));
        recs[28] = parsed(file_rec(27, "c", 7, 30));
        recs[29] = parsed(file_rec(999, "orphan", 55, 0));
        recs[3] = parsed(file_rec(5, "$Volume", 77, 0)); // metadata: skipped
        let t = build_tree(recs, "C:\\");
        let root = t.root().unwrap();
        assert_eq!(t.name(Tree::ROOT), "C:\\");
        assert_eq!((root.size, root.files, root.dirs), (4107, 3, 2));
        let docs = t.find_child(0, "docs").unwrap();
        assert_eq!((t.get(docs).size, t.get(docs).files, t.get(docs).dirs), (107, 2, 1));
        let sub = t.find_child(docs, "sub").unwrap();
        let c = t.find_child(sub, "c").unwrap();
        assert_eq!(t.path_of(c), PathBuf::from("C:\\").join("docs").join("sub").join("c"));
        assert_eq!(t.get(c).alloc, 4096);
        assert!(t.find_child(0, "orphan").is_none());
        assert!(t.find_child(0, "$Volume").is_none());
        assert_eq!(t.get(docs).modified, 1_000);
    }

    #[test]
    fn hard_linked_files_are_listed_under_every_parent_and_counted_per_name() {
        // 24 a (dir), 25 b (dir), 26 one file with 3 names: a/x, a/y (same directory), b/z
        let mut recs: Vec<Option<Record>> = vec![None; 40];
        recs[5] = parsed(dir_rec(5, "."));
        recs[24] = parsed(dir_rec(5, "a"));
        recs[25] = parsed(dir_rec(5, "b"));
        recs[26] = parsed(record(
            1,
            0,
            vec![std_info(7, 0x20), file_name(24, "x", 1), file_name(24, "y", 1), file_name(25, "z", 1), attr_data_nonres(8192, 8000, &[0x11, 0x02, 0x10, 0])],
        ));
        let t = build_tree(recs, "D:\\");
        let (a, b) = (t.find_child(0, "a").unwrap(), t.find_child(0, "b").unwrap());
        for (dir, name) in [(a, "x"), (a, "y"), (b, "z")] {
            let f = t.find_child(dir, name).unwrap_or_else(|| panic!("{name} missing"));
            assert_eq!((t.get(f).size, t.get(f).alloc, t.get(f).modified), (8000, 8192, 7));
        }
        // like a directory walk, every name counts
        assert_eq!((t.get(a).files, t.get(a).size), (2, 16000));
        assert_eq!((t.get(b).files, t.get(b).size), (1, 8000));
        assert_eq!((t.root().unwrap().files, t.root().unwrap().size), (3, 24000));
        // secondary hard links are flagged so deduplicated disk usage is exact
        assert_eq!(t.hardlink_dup_stats(Tree::ROOT), (2, 16384));
        assert_eq!(t.unique_alloc(Tree::ROOT), 8192);
    }

    #[test]
    fn names_in_an_extension_record_become_links() {
        let mut recs: Vec<Option<Record>> = vec![None; 40];
        recs[5] = parsed(dir_rec(5, "."));
        recs[24] = parsed(dir_rec(5, "a"));
        recs[30] = parsed(record(1, 0, vec![std_info(1, 0x20), file_name(5, "first", 1), attr_data_nonres(4096, 10, &[0x11, 0x01, 0x10, 0])]));
        recs[31] = parsed(record(1, 30, vec![file_name(24, "second", 1)]));
        let t = build_tree(recs, "D:\\");
        assert!(t.find_child(0, "first").is_some());
        let a = t.find_child(0, "a").unwrap();
        assert!(t.find_child(a, "second").is_some());
        assert_eq!(t.root().unwrap().files, 2);
    }

    #[test]
    fn extension_record_data_is_merged() {
        let mut recs: Vec<Option<Record>> = vec![None; 40];
        recs[5] = parsed(dir_rec(5, "."));
        // base record without $DATA, extension record (base=30) carries it
        recs[30] = parsed(record(1, 0, vec![std_info(1, 0x20), file_name(5, "big.iso", 1)]));
        recs[31] = parsed(record(1, 30, vec![attr_data_nonres(8192, 8000, &[0x11, 0x02, 0x10, 0])]));
        let t = build_tree(recs, "D:\\");
        let f = t.find_child(0, "big.iso").unwrap();
        assert_eq!((t.get(f).size, t.get(f).alloc), (8000, 8192));
        assert_eq!(t.root().unwrap().files, 1);
    }

    #[test]
    fn cycles_do_not_hang() {
        let mut recs: Vec<Option<Record>> = vec![None; 40];
        recs[5] = parsed(dir_rec(5, "."));
        recs[24] = parsed(dir_rec(25, "a"));
        recs[25] = parsed(dir_rec(24, "b"));
        let t = build_tree(recs, "E:\\");
        assert_eq!(t.nodes.len(), 1); // detached cycle is not reachable from the root
    }

    #[test]
    fn volume_letter_detection() {
        assert_eq!(volume_letter(Path::new("c:\\")), Some('C'));
        assert_eq!(volume_letter(Path::new("D:")), Some('D'));
        assert_eq!(volume_letter(Path::new("C:\\Users")), None);
        assert_eq!(volume_letter(Path::new("/tmp")), None);
    }

    #[test]
    fn fallback_when_not_usable() {
        let p = Progress::default();
        let c = AtomicBool::new(false);
        let err = |root: &str| try_fast_scan(Path::new(root), &p, &c, &[]).err().unwrap();
        if cfg!(windows) {
            assert_eq!(err("C:\\Users"), FastScanError::NeedsDrive);
            if !is_elevated() {
                assert_eq!(err("C:\\"), FastScanError::NeedsAdmin);
            }
        } else {
            assert_eq!(err("C:\\"), FastScanError::OnlyWindows);
        }
    }

    /// Deterministic random numbers (splitmix64): the same mutations at every run, so a failure is
    /// reproducible from its seed.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    /// The contract of every parser here, on volumes no one has ever written: malformed bytes may be
    /// refused (`None`, fewer runs, an empty tree) but must never panic, hang or read out of bounds.
    #[test]
    fn mutated_records_never_panic_or_hang() {
        let mut rng = Rng(0x5EED_1234);
        let seeds = [file_rec(5, "report.pdf", 5000, 1_700_000_000), dir_rec(5, "some folder"), record(3, 0, vec![std_info(1, 0x10), file_name(5, "x", 1), file_name(6, "y", 1)])];
        let mut parsed_ok = 0;
        for _ in 0..40_000 {
            let mut bytes = seeds[rng.below(seeds.len())].clone();
            // One of: flip a bit, set a byte, zero a range, cut the end, or fill with random bytes.
            match rng.below(5) {
                0 => {
                    let i = rng.below(bytes.len());
                    bytes[i] ^= 1 << rng.below(8);
                }
                1 => {
                    let i = rng.below(bytes.len());
                    bytes[i] = rng.next() as u8;
                }
                2 => {
                    let (a, n) = (rng.below(bytes.len()), rng.below(64));
                    let end = (a + n).min(bytes.len());
                    bytes[a..end].fill(0);
                }
                3 => bytes.truncate(rng.below(bytes.len())),
                _ => bytes.iter_mut().for_each(|b| *b = rng.next() as u8),
            }
            let len = bytes.len();
            let want_runs = rng.below(2) == 0;
            if let Some(r) = parse_record(&mut bytes, RS, want_runs) {
                parsed_ok += 1;
                assert!(r.name.as_ref().is_none_or(|n| n.len() <= 255 * 4), "a name is at most 255 UTF-16 units");
                assert!(r.links.len() <= 255 && r.runs.len() <= RS, "nothing is longer than the record it came from");
            }
            assert_eq!(bytes.len(), len, "the parser does not resize its input");
        }
        assert!(parsed_ok > 1_000, "most single-byte changes are still readable records ({parsed_ok})");
    }

    #[test]
    fn random_boot_sectors_only_yield_real_geometries() {
        let mut rng = Rng(0xB007_5EED);
        let mut accepted = 0;
        for _ in 0..60_000 {
            let mut b = a_boot_sector(512, 61_440_000);
            match rng.below(4) {
                0 => b[rng.below(0x48)] ^= 1 << rng.below(8),
                1 => b[..0x48].iter_mut().for_each(|x| *x = rng.next() as u8),
                2 => b[0x0D] = rng.next() as u8,
                _ => b[0x40] = rng.next() as u8,
            }
            if let Some(boot) = parse_boot(&b) {
                accepted += 1;
                assert!(boot.bytes_per_cluster.is_power_of_two() && (512..=4096 * 128).contains(&boot.bytes_per_cluster));
                assert!(boot.record_size.is_power_of_two() && boot.record_size.is_multiple_of(512) && (512..=64 * 1024).contains(&boot.record_size));
                assert!(boot.total_sectors > 0);
            }
        }
        assert!(accepted > 10, "unmutated fields keep being accepted ({accepted})");
    }

    #[test]
    fn random_run_lists_and_trees_never_panic_or_hang() {
        let mut rng = Rng(0xCA11_AB1E);
        for _ in 0..40_000 {
            let len = rng.below(64);
            let bytes: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
            let runs = parse_runs(&bytes);
            assert!(runs.len() <= len, "a run needs at least one byte");
        }
        // Trees out of mutated records: the walk must end, and every parent must come before its
        // children (the totals are summed in that order).
        let base = [file_rec(5, "a", 10, 1), file_rec(24, "b", 20, 2), dir_rec(5, "d"), dir_rec(24, "e")];
        for _ in 0..3_000 {
            let mut recs: Vec<Option<Record>> = vec![None; 64];
            recs[5] = parsed(dir_rec(5, "."));
            for r in recs.iter_mut().skip(6) {
                let mut bytes = base[rng.below(base.len())].clone();
                // Mostly the header: parent, base and flags.
                let i = if rng.below(3) == 0 { rng.below(0x30) } else { rng.below(bytes.len()) };
                bytes[i] = rng.next() as u8;
                *r = parse_record(&mut bytes, RS, false);
            }
            let t = build_tree(recs, "G:\\");
            assert!(t.nodes.len() <= 1 + 64 * 256, "a record gives at most one node per name it has");
            assert!(t.nodes.iter().enumerate().skip(1).all(|(i, n)| (n.parent as usize) < i), "parents precede children");
            assert!(t.nodes.iter().all(|n| n.child_start as usize + n.child_len as usize <= t.kids.len()), "child ranges stay inside the list");
        }
    }
}
