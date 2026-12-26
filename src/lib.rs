//! the Xbox title Native Car Trunk Wardrobe (`car_wardrobe.dll`, BBC Mods C-ABI SDK plugin).
//!
//! Stand behind your Personal Vehicle OR the last vehicle you drove to see a native 3D floating
//! `"Wardrobe"` button prompt (`INPUT_CONTEXT_X`, works on KB+M, Xbox, and DualSense). Pressing it
//! invokes the game's actual Safehouse Wardrobe controller (`08d17348:0x167c57` `IWardrobe::Open` on
//! `5b5eeffe`'s live `type=0x1bff` singleton) directly at the player's current position — opening
//! Rockstar's real Safehouse Wardrobe UI, camera, icons, color swatches, savegame persistence,
//! `Mandy and Vicki`, and `Body Studio` natively with zero custom UI reimplementation.

mod detour;
mod prompt;
mod rva;
mod sdk;
mod vehicle;
mod wardrobe;

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use rva::{
    BASE, ENTRY_UNLOCK, RVA_NATIVES_LOCK, RVA_UNLOCK, base, init_log, log, now_ms, player_ped,
};

static ENABLED: AtomicBool = AtomicBool::new(true);
static ORIG_UNLOCK: AtomicUsize = AtomicUsize::new(0);
static LAST_PUMP_MS: AtomicU64 = AtomicU64::new(0);
static COOLDOWN_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static WAS_WARDROBE_ACTIVE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static IN_PUMP: Cell<bool> = const { Cell::new(false) };
    static IN_POST_UNLOCK: Cell<bool> = const { Cell::new(false) };
}

extern "C" fn get_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

extern "C" fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Release);
    log(&format!("setting: Car Trunk Wardrobe = {}", if on { "On" } else { "Off" }));
}

/// Runs on the Xbox title's script thread while `RVA_NATIVES_LOCK` is held (before `orig_unlock`).
fn pump_script_thread_locked() {
    let now = now_ms();
    let prev = LAST_PUMP_MS.load(Ordering::Relaxed);
    if now.saturating_sub(prev) < 16 {
        return;
    }
    LAST_PUMP_MS.store(now, Ordering::Relaxed);

    let Some(ped) = player_ped() else {
        prompt::hide();
        return;
    };

    if !ENABLED.load(Ordering::Acquire) {
        prompt::hide();
        return;
    }

    if wardrobe::is_session_active() {
        WAS_WARDROBE_ACTIVE.store(true, Ordering::Release);
        prompt::hide();
        return;
    }
    if WAS_WARDROBE_ACTIVE.swap(false, Ordering::AcqRel) {
        COOLDOWN_UNTIL_MS.store(now.saturating_add(800), Ordering::Release);
        prompt::hide();
        return;
    }

    if now < COOLDOWN_UNTIL_MS.load(Ordering::Acquire) {
        prompt::hide();
        return;
    }

    // Background pre-warm (`RequestAssets` + `type=0xd79` catalog loader) so opening at the car is instant.
    wardrobe::maybe_queue_prewarm_locked(ped);

    let nearby = vehicle::poll_nearby_car_trunk(ped);
    let pressed = prompt::update_and_poll(nearby.map(|t| t.prompt_pos));
    if let (Some(trunk), true) = (nearby, pressed) {
        prompt::hide();
        if wardrobe::queue_open_locked(ped) {
            log(&format!(
                "session: trunk prompt pressed behind vehicle {:#x} (personal={}, d_rear={:.2}m)",
                trunk.vehicle, trunk.is_personal, trunk.dist_rear
            ));
        } else {
            COOLDOWN_UNTIL_MS.store(now.saturating_add(1000), Ordering::Release);
        }
    }
}

