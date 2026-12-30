//! Protokoll und Support-Datei. Wichtiges und Fehler stehen immer im Protokoll; mit „Debug-Protokoll“ kommt dazu, was die App im Einzelnen tut.
//! Nie ins Protokoll gehören: Standort, Ort des Wetters, Texte und Notizen der Nutzer, laufende Titel.
use serde_json::{Map, Value};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const LIMIT: u64 = 2 << 20;
struct Log { dir: PathBuf, file: Option<File>, size: u64, start: Instant, last: (String, u32) }
static LOG: Mutex<Option<Log>> = Mutex::new(None);
static DETAIL: AtomicBool = AtomicBool::new(false);

pub fn detail() -> bool { DETAIL.load(Ordering::Relaxed) }
pub fn set_detail(on: bool) { if DETAIL.swap(on, Ordering::Relaxed) != on { log(if on { "Debug-Protokoll eingeschaltet" } else { "Debug-Protokoll ausgeschaltet" }); } }
/// Datum und Uhrzeit (UTC) ohne Hilfsbibliothek
pub fn stamp(ms: u128) -> String { let s = (ms / 1000) as i64; let (d, t) = (s.div_euclid(86400), s.rem_euclid(86400)); let z = d + 719468; let era = z.div_euclid(146097); let doe = z.rem_euclid(146097); let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153; let (day, mon) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 }); format!("{:04}-{mon:02}-{day:02} {:02}:{:02}:{:02}.{:03}", yoe + era * 400 + (mon <= 2) as i64, t / 3600, t / 60 % 60, t % 60, ms % 1000) }
fn now() -> u128 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis()) }

