//! Diagnostics (`VICTORY_WC_STATS=1`): how much of what is copied up to the
//! card and back into title memory lies in memory the title asked for as
//! write-combined or uncached, which the console's CPU writes but does not
//! read back (as PC titles keep their per-frame rings in memory they only
//! write). XMem reports every protection the title asks for
//! ([`title_memory_protection`]); copies are counted by the title address
//! they start at, against the newest protection asked for there.
//!
//! Off, every call returns at once. On, a copy costs a read lock and a
//! map lookup.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};

/// Kinds of title memory, by what the title asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Kind {
    /// No protection was ever noted there (host memory, or memory the
    /// runtime gave the title another way).
    Unknown = 0,
    /// Cached for the CPU (no write-combining or uncached bit).
    Cached = 1,
    /// The console's write-combined bit (0x400).
    WriteCombined = 2,
    /// The console's uncached bit (0x200).
    Uncached = 3,
}

const KINDS: usize = 4;
const NAMES: [&str; KINDS] = ["unknown", "cached", "write-combined", "uncached"];

/// The console's protection bits for how the CPU reaches memory.
const UNCACHED: u32 = 0x200;
const WRITE_COMBINED: u32 = 0x400;

/// Memory classes of title memory by the protection the title asked for
/// (GDK `XMemVirtualAlloc`, graphics memory overview): who may read what
/// the GPU writes there, on the console.
pub(crate) mod mem_class {
    /// No protection known for the address (not the title's XMem memory).
    pub const UNKNOWN: usize = 0;
    /// `PAGE_GRAPHICS_READONLY` / `EXECUTE` / `EXECUTE_READ`: shaders cannot write it.
    pub const GPU_READONLY: usize = 1;
    /// `PAGE_WRITECOMBINE` with a GPU-writable bit ("garlic"): the CPU writes
    /// it and reads it only uncached, which titles avoid.
    pub const WRITE_COMBINED: usize = 2;
    /// `PAGE_GRAPHICS_COHERENT` ("onion"): CPU cached and GPU coherent, the
    /// memory made for the CPU to read what the GPU wrote.
    pub const COHERENT: usize = 3;
    /// CPU cached, GPU-writable, not coherent ("cached garlic", 0x2004): the
    /// CPU may read GPU writes only after the title's own GPU L2 write-back.
    pub const NONCOHERENT: usize = 4;
    /// No GPU bits (`PAGE_READWRITE` alone, `PAGE_GRAPHICS_NOACCESS`): the
    /// GPU reaches it only through another mapping of the same pages.
    pub const CPU_ONLY: usize = 5;
    pub const COUNT: usize = 6;
    pub const NAMES: [&str; COUNT] = ["unknown", "gpu-ro", "wc", "coherent", "noncoherent", "cpu-only"];

    pub fn of_protection(p: u32) -> usize {
        const RO: u32 = 0x1000 | 0x4000 | 0x8000;
        const RW: u32 = 0x2000 | 0x1_0000;
        if p & RW != 0 {
            if p & 0x2_0000 != 0 {
                COHERENT
            } else if p & 0x400 != 0 {
                WRITE_COMBINED
            } else {
                NONCOHERENT
            }
        } else if p & RO != 0 {
            GPU_READONLY
        } else {
            CPU_ONLY
        }
    }
}

/// The protection the title last asked for each range of its memory, as
/// non-overlapping `start -> (end, protection)` ([`title_memory_protection`]).
static PROTECTIONS: RwLock<BTreeMap<u64, (u64, u32)>> = RwLock::new(BTreeMap::new());

/// Takes `[a, b)` out of the records, keeping the parts of ranges outside it.
fn cut_protections(all: &mut BTreeMap<u64, (u64, u32)>, a: u64, b: u64) {
    let hit: Vec<(u64, u64, u32)> =
        all.range(..b).rev().take_while(|(_, (e, _))| *e > a).map(|(&s, &(e, p))| (s, e, p)).collect();
    for (s, e, p) in hit {
        all.remove(&s);
        if s < a {
            all.insert(s, (a, p));
        }
        if e > b {
            all.insert(b, (e, p));
        }
    }
}

