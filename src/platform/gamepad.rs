#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use self::linux::spawn;
#[cfg(windows)]
pub use self::windows::spawn;