/// Beginnt das Protokoll dieser Sitzung. Rückgabe: Wurde die App beim letzten Mal ordentlich beendet?
pub fn open(dir: PathBuf, detailed: bool) -> bool {
    let _ = std::fs::create_dir_all(&dir); let clean = !dir.join("laeuft").exists(); let _ = std::fs::write(dir.join("laeuft"), ""); DETAIL.store(detailed, Ordering::Relaxed);
    *LOG.lock().unwrap() = Some(Log { dir, file: None, size: 0, start: Instant::now(), last: (String::new(), 0) }); std::panic::set_hook(Box::new(|i| log(&format!("ABSTURZ {i}\n{}", std::backtrace::Backtrace::force_capture())))); clean
}
pub fn close() { log("beendet"); if let Some(l) = &*LOG.lock().unwrap_or_else(|e| e.into_inner()) { let _ = std::fs::remove_file(l.dir.join("laeuft")); } }
pub fn log(s: &str) { write('I', s) }
pub fn error(s: &str) { write('E', s) }
/// Nur mit eingeschaltetem Debug-Protokoll; der Text wird sonst gar nicht erst gebaut.
pub fn debug(s: impl FnOnce() -> String) { if detail() { write('D', &s()) } }
fn write(kind: char, s: &str) {
    let s = hide_own(&hide_user(s)); println!("{s}"); let mut g = LOG.lock().unwrap_or_else(|e| e.into_inner()); let Some(l) = g.as_mut() else { return };
    // dieselbe Meldung immer wieder: zählen statt schreiben
    if l.last.0 == s { l.last.1 += 1; if !l.last.1.is_power_of_two() { return; } } else { l.last = (s.clone(), 1); }
    if l.file.is_none() || l.size > LIMIT { let p = l.dir.join("asciilive.log"); l.file = None; if std::fs::metadata(&p).is_ok_and(|m| m.len() > LIMIT) { let _ = std::fs::rename(&p, l.dir.join("asciilive.1.log")); } l.file = OpenOptions::new().create(true).append(true).open(&p).ok(); l.size = std::fs::metadata(&p).map_or(0, |m| m.len()); }
    let n = if l.last.1 > 1 { format!(" (zum {}. Mal)", l.last.1) } else { String::new() }; let t = format!("{} +{:.1}s {kind} {}{n}\r\n", stamp(now()), l.start.elapsed().as_secs_f64(), s.replace('\n', "\r\n    ")); l.size += t.len() as u64; if let Some(f) = &mut l.file { let _ = f.write_all(t.as_bytes()); let _ = f.flush(); }
}
/// Benutzername und eigener Ordner haben in einer Datei zum Weitergeben nichts verloren.
pub fn hide_user(s: &str) -> String {
    let mut o = s.to_string(); for (k, r) in [("USERPROFILE", "%USERPROFILE%"), ("HOME", "~")] { if let Ok(v) = std::env::var(k) { if v.len() > 3 { o = o.replace(&v, r).replace(&v.replace('\\', "/"), r).replace(&v.replace('\\', "\\\\"), r); } } }
    if let Ok(u) = std::env::var("USERNAME") { if u.len() > 2 { o = o.replace(&format!("\\{u}\\"), "\\<Name>\\").replace(&format!("/{u}/"), "/<Name>/"); } } o
}
/// Namen eigener Wallpaper stammen oft von Fotos: durch eine Kennung ersetzen, die man noch wiedererkennt
fn hide_own(s: &str) -> String {
    let mut o = String::with_capacity(s.len()); let mut r = s;
    while let Some((i, k)) = ["user/", "foto-"].iter().filter_map(|k| r.find(k).map(|i| (i, k.len()))).min() {
        let (a, b) = r.split_at(i + k); o += a; let n = b.find(|c: char| " \"'?&,;/\\)\r\n".contains(c)).unwrap_or(b.len()); if n > 0 && !b.starts_with('#') { let h = b[..n].bytes().fold(5381u32, |h, c| h.wrapping_mul(33) ^ c as u32); o += &format!("#{:04x}", h & 0xffff); } else { o += &b[..n]; } r = &b[n..];
    }
    o + r
}
/// Einstellungen ohne Persönliches: Zahlen, Schalter, Farben und kurze Schlüsselwörter bleiben, eigene Texte nicht.
pub fn settings(v: &Map<String, Value>) -> Value {
    const FREE: &[&str] = &["text", "layout", "city", "city1", "city2", "city3", "city4", "city5", "place", "name", "title", "note", "items", "src", "url"];
    fn clean(k: &str, v: &Value) -> Value { match v { Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), clean(k, v))).collect::<Map<_, _>>().into(), Value::String(s) if !s.is_empty() && (FREE.contains(&k) || s.len() > 60) => format!("<{} Zeichen>", s.chars().count()).into(), v => v.clone() } }
    v.iter().map(|(k, v)| (k.clone(), match k.as_str() { "locationLat" | "locationLon" => if v.is_null() { Value::Null } else { "<gesetzt>".into() }, "weatherCity" => if v == "" { "".into() } else { "<gesetzt>".into() }, "playlist" => v.clone(), _ => clean(k, v) })).collect::<Map<_, _>>().into()
}
/// Schreibt die Support-Datei: erst die Angaben zum Rechner, dann die Protokolle, das neueste zuletzt.
pub fn write_file(to: &Path, facts: &str) -> std::io::Result<()> {
    let dir = LOG.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| l.dir.clone()).unwrap_or_default(); let mut t = format!("ascii live support file\n=======================\n{facts}\n"); for n in ["asciilive.1.log", "asciilive.log"] { if let Ok(b) = std::fs::read(dir.join(n)) { let s = String::from_utf8_lossy(&b); let from = s.char_indices().map(|c| c.0).find(|i| s.len() - i <= 1 << 20).unwrap_or(0); t += &format!("\n----- {n} -----\n{}", &s[from..]); } }
    std::fs::write(to, hide_own(&hide_user(&t)).replace("\r\n", "\n").replace('\n', "\r\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test] fn uhrzeit() { assert_eq!(stamp(1_798_585_362_798), "2026-12-29 23:02:42.798"); assert_eq!(stamp(951_782_400_000), "2000-02-29 00:00:00.000"); }
    #[test] fn nichts_persoenliches() {
        let h = hide_own("lade user/foto-oma-erna, dann foto-oma-erna/main.js und builtin/matrix"); assert!(!h.contains("oma") && h.contains("builtin/matrix") && h.contains("/main.js"), "{h}"); assert_eq!(hide_own(&h), h);
        let v = json!({ "locationLat": 52.5, "weatherCity": "Hamburg", "colorTheme": "amber", "values": { "builtin/kacheln": { "layout": "{\"tiles\":[{\"items\":\"Arzt anrufen\"}]}", "fontSize": 9 }, "builtin/schriftzug": { "text": "Mein Name", "color": "#ff0000", "style": "feuer" } } });
        let s = settings(v.as_object().unwrap()).to_string(); for x in ["52.5", "Hamburg", "Arzt", "Mein Name"] { assert!(!s.contains(x), "{x}"); } for x in ["amber", "#ff0000", "feuer", "9"] { assert!(s.contains(x), "{x}"); }
    }
    #[test] fn schreibt_und_fasst_zusammen() { let d = std::env::temp_dir().join(format!("al-log-{}", std::process::id())); assert!(open(d.clone(), false)); debug(|| panic!("darf nicht laufen")); for _ in 0..100 { error("gleich"); } log("anders"); let t = std::fs::read_to_string(d.join("asciilive.log")).unwrap(); assert!(t.contains("anders") && t.lines().count() < 12); assert!(!open(d.clone(), true)); debug(|| "genau".into()); close(); assert!(open(d.clone(), false)); let f = d.join("s.txt"); write_file(&f, "Fakten").unwrap(); let t = std::fs::read_to_string(f).unwrap(); assert!(t.contains("Fakten") && t.contains("genau")); std::panic::take_hook(); std::fs::remove_dir_all(d).unwrap(); }
}