/// The title let go of `[at, at + len)` (`len` 0: of the record at `at`).
pub(crate) fn protection_freed(at: usize, len: usize) {
    let mut all = PROTECTIONS.write().unwrap_or_else(|e| e.into_inner());
    if len == 0 {
        all.remove(&(at as u64));
    } else {
        cut_protections(&mut all, at as u64, (at as u64).saturating_add(len as u64));
    }
}

/// `[address, address + len)` cut where its memory class changes.
pub(crate) fn class_pieces(address: u64, len: u64) -> Vec<(u64, u64, usize)> {
    let end = address.saturating_add(len);
    let all = PROTECTIONS.read().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<(u64, u64, usize)> = Vec::new();
    let mut push = |a: u64, b: u64, c: usize| {
        if a >= b {
            return;
        }
        match out.last_mut() {
            Some(last) if last.2 == c && last.1 == a => last.1 = b,
            _ => out.push((a, b, c)),
        }
    };
    let mut at = address;
    let first = all.range(..address).next_back().filter(|(_, (e, _))| *e > address);
    for (&s, &(e, p)) in first.into_iter().chain(all.range(address..end)) {
        if s > at {
            push(at, s.min(end), mem_class::UNKNOWN);
        }
        let lo = at.max(s);
        let hi = end.min(e);
        if lo < hi {
            push(lo, hi, mem_class::of_protection(p));
            at = hi;
        }
        if at >= end {
            break;
        }
    }
    if at < end {
        push(at, end, mem_class::UNKNOWN);
    }
    out
}

/// Whether the per-class counters run (`VICTORY_UNIFIED_STATS=1`).
pub(crate) fn unified_stats() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_UNIFIED_STATS").is_some_and(|v| v == "1"))
}

/// Shader-written bytes per memory class since the last frame-rate line:
/// [0] declared, [1] given to the copy-back, [2] left on the card.
static CLASS_BYTES: [[AtomicU64; mem_class::COUNT]; 3] =
    [const { [const { AtomicU64::new(0) }; mem_class::COUNT] }; 3];

/// Bytes declared written that the class rule would have left on the card
/// but another copy holds, so they were copied back.
static ALIASED_BACK: AtomicU64 = AtomicU64::new(0);

/// Which memory classes still get shader writes copied back to title memory
/// (`VICTORY_UNIFIED_BACK`, a comma list of class names, `all`, or unset:
/// every class, as before).
pub(crate) fn unified_back() -> Option<[bool; mem_class::COUNT]> {
    static KEEP: OnceLock<Option<[bool; mem_class::COUNT]>> = OnceLock::new();
    *KEEP.get_or_init(|| {
        let v = std::env::var("VICTORY_UNIFIED_BACK").ok()?;
        if v.trim().is_empty() || v.trim() == "all" {
            return None;
        }
        let mut keep = [false; mem_class::COUNT];
        for name in v.split(',').map(str::trim) {
            match mem_class::NAMES.iter().position(|n| *n == name) {
                Some(i) => keep[i] = true,
                None => tracing::warn!(name, "VICTORY_UNIFIED_BACK: no such memory class"),
            }
        }
        tracing::info!(
            kept = mem_class::NAMES.iter().zip(keep).filter(|(_, k)| *k).map(|(n, _)| *n).collect::<Vec<_>>().join(","),
            "VICTORY_UNIFIED_BACK: shader writes copied back only in these memory classes"
        );
        Some(keep)
    })
}

/// Whether `VICTORY_WC_PIECES=1` or `2` is set.
fn wc_pieces() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WC_PIECES").is_some_and(|v| v == "1" || v == "2"))
}