/// Detour of `RVA_UNLOCK` (`0x04D9_DAB0`).
/// 1. Before releasing `RVA_NATIVES_LOCK`: updates the 3D trunk prompt and snapshots `OpenParams` on press.
/// 2. After releasing `RVA_NATIVES_LOCK`: when executing on `5b5eeffe`, invokes Rockstar's real
///    Safehouse Wardrobe controller (`08d17348:0x65ccb5` + `08d17348:0x167c57`) with the lock unlocked.
unsafe extern "win64" fn hook_unlock(lock_ptr: usize) {
    let b = base();
    let is_natives_lock = b != 0 && lock_ptr == b + RVA_NATIVES_LOCK;
    if is_natives_lock && !IN_PUMP.with(|c| c.get()) && !IN_POST_UNLOCK.with(|c| c.get()) {
        IN_PUMP.with(|c| c.set(true));
        pump_script_thread_locked();
        IN_PUMP.with(|c| c.set(false));
    }

    let orig = ORIG_UNLOCK.load(Ordering::Acquire);
    if orig != 0 {
        let f: unsafe extern "win64" fn(usize) = unsafe { core::mem::transmute(orig) };
        unsafe { f(lock_ptr) };
    }

    if is_natives_lock && wardrobe::has_pending_work() && !IN_POST_UNLOCK.with(|c| c.get()) {
        IN_POST_UNLOCK.with(|c| c.set(true));
        wardrobe::try_dispatch_post_unlock();
        IN_POST_UNLOCK.with(|c| c.set(false));
    }
}

/// BBC Mods universal plugin entry point (compatible with both VODKA and LARP).
#[unsafe(no_mangle)]
pub extern "C" fn bbc_mod_init(game_base: usize, tls_index: u32) -> i32 {
    BASE.store(game_base, Ordering::Release);
    wardrobe::set_tls_index(tls_index);
    init_log();
    log(&format!(
        "car_wardrobe v1.0.0 initializing (base={game_base:#x}, tls={tls_index})"
    ));

    if sdk::init() {
        sdk::register_switch(
            "Car Trunk Wardrobe",
            "car_wardrobe.enabled",
            "Car Trunk Wardrobe",
            "Show a native 3D Wardrobe prompt at the back of your Personal Vehicle or last-driven car to open the game's Safehouse Wardrobe.",
            get_enabled,
            set_enabled,
        );
        sdk::bbc_log("car_wardrobe: initialized native Car Trunk Wardrobe plugin");
        log("sdk: registered Pause Menu > Mod Settings switch");
    } else {
        log("sdk: running standalone on VISE (settings in car_wardrobe_vise.ini)");
    }

    let target = game_base + RVA_UNLOCK;
    match unsafe { detour::detour_or_chain(target, ENTRY_UNLOCK, &[], hook_unlock as *const () as usize, &ORIG_UNLOCK) }
    {
        Ok(mode) => {
            log(&format!("hook OK: Unlock(RVA_NATIVES_LOCK) (+{RVA_UNLOCK:#x}) [{mode}]"));
            0
        }
        Err(e) => {
            log(&format!("hook FAILED: Unlock(RVA_NATIVES_LOCK) (+{RVA_UNLOCK:#x}): {e}"));
            -1
        }
    }
}

// ============================================================================
// Standalone VISE ASI bootstrap (DllMain + PE 1.0.2.1 finder + INI hot-reload)
// ============================================================================

const TARGET_IMAGE_SIZE: u32 = 184_995_840; // 0x0B06_D000 (build 1.0.2.1)
const TARGET_TIMESTAMP: u32 = 0x6AF7_83D4;

static MODULE_HANDLE: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn plugin_dir() -> std::path::PathBuf {
    use windows_sys::Win32::Foundation::HINSTANCE;
    use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
    let h = MODULE_HANDLE.load(Ordering::Acquire) as HINSTANCE;
    let mut buf = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(h, buf.as_mut_ptr(), buf.len() as u32) };
    if len == 0 {
        return std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    }
    let s = String::from_utf16_lossy(&buf[..len as usize]);
    std::path::PathBuf::from(s)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

