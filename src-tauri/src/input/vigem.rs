//! The virtual Xbox 360 controller on Windows, made by the ViGEmBus driver (through the
//! vigem-client crate, which talks to the driver directly). The driver is the player's to
//! install; without it `check` and `plug_in` say it is missing.

use vigem_client::{Client, Error, TargetId, XButtons, XGamepad, Xbox360Wired};

use super::{PadProblem, VirtualPad};
use crate::mapping::Pad;

fn problem(e: Error) -> PadProblem {
    match e {
        Error::BusNotFound => PadProblem::Missing,
        Error::BusVersionMismatch => {
            PadProblem::Failed("The ViGEmBus driver on this PC is too old for PSP-Controller: install version 1.22.0 over it.".into())
        }
        Error::BusAccessFailed(code) => PadProblem::Failed(format!("The ViGEmBus driver did not let PSP-Controller in (error {code}).")),
        e => PadProblem::Failed(format!("The virtual controller could not be plugged in ({e}).")),
    }
}

/// Opens the driver and asks for its version; nothing is plugged in.
pub fn check() -> Result<(), PadProblem> {
    Client::connect().map(drop).map_err(problem)
}

pub struct ViGEmPad {
    target: Xbox360Wired<Client>,
}

pub fn plug_in() -> Result<ViGEmPad, PadProblem> {
    let client = Client::connect().map_err(problem)?;
    let mut target = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);
    target.plugin().map_err(problem)?;
    // Until Windows has set the controller up, reports are refused.
    target.wait_ready().map_err(problem)?;
    let mut pad = ViGEmPad { target };
    pad.update(&Pad::default()).map_err(PadProblem::Failed)?;
    Ok(pad)
}

impl VirtualPad for ViGEmPad {
    fn update(&mut self, pad: &Pad) -> Result<(), String> {
        let report = XGamepad {
            buttons: XButtons { raw: pad.buttons },
            left_trigger: pad.lt,
            right_trigger: pad.rt,
            thumb_lx: pad.lx,
            thumb_ly: pad.ly,
            thumb_rx: pad.rx,
            thumb_ry: pad.ry,
        };
        self.target.update(&report).map_err(|e| format!("The virtual controller stopped taking its state ({e})."))
    }
}

// Dropping the target unplugs the controller (vigem-client does it).

#[cfg(test)]
mod tests {
    use super::*;

    /// The bits PSP-Controller names (keys::PAD) are XInput's, as the driver takes them.
    #[test]
    fn the_buttons_are_xinputs() {
        let bit = |code: &str| crate::keys::PAD.iter().find(|p| p.0 == code).unwrap().2;
        assert_eq!(bit("PadA"), XButtons::A);
        assert_eq!(bit("PadB"), XButtons::B);
        assert_eq!(bit("PadX"), XButtons::X);
        assert_eq!(bit("PadY"), XButtons::Y);
        assert_eq!(bit("PadLB"), XButtons::LB);
        assert_eq!(bit("PadRB"), XButtons::RB);
        assert_eq!(bit("PadBack"), XButtons::BACK);
        assert_eq!(bit("PadStart"), XButtons::START);
        assert_eq!(bit("PadLS"), XButtons::LTHUMB);
        assert_eq!(bit("PadRS"), XButtons::RTHUMB);
        assert_eq!(bit("PadUp"), XButtons::UP);
        assert_eq!(bit("PadDown"), XButtons::DOWN);
        assert_eq!(bit("PadLeft"), XButtons::LEFT);
        assert_eq!(bit("PadRight"), XButtons::RIGHT);
        assert!(crate::keys::PAD.iter().all(|p| p.2 != XButtons::GUIDE));
    }

    /// Looking for the driver only opens it: it plugs nothing in. On a PC without it, it says
    /// it is missing.
    #[test]
    fn looking_for_the_driver_says_what_it_found() {
        match check() {
            Ok(()) | Err(PadProblem::Missing) | Err(PadProblem::Failed(_)) => {}
            Err(PadProblem::Unsupported) => panic!("this is Windows"),
        }
    }
}