/// `VICTORY_WC_PIECES=2`: the floor also takes write-combined pieces of copies
/// outside the card's memory.
fn wc_pieces_any() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WC_PIECES").is_some_and(|v| v == "2"))
}

/// `VICTORY_WC_NO_BACK_PC=1`: write-combined skip also applies to copies in PC memory.
fn wc_no_back_pc() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WC_NO_BACK_PC").is_some_and(|v| v == "1"))
}

/// Whether [`filter_gpu_write`] copies back what another copy holds
/// (`VICTORY_UNIFIED_ALIAS`, on unless `0`).
fn unified_alias() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_UNIFIED_ALIAS").is_none_or(|v| v != "0"))
}

/// Copies [`filter_gpu_write`] checks for other holders of (`VICTORY_UNIFIED_ALIAS_MAX`,
/// bytes, 1 MiB unless given).
fn unified_alias_max() -> u64 {
    static MAX: OnceLock<u64> = OnceLock::new();
    *MAX.get_or_init(|| {
        std::env::var("VICTORY_UNIFIED_ALIAS_MAX")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(1 << 20)
    })
}

/// Whether title memory is sorted by kind: for the stats, or for
/// [`no_back`], which needs to know it.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("VICTORY_WC_STATS").is_some_and(|v| v == "1")
            || no_back()
            || unified_back().is_some()
            || unified_stats()
    })
}

/// `VICTORY_WC_NO_BACK=1` (off by default): what shaders write into title
/// memory the title asked for as write-combined is not copied back into it.
/// The card's side keeps it, as a PC title keeps what its GPU writes: the
/// console's CPU does not read such memory back (belorx_8: all 46 MB a frame
/// of the copy-back went there). Such a range is not declared as written at
/// all (no snapshot, no compare, no copy back); it is noted as the card's
/// ([`crate::shadow::Shadow::card_owns`]) so that a refresh of a copy whose
/// writes are not watched does not put the title's old bytes over it.
/// Where the copy is watched, pages the CPU writes are still sent up: its
/// newer bytes win, as they do today.
///
/// Ranges under `VICTORY_WC_NO_BACK_MIN_BYTES` (or `VICTORY_WC_NO_BACK_MIN_KB`,
/// 64 KiB by default) are copied back as before: the few results the title's
/// CPU does read (the walls' culling, small read-outs, exposure) are small.
pub(crate) fn no_back() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WC_NO_BACK").is_some_and(|v| v == "1"))
}

fn no_back_min() -> usize {
    static MIN: OnceLock<usize> = OnceLock::new();
    *MIN.get_or_init(|| {
        if let Some(bytes) =
            std::env::var("VICTORY_WC_NO_BACK_MIN_BYTES").ok().and_then(|v| v.trim().parse::<usize>().ok())
        {
            return bytes;
        }
        std::env::var("VICTORY_WC_NO_BACK_MIN_KB").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(64) << 10
    })
}

/// Whether `VICTORY_UNIFIED_BACK`, `VICTORY_UNIFIED_STATS`, or `VICTORY_WC_NO_BACK`
/// needs per-write filtering.
#[inline]
pub(crate) fn filter_active() -> bool {
    unified_back().is_some() || unified_stats() || no_back()
}