fn is_readable_mem(addr: usize, len: usize) -> bool {
    use std::ffi::c_void;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
        PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
        PAGE_WRITECOPY, VirtualQuery,
    };
    const READ_MASK: u32 = PAGE_READONLY
        | PAGE_READWRITE
        | PAGE_WRITECOPY
        | PAGE_EXECUTE_READ
        | PAGE_EXECUTE_READWRITE
        | PAGE_EXECUTE_WRITECOPY;
    let Some(end) = addr.checked_add(len) else {
        return false;
    };
    let mut mbi = std::mem::MaybeUninit::<MEMORY_BASIC_INFORMATION>::zeroed();
    let got = unsafe {
        VirtualQuery(
            addr as *const c_void,
            mbi.as_mut_ptr(),
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    if got == 0 {
        return false;
    }
    let mbi = unsafe { mbi.assume_init() };
    let region_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
    mbi.State == MEM_COMMIT
        && (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) == 0
        && (mbi.Protect & READ_MASK) != 0
        && region_end >= end
}

unsafe fn matches_target_pe(base: usize) -> bool {
    if !is_readable_mem(base, 0x1000) {
        return false;
    }
    if unsafe { (base as *const u16).read_unaligned() } != 0x5A4D {
        return false;
    }
    let e_lfanew = unsafe { ((base + 0x3C) as *const i32).read_unaligned() };
    if e_lfanew <= 0 || e_lfanew > 0xE00 {
        return false;
    }
    let nt = base + e_lfanew as usize;
    if !is_readable_mem(nt, 0x100) {
        return false;
    }
    if unsafe { (nt as *const u32).read_unaligned() } != 0x0000_4550 {
        return false;
    }
    let timestamp = unsafe { ((nt + 8) as *const u32).read_unaligned() };
    let opt_magic = unsafe { ((nt + 24) as *const u16).read_unaligned() };
    if opt_magic != 0x20B {
        return false;
    }
    let image_size = unsafe { ((nt + 24 + 56) as *const u32).read_unaligned() };
    timestamp == TARGET_TIMESTAMP && image_size == TARGET_IMAGE_SIZE
}

unsafe fn read_pe_tls_index(base: usize) -> u32 {
    if !is_readable_mem(base, 0x1000) {
        return u32::MAX;
    }
    let e_lfanew = unsafe { ((base + 0x3C) as *const i32).read_unaligned() };
    if e_lfanew <= 0 || e_lfanew > 0xE00 {
        return u32::MAX;
    }
    let nt = base + e_lfanew as usize;
    // PE32+ OptionalHeader starts at nt+24, DataDirectory starts at +112, entry 9 (TLS) is +72.
    let tls_dd = nt + 24 + 112 + 9 * 8;
    if !is_readable_mem(tls_dd, 8) {
        return u32::MAX;
    }
    let tls_rva = unsafe { (tls_dd as *const u32).read_unaligned() } as usize;
    if tls_rva == 0 {
        return u32::MAX;
    }
    let tls_dir = base + tls_rva;
    // IMAGE_TLS_DIRECTORY64.AddressOfIndex is at offset +16.
    if !is_readable_mem(tls_dir + 16, 8) {
        return u32::MAX;
    }
    let idx_ptr = unsafe { ((tls_dir + 16) as *const usize).read_unaligned() };
    if idx_ptr == 0 || !is_readable_mem(idx_ptr, 4) {
        return u32::MAX;
    }
    unsafe { (idx_ptr as *const u32).read_unaligned() }
}

fn find_target_image() -> Option<usize> {
    use std::ffi::c_void;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
    };
    let mut addr: usize = 0x10000;
    let limit: usize = 0x0000_7FFF_FFFF_0000;
    while addr < limit {
        let mut mbi = std::mem::MaybeUninit::<MEMORY_BASIC_INFORMATION>::zeroed();
        let got = unsafe {
            VirtualQuery(
                addr as *const c_void,
                mbi.as_mut_ptr(),
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if got == 0 {
            break;
        }
        let mbi = unsafe { mbi.assume_init() };
        let base = mbi.BaseAddress as usize;
        let next = base.saturating_add(mbi.RegionSize);
        if next <= addr {
            break;
        }
        if mbi.State == MEM_COMMIT
            && (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) == 0
            && (base & 0xFFFF) == 0
            && unsafe { matches_target_pe(base) }
        {
            return Some(base);
        }
        addr = next;
    }
    None
}

fn parse_enabled_ini(text: &str) -> bool {
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') || line.starts_with('[')
        {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if k.trim().eq_ignore_ascii_case("enabled") {
            return matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            );
        }
    }
    true
}

fn vise_init_thread() {
    let dir = plugin_dir();
    let ini_path = dir.join("car_wardrobe_vise.ini");
    if !ini_path.exists() {
        let _ = std::fs::write(
            &ini_path,
            "; Car Trunk Wardrobe for VISE (ported from fxceless/bbc-mods)\n\
             ; 1 = enabled, 0 = disabled. Changes reload live every 2 seconds.\n\
             enabled = 1\n",
        );
    }
    let mut last_mtime = std::fs::metadata(&ini_path).and_then(|m| m.modified()).ok();
    let initial_on = std::fs::read_to_string(&ini_path)
        .map(|s| parse_enabled_ini(&s))
        .unwrap_or(true);
    ENABLED.store(initial_on, Ordering::Release);

    let mut base = None;
    for _ in 0..120 {
        if let Some(found) = find_target_image() {
            base = Some(found);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let Some(base) = base else {
        return;
    };

    // Wait until the game has actually started and the player ped exists so Darner's
    // startup byte-checks (including the lock check at +0x4d9dab0) complete on untouched code.
    BASE.store(base, Ordering::Release);
    for _ in 0..1200 {
        if rva::player_ped().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let tls_idx = unsafe { read_pe_tls_index(base) };
    let _ = bbc_mod_init(base, tls_idx);

    loop {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let Ok(meta) = std::fs::metadata(&ini_path) else {
            continue;
        };
        let Ok(mtime) = meta.modified() else {
            continue;
        };
        if last_mtime == Some(mtime) {
            continue;
        }
        last_mtime = Some(mtime);
        if let Ok(text) = std::fs::read_to_string(&ini_path) {
            set_enabled(parse_enabled_ini(&text));
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(
    hinst: windows_sys::Win32::Foundation::HINSTANCE,
    reason: u32,
    _reserved: *mut std::ffi::c_void,
) -> i32 {
    if reason == windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH {
        MODULE_HANDLE.store(hinst as usize, Ordering::Release);
        let _ = std::thread::Builder::new()
            .name("car-wardrobe-vise".to_owned())
            .spawn(vise_init_thread);
    }
    1
}

#[cfg(test)]
mod tests {
    use super::rva::{Vec3, joaat32, unpack_world_pos};

    #[test]
    fn rage9_packed_world_pos_unpacks_sectors() {
        let sx: u16 = (-73i16) as u16;
        let sy: u16 = (-173i16) as u16;
        let packed_sector = (sx as u32) | ((sy as u32) << 16);
        let raw = [(-3.5f32).to_bits(), 3.25f32.to_bits(), 2.0f32.to_bits(), packed_sector];
        let pos = unpack_world_pos(raw);
        assert!((pos.x - (-73.0 * 32.0 - 3.5)).abs() < 1e-4);
        assert!((pos.y - (-173.0 * 32.0 + 3.25)).abs() < 1e-4);
        assert!((pos.z - 2.0).abs() < 1e-4);
        assert!(pos.is_finite());
    }

    #[test]
    fn joaat32_is_case_insensitive() {
        assert_eq!(joaat32("INPUT_CONTEXT_X"), joaat32("input_context_x"));
        assert_eq!(Vec3::new(3.0, 4.0, 0.0).dist_2d(Vec3::ZERO), 5.0);
    }
}
