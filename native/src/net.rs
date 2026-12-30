//! Kleine Abrufe über HTTPS für die Szenen (Wetter).
#[cfg(windows)]
pub fn get(url: &str) -> Option<(i32, Vec<u8>)> { crate::win::sys::http(url, 4 << 20, false).ok() }
#[cfg(not(windows))]
pub fn get(url: &str) -> Option<(i32, Vec<u8>)> { let o = std::process::Command::new("curl").args(["-sL", "-m", "20", url]).output().ok()?; o.status.success().then_some((200, o.stdout)) }