/// Filters a shader write to `[address, address + len)` of `shadow`: returns
/// the subranges `(at, bytes)` to keep for copy-back, and marks any subranges
/// left on the host side via `shadow.card_owns(...)`.
pub(crate) fn filter_gpu_write(
    shadow: &crate::shadow::Shadow,
    address: usize,
    len: usize,
) -> Vec<(usize, usize)> {
    if len == 0 {
        return Vec::new();
    }
    let keep = unified_back();
    if let Some(keep) = keep {
        let shadow_len = shadow.span().1 as usize;
        let carded = shadow.carded();
        let wc_left = if wc_pieces_any() {
            no_back() && shadow_len >= no_back_min()
        } else {
            (carded || wc_no_back_pc())
                && no_back()
                && shadow_len >= no_back_min()
                && (wc_pieces() || range_is_wc(address, len))
        };
        let pieces = class_pieces(address as u64, len as u64);
        let mut out = Vec::with_capacity(pieces.len());
        for (a, b, c) in pieces {
            CLASS_BYTES[0][c].fetch_add(b - a, Ordering::Relaxed);
            let left_here = !keep[c] || (wc_left && c == mem_class::WRITE_COMBINED);
            let aliased = left_here
                && unified_alias()
                && shadow.span().1 < unified_alias_max()
                && crate::shadow::shared_with_others(shadow, a, b);
            if aliased {
                ALIASED_BACK.fetch_add(b - a, Ordering::Relaxed);
            }
            if !left_here || aliased {
                CLASS_BYTES[1][c].fetch_add(b - a, Ordering::Relaxed);
                out.push((a as usize, (b - a) as usize));
            } else {
                CLASS_BYTES[2][c].fetch_add(b - a, Ordering::Relaxed);
                shadow.card_owns(a as usize, (b - a) as usize);
            }
        }
        return out;
    }
    // `VICTORY_UNIFIED_BACK` unset: existing `VICTORY_WC_NO_BACK` path (+ optional PC-memory flag).
    let allow_pc = wc_no_back_pc();
    let skip = if allow_pc && no_back() && !shadow.carded() {
        range_is_wc(address, len)
            && len >= no_back_min()
            && !(unified_alias()
                && shadow.span().1 < unified_alias_max()
                && crate::shadow::shared_with_others(shadow, address as u64, (address + len) as u64))
    } else {
        skip_back(address, len, shadow.carded(), shadow.watched_known())
    };
    if unified_stats() {
        for (a, b, c) in class_pieces(address as u64, len as u64) {
            CLASS_BYTES[0][c].fetch_add(b - a, Ordering::Relaxed);
            CLASS_BYTES[if skip { 2 } else { 1 }][c].fetch_add(b - a, Ordering::Relaxed);
        }
    }
    if skip {
        shadow.card_owns(address, len);
        Vec::new()
    } else {
        vec![(address, len)]
    }
}

/// For the frame-rate line (`VICTORY_UNIFIED_STATS=1`): shader writes per
/// memory class, MB a frame: declared, given to the copy-back, left on the
/// host side; and those copied back because another copy holds them.
pub(crate) fn class_line(frames: f64) {
    if !unified_stats() {
        return;
    }
    let take = |k: usize| -> Vec<f64> {
        CLASS_BYTES[k].iter().map(|c| c.swap(0, Ordering::Relaxed) as f64 / frames.max(1.0) / 1e6).collect()
    };
    let (declared, back, left) = (take(0), take(1), take(2));
    let aliased = ALIASED_BACK.swap(0, Ordering::Relaxed) as f64 / frames.max(1.0) / 1e6;
    if declared.iter().all(|&v| v == 0.0) {
        return;
    }
    let row = |v: &[f64]| {
        mem_class::NAMES.iter().zip(v).map(|(n, v)| format!("{n} {v:.1}")).collect::<Vec<_>>().join(", ")
    };
    tracing::info!(
        "unified memory: shader writes per frame by memory class, MB: declared [{}]; to copy back [{}]; left on the host side [{}]; copied back as another copy holds them {aliased:.1}",
        row(&declared),
        row(&back),
        row(&left)
    );
}

/// Declared writes left to the card ([`skip_back`]) and small ones kept,
/// in declared bytes (not bytes shaders changed); then refreshes that left
/// such ranges out because the memory is not watched (what the CPU wrote
/// there does not go up: [`unwatched`]), and their bytes; and bytes left to
/// a copy that is not in the card's memory ([`uncarded`]). Taken by
/// [`take`].
/// Then bytes kept as before because the copy is not known to be
/// write-watched, or is not in the card's memory ([`skip_back`]).
static SKIPPED: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];

