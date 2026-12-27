//! The Windows side: finds the Dynamic Lighting devices and keeps them lit.
//!
//! Windows lets the app in front control the lights and takes them back when it is not, or when it closes.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant, SystemTime};

use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Lights::LampArray;
use windows::UI::Color;
use windows::Win32::Foundation::{CloseHandle, HMODULE, HANDLE};
use windows::Win32::System::LibraryLoader::{
    FreeLibraryAndExitThread, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW,
    GetProcAddress,
};
use windows::Win32::System::Threading::{CreateThread, GetCurrentThread, SetThreadPriority, THREAD_CREATION_FLAGS, THREAD_PRIORITY_BELOW_NORMAL};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{HSTRING, PCWSTR, Result, s, w};

use crate::config::Config;
use crate::plugin::{MODULE, STATE, STOP, log, on_unload};
use crate::scene::{self, Game, Mode, Rgb};

/// A reading older than this means the game is paused or loading.
const FRESH: Duration = Duration::from_millis(700);
const LOOK_AGAIN: Duration = Duration::from_secs(10);
const FRAME: Duration = Duration::from_millis(33);

struct Device {
    id: HSTRING,
    array: LampArray,
    indexes: Vec<i32>,
    places: Vec<f32>,
    now: Vec<Rgb>,
    sent: Vec<Color>,
    sent_at: Instant,
    pace: Duration,
}

impl Device {
    fn open(id: HSTRING) -> Result<Self> {
        let array = LampArray::FromIdAsync(&id)?.join()?;
        let count = array.LampCount()?.max(0);
        let xs: Vec<f32> = (0..count)
            .map(|i| array.GetLampInfo(i).and_then(|l| l.Position()).map_or(0.0, |p| p.X))
            .collect();
        let pace = array.MinUpdateInterval().map_or(FRAME, |t| Duration::from_millis((t.Duration / 10_000).clamp(0, 1000) as u64));
        log(&format!("lights found: {count} lamps, kind {}, update every {} ms", array.LampArrayKind().map_or(-1, |k| k.0), pace.as_millis()));
        Ok(Self {
            id,
            array,
            indexes: (0..count).collect(),
            places: scene::spread(&xs),
            now: vec![[0.0; 3]; count as usize],
            sent: Vec::new(),
            sent_at: Instant::now(),
            pace: pace.max(FRAME),
        })
    }

    fn show(&mut self, mode: Mode, hour: f32, phase: f32, dt: f32, c: &Config) -> Result<()> {
        // A device with a single lamp shows both sides in turn.
        let one = self.places.len() == 1;
        for (now, x) in self.now.iter_mut().zip(&self.places) {
            let x = if one && matches!(mode, Mode::Police(_)) { (phase.fract() >= 0.5) as u8 as f32 } else { *x };
            *now = scene::follow(*now, scene::colour(mode, hour, x, phase, c), dt, mode.smoothing());
        }
        // The colours go out again once a second even if they are the same: Windows drops them while another app is in front.
        let since = self.sent_at.elapsed();
        if self.now.is_empty() || since < self.pace {
            return Ok(());
        }
        let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
        let colours: Vec<Color> = self.now.iter().map(|c| Color { A: 255, R: byte(c[0]), G: byte(c[1]), B: byte(c[2]) }).collect();
        if colours != self.sent || since > Duration::from_secs(1) {
            self.array.SetColorsForIndices(&colours, &self.indexes)?;
            self.sent = colours;
            self.sent_at = Instant::now();
        }
        Ok(())
    }
}

/// Opens devices that came and forgets those that went.
fn look(devices: &mut Vec<Device>, failed: &mut Vec<HSTRING>) -> Result<()> {
    let found = DeviceInformation::FindAllAsyncAqsFilter(&LampArray::GetDeviceSelector()?)?.join()?;
    let mut ids = Vec::new();
    for d in found {
        ids.push(d.Id()?);
    }
    devices.retain(|d| ids.contains(&d.id));
    failed.retain(|id| ids.contains(id));
    for id in ids {
        if devices.iter().any(|d| d.id == id) {
            continue;
        }
        match Device::open(id.clone()) {
            Ok(d) => devices.push(d),
            Err(e) if !failed.contains(&id) => {
                log(&format!("a lighting device can't be used: {e}"));
                failed.push(id);
            }
            Err(_) => {}
        }
    }
    Ok(())
}

