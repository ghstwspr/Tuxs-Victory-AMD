//! Thread locals without a process-wide lock on every access.
//!
//! On `x86_64-pc-windows-gnu`, std keeps thread locals in OS keys
//! (`TlsGetValue`), and every access to one calls
//! `std::sys::thread_local::guard::windows::enable` (`LazyKey::force`: the
//! values are boxed, so every key has a destructor). `enable` increments and
//! decrements one process-wide counter (`ACTIVE_ENABLE_CALLS`, locked
//! instructions on one cache line every busy thread shares) and calls
//! `FlsSetValue`. Its work is done after the first call on a thread (the
//! thread's FLS slot is set, so its destructors run when it exits); every
//! later call only fights the other threads for that line: 17% of the
//! recording threads' time and 5% of the submitting thread's (Nov 28).
//!
//! [`install`] puts a jump at the start of `enable` to [`once_per_thread`],
//! which hands the first call on each thread to the original and returns
//! from the others. `enable` is found by name in the executable's COFF
//! symbols, and only patched when its first instructions are the ones
//! expected; otherwise nothing is changed. `VICTORY_FAST_TLS=0`: not
//! installed.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

const MANGLED_TAIL: &[u8] = b"12thread_local5guard7windows6enable";

/// push rbp; push rsi; push rdi; sub rsp, 0x30; lea rbp, [rsp + 0x30]
const PROLOGUE: [u8; 12] = [0x55, 0x56, 0x57, 0x48, 0x83, 0xec, 0x30, 0x48, 0x8d, 0x6c, 0x24, 0x30];
/// lock inc dword ptr [rip + disp32], right after the prologue.
const LOCK_INC: [u8; 3] = [0xf0, 0xff, 0x05];
/// Bytes of the original replaced: the prologue and the `lock inc`.
const REPLACED: usize = 19;

/// Our TLS slot (`TlsAlloc`), plus one: zero until installed.
static SLOT: AtomicU32 = AtomicU32::new(0);
/// The original `enable`, run from a copy of its first instructions.
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut u8;
    fn TlsAlloc() -> u32;
    fn TlsGetValue(index: u32) -> *mut u8;
    fn TlsSetValue(index: u32, value: *mut u8) -> i32;
    fn VirtualAlloc(at: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
    fn VirtualProtect(at: *mut u8, size: usize, protect: u32, old: *mut u32) -> i32;
    fn FlushInstructionCache(process: isize, at: *const u8, size: usize) -> i32;
}

const MEM_COMMIT_RESERVE: u32 = 0x3000;
const PAGE_EXECUTE_READWRITE: u32 = 0x40;
const TLS_OUT_OF_INDEXES: u32 = u32::MAX;

/// Where `enable` jumps once installed. No std thread locals in here.
extern "C" fn once_per_thread() {
    let slot = SLOT.load(Ordering::Relaxed).wrapping_sub(1);
    // SAFETY: our slot, allocated before the jump was put in.
    if unsafe { TlsGetValue(slot) }.is_null() {
        // SAFETY: as above; any non-null value says "done".
        unsafe { TlsSetValue(slot, 1 as *mut u8) };
        let original = ORIGINAL.load(Ordering::Relaxed);
        // SAFETY: the copy of `enable`'s first instructions followed by a
        // jump to the rest of it, made by `install` before the jump here.
        let original: extern "C" fn() = unsafe { std::mem::transmute(original) };
        original();
    }
}

/// The address of `enable` in this process, from the executable's COFF
/// symbol table.
fn find_enable(base: usize) -> Option<usize> {
    let exe = std::fs::read(std::env::current_exe().ok()?).ok()?;
    let u16_at = |o: usize| exe.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |o: usize| exe.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let pe = u32_at(0x3c)? as usize;
    if exe.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let file = pe + 4;
    let sections = u16_at(file + 2)? as usize;
    let symbols_at = u32_at(file + 8)? as usize;
    let symbols = u32_at(file + 12)? as usize;
    let optional = u16_at(file + 16)? as usize;
    if symbols_at == 0 || symbols == 0 {
        return None;
    }
    let section_va = |n: usize| -> Option<usize> {
        (1..=sections).contains(&n).then_some(())?;
        u32_at(file + 20 + optional + 40 * (n - 1) + 12).map(|v| v as usize)
    };
    let strings = symbols_at + 18 * symbols;
    let mut i = 0;
    while i < symbols {
        let s = symbols_at + 18 * i;
        let raw = exe.get(s..s + 8)?;
        let name: &[u8] = if raw[..4] == [0; 4] {
            let at = strings + u32_at(s + 4)? as usize;
            let rest = exe.get(at..)?;
            &rest[..rest.iter().position(|&b| b == 0)?]
        } else {
            &raw[..raw.iter().position(|&b| b == 0).unwrap_or(8)]
        };
        let section = u16_at(s + 12)? as i16;
        let aux = *exe.get(s + 17)? as usize;
        if section > 0 && name.ends_with(MANGLED_TAIL) && name.starts_with(b"_RNv") {
            return Some(base + section_va(section as usize)? + u32_at(s + 8)? as usize);
        }
        i += 1 + aux;
    }
    None
}