/// Whether copies the card keeps ranges of send up only the dwords the
/// title changed (`VICTORY_WC_KEEP_STORES=1`; off: the parts written
/// since, whole, as for any copy). Whole, a part the CPU wrote in part goes
/// up with title memory's older bytes beside the CPU's, over what shaders
/// wrote there; dword by dword, a value the title writes over the same
/// value is not seen (a counter the CPU sets back to what title memory
/// still holds stays as the shaders left it).
pub(crate) fn keep_stores() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WC_KEEP_STORES").is_some_and(|v| v == "1"))
}

/// A refresh left out `bytes` the card keeps, the memory not being watched.
pub(crate) fn unwatched(bytes: u64) {
    SKIPPED[4].fetch_add(1, Ordering::Relaxed);
    SKIPPED[5].fetch_add(bytes, Ordering::Relaxed);
}

/// `bytes` were left to a copy in host memory, where a refresh of a part
/// the CPU wrote goes over what shaders wrote beside it.
pub(crate) fn uncarded(bytes: u64) {
    SKIPPED[6].fetch_add(bytes, Ordering::Relaxed);
}

/// Whether shaders' writes to `[address, address + len)` stay on the card
/// ([`no_back`]): the whole range lies in write-combined title memory and
/// is not small, and its copy is in the card's memory (`carded`) and known
/// to be write-watched (`watched`). Where the memory is not watched a
/// refresh cannot tell what the CPU wrote, and would either put title
/// memory's older bytes over the card's or never send the CPU's up; a copy
/// in host memory holds what shaders wrote itself, and a refresh of a part
/// the CPU wrote goes over it. Those are copied back as before.
pub(crate) fn skip_back(address: usize, len: usize, carded: bool, watched: bool) -> bool {
    if !no_back() || len == 0 {
        return false;
    }
    let wc = range_is_wc(address, len);
    if !wc {
        return false;
    }
    if len < no_back_min() {
        SKIPPED[2].fetch_add(1, Ordering::Relaxed);
        SKIPPED[3].fetch_add(len as u64, Ordering::Relaxed);
        return false;
    }
    if !carded || !watched {
        SKIPPED[if carded { 7 } else { 8 }].fetch_add(len as u64, Ordering::Relaxed);
        return false;
    }
    SKIPPED[0].fetch_add(1, Ordering::Relaxed);
    SKIPPED[1].fetch_add(len as u64, Ordering::Relaxed);
    true
}

/// A set of disjoint `[start, end)` ranges, joined where they touch.
#[derive(Default)]
pub(crate) struct Ranges(BTreeMap<usize, usize>);

impl Ranges {
    pub(crate) fn add(&mut self, from: usize, to: usize) {
        if from >= to {
            return;
        }
        let (mut from, mut to) = (from, to);
        // One that starts before and reaches `from` is joined.
        if let Some((&s, &e)) = self.0.range(..=from).next_back()
            && e >= from
        {
            if e >= to {
                return;
            }
            from = s;
        }
        let inside: Vec<usize> = self.0.range(from..=to).map(|(&s, _)| s).collect();
        for s in inside {
            if let Some(e) = self.0.remove(&s) {
                to = to.max(e);
            }
        }
        self.0.insert(from, to);
    }

