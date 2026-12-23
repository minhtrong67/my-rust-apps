//! Operating-system integration. Windows is the product target; the stubs keep
//! the portable code testable elsewhere.
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::*;