/// What happened, for the log.
pub(crate) enum Installed {
    Off,
    Done(usize),
    NotFound,
    Unexpected([u8; REPLACED]),
    Failed(&'static str),
}

/// Puts the jump in; call first thing in `main`, before other threads of
/// ours run.
pub(crate) fn install() -> Installed {
    if std::env::var_os("VICTORY_FAST_TLS").is_some_and(|v| v == "0") {
        return Installed::Off;
    }
    // SAFETY: the executable's own handle.
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let Some(enable) = find_enable(base) else { return Installed::NotFound };
    let mut have = [0u8; REPLACED];
    // SAFETY: code of our own image, readable.
    unsafe { std::ptr::copy_nonoverlapping(enable as *const u8, have.as_mut_ptr(), REPLACED) };
    if have[..12] != PROLOGUE || have[12..15] != LOCK_INC {
        return Installed::Unexpected(have);
    }
    let disp = i32::from_le_bytes([have[15], have[16], have[17], have[18]]);
    let counter = (enable + REPLACED).wrapping_add_signed(disp as isize);

    // SAFETY: plain calls; checked below.
    let slot = unsafe { TlsAlloc() };
    if slot == TLS_OUT_OF_INDEXES {
        return Installed::Failed("TlsAlloc");
    }
    SLOT.store(slot + 1, Ordering::Relaxed);

    // The original's first instructions, the `lock inc` through rax (free at
    // a call's start: `enable` takes and returns nothing), and a jump back.
    let mut copy = Vec::with_capacity(48);
    copy.extend_from_slice(&PROLOGUE);
    copy.extend_from_slice(&[0x48, 0xb8]); // mov rax, imm64
    copy.extend_from_slice(&(counter as u64).to_le_bytes());
    copy.extend_from_slice(&[0xf0, 0xff, 0x00]); // lock inc dword ptr [rax]
    copy.extend_from_slice(&[0xff, 0x25, 0, 0, 0, 0]); // jmp [rip]
    copy.extend_from_slice(&((enable + REPLACED) as u64).to_le_bytes());
    // SAFETY: a fresh allocation, written before use.
    let tramp = unsafe { VirtualAlloc(std::ptr::null_mut(), 4096, MEM_COMMIT_RESERVE, PAGE_EXECUTE_READWRITE) };
    if tramp.is_null() {
        return Installed::Failed("VirtualAlloc");
    }
    // SAFETY: 4096 writable bytes.
    unsafe { std::ptr::copy_nonoverlapping(copy.as_ptr(), tramp, copy.len()) };
    ORIGINAL.store(tramp as usize, Ordering::Relaxed);

    // jmp [rip]; dq once_per_thread
    let mut jump = [0u8; 14];
    jump[..6].copy_from_slice(&[0xff, 0x25, 0, 0, 0, 0]);
    jump[6..].copy_from_slice(&(once_per_thread as *const () as u64).to_le_bytes());
    let mut old = 0;
    // SAFETY: `enable`'s first bytes, checked above; restored protection
    // after. No thread runs them while they change: installed before ours
    // start, and the title's threads do not call our std.
    unsafe {
        if VirtualProtect(enable as *mut u8, jump.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Installed::Failed("VirtualProtect");
        }
        std::ptr::copy_nonoverlapping(jump.as_ptr(), enable as *mut u8, jump.len());
        VirtualProtect(enable as *mut u8, jump.len(), old, &mut old);
        FlushInstructionCache(-1, enable as *const u8, jump.len());
    }
    Installed::Done(enable - base)
}

/// One line for the log about [`install`]'s outcome.
pub(crate) fn say(done: &Installed) {
    match done {
        Installed::Off => tracing::info!("thread locals: std's per-access guard kept (VICTORY_FAST_TLS=0)"),
        Installed::Done(rva) => {
            tracing::info!("thread locals: std's guard runs once per thread (enable at +{rva:#x}; VICTORY_FAST_TLS=0: every access)")
        }
        Installed::NotFound => tracing::warn!("thread locals: std's guard not found by name, left as it is"),
        Installed::Unexpected(b) => tracing::warn!("thread locals: std's guard starts unexpectedly ({b:02x?}), left as it is"),
        Installed::Failed(what) => tracing::warn!("thread locals: std's guard left as it is ({what} failed)"),
    }
}