    /// The ranges that overlap `[from, to)`.
    pub(crate) fn overlapping(&self, from: usize, to: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let first = self.0.range(..from).next_back().filter(|(_, e)| **e > from).map(|(&s, &e)| (s, e));
        first.into_iter().chain(self.0.range(from..to).map(|(&s, &e)| (s, e)))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Takes `[from, to)` out, cutting the ranges it overlaps.
    pub(crate) fn remove(&mut self, from: usize, to: usize) {
        if from >= to {
            return;
        }
        let cut: Vec<(usize, usize)> = self.overlapping(from, to).collect();
        for (s, e) in cut {
            self.0.remove(&s);
            if s < from {
                self.0.insert(s, from);
            }
            if e > to {
                self.0.insert(to, e);
            }
        }
    }

    /// Whether all of `[from, to)` is in the set.
    pub(crate) fn covers(&self, from: usize, to: usize) -> bool {
        from >= to || self.0.range(..=from).next_back().is_some_and(|(_, &e)| e >= to)
    }

    pub(crate) fn contains(&self, at: usize) -> bool {
        self.0.range(..=at).next_back().is_some_and(|(_, &e)| e > at)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.0.iter().map(|(&s, &e)| (s, e))
    }
}

/// Start of a range -> (end, kind); ranges never overlap.
fn ranges() -> &'static RwLock<BTreeMap<usize, (usize, Kind)>> {
    static RANGES: OnceLock<RwLock<BTreeMap<usize, (usize, Kind)>>> = OnceLock::new();
    RANGES.get_or_init(|| RwLock::new(BTreeMap::new()))
}

fn kind_of_protection(protect: u32) -> Kind {
    if protect & WRITE_COMBINED != 0 {
        Kind::WriteCombined
    } else if protect & UNCACHED != 0 {
        Kind::Uncached
    } else {
        Kind::Cached
    }
}

/// Bumped whenever [`ranges`] changes, so per-thread caches stay exact.
static EPOCH: AtomicU64 = AtomicU64::new(1);

const TL_SLOTS: usize = 16;

struct TlCache {
    epoch: u64,
    next: usize,
    entries: [(usize, usize, Kind); TL_SLOTS],
}

impl TlCache {
    const fn new() -> Self {
        Self { epoch: 0, next: 0, entries: [(0, 0, Kind::Unknown); TL_SLOTS] }
    }

    #[inline]
    fn sync(&mut self, epoch: u64) {
        if self.epoch != epoch {
            self.epoch = epoch;
            self.next = 0;
            self.entries = [(0, 0, Kind::Unknown); TL_SLOTS];
        }
    }

    #[inline]
    fn find(&self, address: usize) -> Option<(usize, usize, Kind)> {
        for &(start, end, k) in &self.entries {
            if address >= start && address < end {
                return Some((start, end, k));
            }
        }
        None
    }

    #[inline]
    fn insert(&mut self, start: usize, end: usize, k: Kind) {
        let i = self.next;
        self.entries[i] = (start, end, k);
        self.next = (i + 1) & (TL_SLOTS - 1);
    }
}

thread_local! {
    static KIND_CACHE: std::cell::RefCell<TlCache> = const { std::cell::RefCell::new(TlCache::new()) };
}

/// The title asked for `[at, at + len)` with the console's `protect`
/// (reserved, committed or allocated): the newest word on that range.
pub fn title_memory_protection(at: usize, len: usize, protect: u32) {
    if at == 0 || len == 0 {
        return;
    }
    // Always record raw console protection flags for memory-class lookups (`VICTORY_UNIFIED_BACK`).
    {
        let (a, b) = (at as u64, (at as u64).saturating_add(len as u64));
        let mut all = PROTECTIONS.write().unwrap_or_else(|e| e.into_inner());
        cut_protections(&mut all, a, b);
        all.insert(a, (b, protect));
    }
    if !on() {
        return;
    }
    let mut map = ranges().write().unwrap_or_else(|e| e.into_inner());
    insert(&mut map, at, at.saturating_add(len), kind_of_protection(protect));
    EPOCH.fetch_add(1, Ordering::SeqCst);
}

/// Puts `[from, to)` as `kind`, cutting what it overlaps.
fn insert(map: &mut BTreeMap<usize, (usize, Kind)>, from: usize, to: usize, kind: Kind) {
    // A range that starts before `from` and reaches into it keeps its head
    // (and its tail past `to`, if it reaches past).
    if let Some((&start, &(end, k))) = map.range(..from).next_back()
        && end > from
    {
        map.insert(start, (from, k));
        if end > to {
            map.insert(to, (end, k));
        }
    }
    // Ranges that start inside go; the last may keep its tail.
    let inside: Vec<usize> = map.range(from..to).map(|(&s, _)| s).collect();
    for start in inside {
        if let Some((end, k)) = map.remove(&start)
            && end > to
        {
            map.insert(to, (end, k));
        }
    }
    map.insert(from, (to, kind));
}

