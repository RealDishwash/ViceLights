//! The ViceHook side: entry point, script and the few natives it reads.

use std::ffi::{CString, c_char, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed};
use std::time::Instant;

use crate::scene::Game;

// Only functions that both ViceHook and VISE's compatible `ViceHook.dll` have had since the start.
#[link(name = "ViceHook.dll", kind = "raw-dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn scriptRegister(module: *mut c_void, main: Option<unsafe extern "C" fn()>);
    fn scriptUnregister(module: *mut c_void);
    fn scriptWait(ms: u32);
    fn nativeInit(id: u64);
    fn nativePush64(cell: u64);
    fn nativeCall() -> *mut u64;
    fn nativeExists(id: u64) -> i32;
    fn logLine(utf8: *const c_char);
}

// GTA VI 1.0.2.1, ids and types from ViceHook's natives.h.
const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77; // () -> entity
const GET_PLAYER_WANTED_LEVEL: u64 = 0xF674_0262_543A_CD06; // (entity) -> int
const IS_ENTITY_DEAD: u64 = 0x18AF_B445_82A4_E077; // (entity) -> bool
const GET_ENTITY_HEALTH: u64 = 0x158C_3F08_7DC9_7878; // (entity) -> int
const GET_PED_MAX_HEALTH: u64 = 0x17CD_B10C_B8FF_5BE9; // (entity) -> int
const GET_CLOCK_HOURS: u64 = 0x3D4E_6E66_37D3_0DF7; // () -> int
const GET_CLOCK_MINUTES: u64 = 0x47DC_2440_B1E9_DDCE; // () -> int
const NATIVES: [u64; 7] = [
    PLAYER_PED_ID, GET_PLAYER_WANTED_LEVEL, IS_ENTITY_DEAD, GET_ENTITY_HEALTH, GET_PED_MAX_HEALTH, GET_CLOCK_HOURS,
    GET_CLOCK_MINUTES,
];

/// The last reading and when it was made. No script runs with the pause menu open: an old reading means "paused".
pub static STATE: Mutex<Option<(Instant, Game)>> = Mutex::new(None);
/// Set when the plugin is unloaded.
pub static STOP: AtomicBool = AtomicBool::new(false);
pub static MODULE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

pub fn log(text: &str) {
    if let Ok(line) = CString::new(format!("[ViceLights] {text}")) {
        unsafe { logLine(line.as_ptr()) }
    }
}

/// Calls a native. On the script's fiber only.
unsafe fn call(id: u64, args: &[u64]) -> [u64; 2] {
    unsafe {
        nativeInit(id);
        for a in args {
            nativePush64(*a);
        }
        let r = nativeCall();
        if r.is_null() { [0; 2] } else { [*r, *r.add(1)] }
    }
}

unsafe fn int(id: u64, args: &[u64]) -> i32 {
    unsafe { call(id, args)[0] as u32 as i32 }
}

/// Health as a share of what the player has when well. Rockstar's older games count from 100 (dead) to 200 (well).
fn health_share(health: i32, max: i32) -> f32 {
    let floor = if max == 200 { 100 } else { 0 };
    if max <= floor { 1.0 } else { ((health - floor) as f32 / (max - floor) as f32).clamp(0.0, 1.0) }
}

unsafe fn read() -> (Game, i32, i32) {
    unsafe {
        let me = call(PLAYER_PED_ID, &[]);
        if me == [0; 2] {
            return (Game::default(), 0, 0);
        }
        let (health, max) = (int(GET_ENTITY_HEALTH, &me), int(GET_PED_MAX_HEALTH, &me));
        let game = Game {
            playing: true,
            dead: int(IS_ENTITY_DEAD, &me) != 0,
            stars: int(GET_PLAYER_WANTED_LEVEL, &me).clamp(0, 10),
            health: health_share(health, max),
            hour: int(GET_CLOCK_HOURS, &[]) as f32 + int(GET_CLOCK_MINUTES, &[]) as f32 / 60.0,
        };
        (game, health, max)
    }
}

fn run() {
    let ready = NATIVES.iter().all(|id| unsafe { nativeExists(*id) } != 0);
    log(concat!("version ", env!("CARGO_PKG_VERSION")));
    crate::lights::start();
    if !ready {
        log("this game version misses a function it needs: only the menu glow will show");
        return;
    }
    let mut last = Game::default();
    loop {
        let (game, health, max) = unsafe { read() };
        if (game.playing, game.dead, game.stars) != (last.playing, last.dead, last.stars) {
            log(&format!("playing {} dead {} stars {} health {health}/{max} hour {:.1}", game.playing, game.dead, game.stars, game.hour));
        }
        last = game;
        if let Ok(mut s) = STATE.lock() {
            *s = Some((Instant::now(), game));
        }
        unsafe { scriptWait(100) }
    }
}

unsafe extern "C" fn script() {
    if std::panic::catch_unwind(run).is_err() {
        log("stopped after an error");
    }
    loop {
        unsafe { scriptWait(1000) } // a script must never return
    }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(module: *mut c_void, reason: u32, reserved: *mut c_void) -> i32 {
    match reason {
        1 => {
            MODULE.store(module, Relaxed);
            unsafe { scriptRegister(module, Some(script)) }
        }
        // RESERVED is set when the whole game is closing: Windows takes the lights back by itself then.
        0 if reserved.is_null() => {
            STOP.store(true, Relaxed);
            unsafe { scriptUnregister(module) }
        }
        _ => {}
    }
    1
}

/// Called by ViceHook on the script thread just before it unloads the plugin.
pub unsafe extern "C" fn on_unload() {
    STOP.store(true, Relaxed);
}