/// `ViceLights.ini` beside the plugin, or in the usual folders when the plugin runs from a copy.
struct Settings {
    paths: Vec<PathBuf>,
    seen: Option<(PathBuf, SystemTime)>,
    config: Config,
}

impl Settings {
    fn new() -> Self {
        let mut paths = Vec::new();
        let mut name = [0u16; 1024];
        let n = unsafe { GetModuleFileNameW(Some(HMODULE(MODULE.load(Relaxed))), &mut name) } as usize;
        paths.extend(PathBuf::from(String::from_utf16_lossy(&name[..n])).parent().map(|p| p.join("ViceLights.ini")));
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
            paths.extend(["plugins", "mods", ""].map(|d| dir.join(d).join("ViceLights.ini")));
        }
        Self { paths, seen: None, config: Config::default() }
    }

    fn refresh(&mut self) {
        let found = self.paths.iter().find_map(|p| Some((p.clone(), p.metadata().ok()?.modified().ok()?)));
        if found != self.seen {
            self.config = match &found {
                Some((p, _)) => match std::fs::read_to_string(p) {
                    Ok(text) => Config::parse(&text),
                    Err(_) => return, // being saved right now: next time
                },
                None => Config::default(),
            };
            self.seen = found;
        }
    }
}

fn drive() {
    let mut settings = Settings::new();
    let (mut devices, mut failed) = (Vec::new(), Vec::new());
    let (mut looked, mut checked): (Option<Instant>, Option<Instant>) = (None, None);
    let (mut last, mut phase, mut hour, mut mode) = (Instant::now(), 0.0f32, 12.0f32, Mode::Menu);
    let mut told = false;
    while !STOP.load(Relaxed) {
        if checked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            settings.refresh();
            checked = Some(Instant::now());
        }
        let c = settings.config;
        if !c.enabled {
            devices.clear(); // letting go gives them back to Windows
            looked = None;
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }
        if looked.is_none_or(|t| t.elapsed() > LOOK_AGAIN) {
            if let Err(e) = look(&mut devices, &mut failed)
                && !told
            {
                log(&format!("Windows can't list the lighting devices: {e}"));
                told = true;
            }
            if looked.is_none() && devices.is_empty() {
                log("no Dynamic Lighting device yet, still looking");
            }
            looked = Some(Instant::now());
        }
        let dt = last.elapsed().as_secs_f32().min(0.25);
        last = Instant::now();

        let state = STATE.lock().ok().and_then(|s| *s);
        let game = state.filter(|(at, _)| at.elapsed() < FRESH).map_or(Game::default(), |(_, g)| g);
        let next = scene::mode(&game, &c);
        if std::mem::discriminant(&next) != std::mem::discriminant(&mode) {
            phase = 0.0;
        }
        mode = next;
        if game.playing {
            hour = game.hour;
        }
        phase = (phase + dt * mode.rate()).fract();
        devices.retain_mut(|d| match d.show(mode, hour, phase, dt, &c) {
            Ok(()) => true,
            Err(e) => {
                log(&format!("a lighting device stopped answering: {e}"));
                false // looked for again later
            }
        });
        std::thread::sleep(if devices.is_empty() { Duration::from_millis(500) } else { FRAME });
    }
}

unsafe extern "system" fn thread(module: *mut c_void) -> u32 {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        let com = RoInitialize(RO_INIT_MULTITHREADED);
        if std::panic::catch_unwind(drive).is_err() {
            log("the lights stopped after an error");
        }
        if com.is_ok() {
            RoUninitialize();
        }
        FreeLibraryAndExitThread(HMODULE(module), 0)
    }
}

/// Starts the thread. It holds the plugin in memory until it has ended, so an unload can't pull the code from under it.
pub fn start() {
    unsafe {
        let mut own = HMODULE::default();
        let here = thread as *const () as *const u16;
        if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, PCWSTR(here), &mut own).is_err() {
            return log("could not start");
        }
        // Not in every ViceHook, so not imported.
        if let Some(f) = GetModuleHandleW(w!("ViceHook.dll")).ok().and_then(|m| GetProcAddress(m, s!("unloadHandlerRegister"))) {
            let register: unsafe extern "C" fn(*mut c_void, unsafe extern "C" fn()) = std::mem::transmute(f);
            register(own.0, on_unload);
        }
        match CreateThread(None, 0, Some(thread), Some(own.0), THREAD_CREATION_FLAGS(0), None) {
            Ok(h) => _ = CloseHandle(HANDLE(h.0)),
            Err(e) => log(&format!("could not start: {e}")),
        }
    }
}