fn lookup_range(address: usize) -> Option<(usize, usize, Kind)> {
    let epoch = EPOCH.load(Ordering::Acquire);
    let cached = KIND_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.sync(epoch);
        cache.find(address)
    });
    if cached.is_some() {
        return cached;
    }
    let map = ranges().read().unwrap_or_else(|e| e.into_inner());
    let epoch_after = EPOCH.load(Ordering::Acquire);
    let found = match map.range(..=address).next_back() {
        Some((&start, &(end, k))) if address < end => Some((start, end, k)),
        _ => None,
    };
    drop(map);
    if let Some((start, end, k)) = found {
        KIND_CACHE.with(|c| {
            let mut cache = c.borrow_mut();
            cache.sync(epoch_after);
            cache.insert(start, end, k);
        });
    }
    found
}

#[inline]
fn range_is_wc(address: usize, len: usize) -> bool {
    let Some((_, end, k)) = lookup_range(address) else {
        return false;
    };
    if k != Kind::WriteCombined {
        return false;
    }
    let last = address + len - 1;
    if last < end {
        return true;
    }
    kind(last) == Kind::WriteCombined
}

pub(crate) fn kind(address: usize) -> Kind {
    lookup_range(address).map_or(Kind::Unknown, |(_, _, k)| k)
}

/// Bytes copied up to the card (refreshes, copies, fills), by kind, and
/// what of them were counted.
static UP: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];
/// Bytes put back into title memory from what shaders wrote, by kind.
static BACK: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];

/// `bytes` of title memory at `address` were copied up.
pub(crate) fn up(address: usize, bytes: u64) {
    if on() && bytes != 0 {
        UP[kind(address) as usize].fetch_add(bytes, Ordering::Relaxed);
    }
}

/// `bytes` were put back into title memory at `address`.
pub(crate) fn back(address: usize, bytes: u64) {
    if on() && bytes != 0 {
        BACK[kind(address) as usize].fetch_add(bytes, Ordering::Relaxed);
    }
}

/// MB per frame, by kind, copied up and copied back.
pub(crate) type Sample = Option<([f64; KINDS], [f64; KINDS], [f64; 9])>;

/// Takes the counters as the frame-rate line takes its own (every second,
/// over the same frames), so that the line printed beside it matches it.
pub(crate) fn take(frames: f64) -> Sample {
    if !on() {
        return None;
    }
    let take = |a: &[AtomicU64; KINDS]| -> [f64; KINDS] {
        std::array::from_fn(|i| a[i].swap(0, Ordering::Relaxed) as f64 / 1e6 / frames.max(1.0))
    };
    let per_frame = |v: u64| v as f64 / frames.max(1.0);
    let skipped = std::array::from_fn(|i| per_frame(SKIPPED[i].swap(0, Ordering::Relaxed)));
    Some((take(&UP), take(&BACK), skipped))
}

