//! Bildschirmschoner: Windows startet dasselbe Programm als AsciiLive.scr mit /s.
use super::{desktop, sys};
use crate::engine::{self, Event, Options, Scene};
use crate::library::{self, encode};
use crate::settings::Settings;
use crate::support::{error, log};
use crate::texts;
use serde_json::Value;
use std::path::PathBuf;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

fn dir() -> PathBuf { std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default() }
pub fn enabled() -> bool { sys::desktop_value("SCRNSAVE.EXE").is_some_and(|s| s.to_lowercase().ends_with("asciilive.scr")) }
pub fn minutes() -> u32 { sys::desktop_value("ScreenSaveTimeOut").and_then(|s| s.parse::<u32>().ok()).filter(|s| *s > 0).map_or(10, |s| (s / 60).max(1)) }
/// Die .scr ist dieselbe Datei wie das Programm. Nach einem Update muss sie neu angelegt werden.
fn make() -> std::io::Result<PathBuf> { let (exe, scr) = (std::env::current_exe()?, dir().join("AsciiLive.scr")); if scr.exists() { std::fs::remove_file(&scr)?; } if std::fs::hard_link(&exe, &scr).is_err() { std::fs::copy(&exe, &scr)?; } Ok(scr) }
pub fn refresh() { if enabled() { if let Err(e) = make() { error(&format!("Bildschirmschoner: {e}")); } } }
pub fn set(on: bool, minutes: u32) { unsafe {
    if on { match make() { Ok(p) => { sys::set_desktop_value("SCRNSAVE.EXE", Some(&p.to_string_lossy())); let _ = SystemParametersInfoW(SPI_SETSCREENSAVETIMEOUT, minutes.clamp(1, 600) * 60, None, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE); let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, 1, None, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE); } Err(e) => error(&format!("Bildschirmschoner: {e}")) } }
    else if enabled() { sys::set_desktop_value("SCRNSAVE.EXE", None); let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, 0, None, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE); }
} }
/// Hat Windows uns als Bildschirmschoner gestartet? /c (Einstellungen) startet einfach die App.
pub fn handle_args() -> bool { let a = std::env::args().nth(1).unwrap_or_default().to_lowercase(); if a.starts_with("--") { return false; } let mut c = a.chars(); if !matches!(c.next(), Some('/' | '-')) { return false; } match c.next() { Some('s') => { show(); true } Some('p') => true, _ => false } }

fn show() { unsafe {
    let one = CreateMutexW(None, true, w!("AsciiLive.ScreenSaver")); if windows::Win32::Foundation::GetLastError() == windows::Win32::Foundation::ERROR_ALREADY_EXISTS { return; } std::mem::forget(one);
    let d = super::dirs(); let s = Settings::load(d.data.join("settings.json")); crate::support::open(d.data.join("logs").join("saver"), s.b("debugLog")); texts::set(s.s("language"), &sys::language()); let lib: Vec<_> = library::scan(&d).into_iter().filter(|w| w.native()).collect(); if lib.is_empty() { return; }
    engine::init(); super::class(w!("AsciiLive.View"), Some(super::view_proc), 0); let all = desktop::monitors(); let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.subsec_nanos() as usize);
    let areas = if s.b("span") && all.len() > 1 { vec![(desktop::whole(&all), String::new(), 1.0)] } else { all.iter().map(|m| (m.area, m.key.clone(), m.dpi)).collect() }; let mut run = vec![];
    for (a, key, dpi) in areas {
        let want = match s.s("saverWallpaper") { "random" => None, "" => if key.is_empty() { s.get("defaultWallpaper").as_str().map(Into::into) } else { s.wallpaper(&key) }, id => Some(id.to_string()) }; seed = seed.wrapping_mul(1103515245).wrapping_add(12345); let w = want.and_then(|i| lib.iter().find(|w| w.id == i)).unwrap_or(&lib[(seed >> 8) % lib.len()]);
        let Ok(h) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("AsciiLive.View"), w!("ascii live"), WS_POPUP | WS_VISIBLE, a.x, a.y, a.w, a.h, None, None, None, None) else { continue };
        let v = s.values(&w.id); let theme = if s.s("colorTheme") == "accent" { sys::accent() } else { s.s("colorTheme").into() }; let url = super::native(&format!("{}?p={}&fpsMax={}&lang={}{}", w.url, encode(&Value::Object(v).to_string()), s.fps(), texts::lang(), if theme.is_empty() { String::new() } else { format!("&theme={}", encode(&theme)) }));
        let root = if w.source == "builtin" { d.builtin.clone() } else { d.user.clone() }; run.push((h, Scene::start(Options { root, url, size: (a.w, a.h), dpr: dpi, window: Some(h.0 as isize), store: d.data.join("bestwerte.json"), direct: true, composed: false }, |e| if let Event::Failed(t) = e { error(&t) })));
    }
    let _ = SetForegroundWindow(run.first().map(|r| r.0).unwrap_or_default()); ShowCursor(false); let begun = std::time::Instant::now(); let mut from = POINT::default(); let _ = GetCursorPos(&mut from); log("Bildschirmschoner läuft");
    loop {
        let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } std::thread::sleep(std::time::Duration::from_millis(50));
        let key = (1..255).fold(false, |k, i| (GetAsyncKeyState(i) as u16 & 0x8001 != 0) | k); let mut p = POINT::default(); let _ = GetCursorPos(&mut p); if begun.elapsed().as_millis() < 700 { from = p; continue; }
        if key || (p.x - from.x).abs() + (p.y - from.y).abs() > 14 { break; }
    }
    ShowCursor(true); for (h, s) in run { s.stop(); let _ = DestroyWindow(h); } crate::support::close();
} }
pub fn test() { if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).arg("/s").spawn(); } }
