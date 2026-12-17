//! Which PSP-Controller this program is.
//!
//! The base version is everything in this repository. The Pro version is the same program with
//! what Raven Suite Pro unlocks added to it, Downscaling (scale.rs): its files are in `pro/`,
//! which is not part of this repository. The cargo feature `pro` builds them in, and build.rs
//! says so when the folder and the feature do not agree.

use serde::Serialize;

/// Raven Suite Pro on this PC, in the Pro version: the entitlement Raven Suite keeps, and what
/// it unlocks.
#[cfg(feature = "pro")]
#[path = "../../pro/src/entitlement.rs"]
mod entitlement;

/// This program is the Pro version.
pub const PRO: bool = cfg!(feature = "pro");

/// The version as the program shows it: "0.5.0", and "0.5.0 Pro" for the Pro version.
pub const VERSION: &str = if PRO { concat!(env!("CARGO_PKG_VERSION"), " Pro") } else { env!("CARGO_PKG_VERSION") };

/// Raven Suite Pro, for the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProStatus {
    /// This program is the Pro version. The base version has no Pro feature in it, and says
    /// where one would be that it comes with Raven Suite Pro.
    pub build: bool,
    /// The Pro version: how Pro stands on this PC, "none", "on", "expired" or "unconfirmed".
    pub standing: &'static str,
    /// The Pro version: Pro unlocks Downscaling.
    pub downscaling: bool,
}

impl Default for ProStatus {
    fn default() -> ProStatus {
        ProStatus { build: PRO, standing: "none", downscaling: false }
    }
}

/// The engine's look at Raven Suite Pro, once a second.
#[cfg(feature = "pro")]
pub use entitlement::Lookout;

/// The engine's look at Raven Suite Pro, once a second: the base version has nothing to look
/// at, and nothing is ever unlocked.
#[cfg(not(feature = "pro"))]
#[derive(Default)]
pub struct Lookout;

#[cfg(not(feature = "pro"))]
impl Lookout {
    pub fn new() -> Lookout {
        Lookout
    }

    pub fn look(&mut self) -> ProStatus {
        ProStatus::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_says_which_program_this_is() {
        if PRO {
            assert_eq!(VERSION, concat!(env!("CARGO_PKG_VERSION"), " Pro"));
        } else {
            assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
        }
        assert_eq!(ProStatus::default(), ProStatus { build: PRO, standing: "none", downscaling: false });
        assert_eq!(serde_json::to_string(&ProStatus::default()).unwrap(), format!(r#"{{"build":{PRO},"standing":"none","downscaling":false}}"#));
    }

    /// The base version looks at nothing: whatever Raven Suite keeps on this PC, nothing is
    /// unlocked.
    #[cfg(not(feature = "pro"))]
    #[test]
    fn the_base_version_unlocks_nothing() {
        let mut lookout = Lookout::new();
        assert_eq!(lookout.look(), ProStatus { build: false, standing: "none", downscaling: false });
    }
}