/// With the frame-rate line: what [`take`] took, and the title memory
/// noted of each kind.
pub(crate) fn log(sample: Sample) {
    let Some((up, back, skipped)) = sample else {
        return;
    };
    let mut noted = [0u64; KINDS];
    for (start, (end, k)) in ranges().read().unwrap_or_else(|e| e.into_inner()).iter() {
        noted[*k as usize] += (end - start) as u64;
    }
    let part = |v: &[f64; KINDS]| {
        (0..KINDS).map(|i| format!("{} {:.1}", NAMES[i], v[i])).collect::<Vec<_>>().join(", ")
    };
    tracing::info!(
        "title memory by what the title asked for (VICTORY_WC_STATS), MB per frame: copied up {}; copied back {}; \
         noted so far: {}",
        part(&up),
        part(&back),
        (0..KINDS).skip(1).map(|i| format!("{} {} MB", NAMES[i], noted[i] >> 20)).collect::<Vec<_>>().join(", ")
    );
    if no_back() {
        let [n, bytes, small, small_bytes, unwatched, unwatched_bytes, uncarded, kept_unwatched, kept_uncarded] = skipped;
        tracing::info!(
            "shaders' writes into write-combined title memory left on the card (VICTORY_WC_NO_BACK, under {} KiB kept), \
             per frame: {n:.0} declarations, {:.0} MB declared (a range counted each time it is declared); \
             small ones kept and copied back as before: {small:.0}, {:.1} MB declared; \
             refreshes that left them out, the memory not watched: {unwatched:.1}, {:.2} MB; \
             left to copies not in the card's memory: {:.2} MB; \
             kept as before, the copy not known to be watched: {:.1} MB, not in the card's memory: {:.1} MB declared",
            no_back_min() >> 10,
            bytes / 1e6,
            small_bytes / 1e6,
            unwatched_bytes / 1e6,
            uncarded / 1e6,
            kept_unwatched / 1e6,
            kept_uncarded / 1e6
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_protection_wins_and_cuts_older_ranges() {
        let mut map = BTreeMap::new();
        insert(&mut map, 0x1000, 0x9000, Kind::Cached);
        insert(&mut map, 0x3000, 0x5000, Kind::WriteCombined);
        let got: Vec<_> = map.iter().map(|(&s, &(e, k))| (s, e, k)).collect();
        assert_eq!(
            got,
            [(0x1000, 0x3000, Kind::Cached), (0x3000, 0x5000, Kind::WriteCombined), (0x5000, 0x9000, Kind::Cached)]
        );
        insert(&mut map, 0x2000, 0x6000, Kind::Uncached);
        let got: Vec<_> = map.iter().map(|(&s, &(e, k))| (s, e, k)).collect();
        assert_eq!(got, [(0x1000, 0x2000, Kind::Cached), (0x2000, 0x6000, Kind::Uncached), (0x6000, 0x9000, Kind::Cached)]);
    }

    #[test]
    fn ranges_remove_cuts_and_cover() {
        let mut r = Ranges::default();
        r.add(0, 100);
        r.add(200, 300);
        r.remove(50, 250);
        assert_eq!(r.iter().collect::<Vec<_>>(), vec![(0, 50), (250, 300)]);
        assert!(r.covers(10, 50) && !r.covers(10, 51) && r.covers(260, 300));
        assert!(r.contains(0) && !r.contains(50) && r.contains(299) && !r.contains(300));
        r.remove(0, 1000);
        assert!(r.is_empty());
    }

    #[test]
    fn ranges_join_and_answer_overlaps() {
        let mut r = Ranges::default();
        r.add(10, 20);
        r.add(30, 40);
        r.add(20, 25);
        r.add(12, 15);
        assert_eq!(r.0.iter().map(|(&s, &e)| (s, e)).collect::<Vec<_>>(), [(10, 25), (30, 40)]);
        assert_eq!(r.overlapping(0, 11).collect::<Vec<_>>(), [(10, 25)]);
        assert_eq!(r.overlapping(25, 30).collect::<Vec<_>>(), Vec::<(usize, usize)>::new());
        assert_eq!(r.overlapping(24, 31).collect::<Vec<_>>(), [(10, 25), (30, 40)]);
        r.add(5, 50);
        assert_eq!(r.0.iter().map(|(&s, &e)| (s, e)).collect::<Vec<_>>(), [(5, 50)]);
    }

    #[test]
    fn protection_bits_pick_the_kind() {
        assert_eq!(kind_of_protection(0x2404), Kind::WriteCombined);
        assert_eq!(kind_of_protection(0x2204), Kind::Uncached);
        assert_eq!(kind_of_protection(0x22004), Kind::Cached);
    }
}
