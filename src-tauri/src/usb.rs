//! The PSP on the USB cable, through nusb (WinUSB on Windows, usbfs on Linux, IOKit on macOS).
//! PSP-Controller's app on the PSP shows itself as USB device 054C:C0C1 with one interface and
//! two bulk endpoints: 0x81 from the PSP (its controls, a few hundred times a second at most),
//! 0x02 to the PSP (pictures, sound, what to show). Each message is one transfer.

use std::time::Duration;

use nusb::transfer::{Bulk, In, Out};
use nusb::{Endpoint, MaybeFuture};

use crate::proto;

/// Reads messages from the PSP. A few reads wait at all times, so the PSP never waits to send.
pub trait LinkRead: Send {
    /// The next message (one transfer), or None after `timeout`.
    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String>;
}

/// Sends messages to the PSP.
pub trait LinkWrite: Send {
    /// Sends one message (already padded, proto::finish); returns once the PSP took it, or
    /// once the one before it was taken and this one is on its way.
    fn send(&mut self, message: Vec<u8>) -> Result<(), String>;
    /// Waits until everything sent has arrived (before a new picture is taken, so a picture
    /// never waits behind another one).
    fn idle(&mut self) -> Result<(), String> {
        Ok(())
    }
}

/// What is on the USB cable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Nothing,
    /// PSP-Controller on the PSP, ready.
    Ready,
    /// PSP-Controller on the PSP, but Windows has no driver for it yet.
    NoDriver,
    /// PSP-Controller on the PSP, but the system does not let this user open it (Linux, until
    /// a udev rule allows it: access.rs).
    Refused,
    /// The PSP, but in another mode: its USB mode (memory stick), PSP-Projector, PSP-Connect.
    OtherMode(u16),
}

fn ours(d: &nusb::DeviceInfo) -> bool {
    d.vendor_id() == proto::USB_VID && d.product_id() == proto::USB_PID
}

pub fn look() -> Found {
    let devices: Vec<nusb::DeviceInfo> = match nusb::list_devices().wait() {
        Ok(list) => list.collect(),
        Err(_) => return Found::Nothing,
    };
    if let Some(d) = devices.iter().find(|d| ours(d)) {
        #[cfg(windows)]
        {
            let winusb = d.driver().is_some_and(|name| name.eq_ignore_ascii_case("winusb"));
            return if winusb { Found::Ready } else { Found::NoDriver };
        }
        #[cfg(not(windows))]
        {
            return if is_refused(d) { Found::Refused } else { Found::Ready };
        }
    }
    #[cfg(windows)]
    if crate::driver::driverless_psp() {
        return Found::NoDriver;
    }
    let others = [&proto::PID_PSP_SYSTEM[..], &[proto::PID_PROJECTOR], &proto::PID_CONNECT[..]].concat();
    match devices.iter().find(|d| d.vendor_id() == proto::USB_VID && others.contains(&d.product_id())) {
        Some(d) => Found::OtherMode(d.product_id()),
        None => Found::Nothing,
    }
}

/// Whether the system refuses this user the device: opening it fails for want of permission.
/// Nothing is asked of the PSP itself.
#[cfg(not(windows))]
fn is_refused(d: &nusb::DeviceInfo) -> bool {
    matches!(d.open().wait(), Err(e) if e.kind() == nusb::ErrorKind::PermissionDenied)
}

/// Whether PSP-Controller's device is on the cable and refused to this user.
#[cfg(target_os = "linux")]
pub fn refused() -> bool {
    look() == Found::Refused
}

const IN_SIZE: usize = 1024;
const IN_QUEUED: usize = 4;
const OUT_IN_FLIGHT: usize = 2;

pub struct UsbReader {
    ep: Endpoint<Bulk, In>,
    _iface: nusb::Interface,
}

pub struct UsbWriter {
    ep: Endpoint<Bulk, Out>,
    _iface: nusb::Interface,
    _device: nusb::Device,
}

/// Opens PSP-Controller's device on the PSP.
pub fn open() -> Result<(UsbReader, UsbWriter), String> {
    let devices = nusb::list_devices().wait().map_err(|e| format!("The USB devices could not be listed: {e}"))?;
    let info = devices.into_iter().find(ours).ok_or("The PSP is not connected.")?;
    let device = info.open().wait().map_err(|e| format!("The PSP could not be opened: {e}"))?;
    let iface = device.claim_interface(0).wait().map_err(|e| format!("The PSP's USB interface is in use: {e}"))?;
    let ep_in = iface.endpoint::<Bulk, In>(proto::EP_IN).map_err(|e| format!("The PSP's USB endpoint is missing: {e}"))?;
    let ep_out = iface.endpoint::<Bulk, Out>(proto::EP_OUT).map_err(|e| format!("The PSP's USB endpoint is missing: {e}"))?;
    let mut reader = UsbReader { ep: ep_in, _iface: iface.clone() };
    for _ in 0..IN_QUEUED {
        let buf = reader.ep.allocate(IN_SIZE);
        reader.ep.submit(buf);
    }
    Ok((reader, UsbWriter { ep: ep_out, _iface: iface, _device: device }))
}

impl LinkRead for UsbReader {
    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        let Some(c) = self.ep.wait_next_complete(timeout) else { return Ok(None) };
        if let Err(e) = c.status {
            return Err(format!("Reading from the PSP failed: {e}"));
        }
        let message = c.buffer[..c.actual_len.min(c.buffer.len())].to_vec();
        let mut buf = c.buffer;
        buf.clear();
        self.ep.submit(buf);
        Ok(Some(message))
    }
}

impl Drop for UsbReader {
    fn drop(&mut self) {
        self.ep.cancel_all();
        while self.ep.pending() > 0 && self.ep.wait_next_complete(Duration::from_millis(200)).is_some() {}
    }
}

impl LinkWrite for UsbWriter {
    fn send(&mut self, message: Vec<u8>) -> Result<(), String> {
        while self.ep.pending() >= OUT_IN_FLIGHT {
            let c = self.ep.wait_next_complete(Duration::from_secs(3)).ok_or("The PSP stopped taking messages.")?;
            c.status.map_err(|e| format!("Writing to the PSP failed: {e}"))?;
        }
        self.ep.submit(message.into());
        Ok(())
    }

    fn idle(&mut self) -> Result<(), String> {
        while self.ep.pending() > 0 {
            let c = self.ep.wait_next_complete(Duration::from_secs(3)).ok_or("The PSP stopped taking messages.")?;
            c.status.map_err(|e| format!("Writing to the PSP failed: {e}"))?;
        }
        Ok(())
    }
}

impl Drop for UsbWriter {
    fn drop(&mut self) {
        // What is still on its way gets a moment to arrive (the BYE), then is cancelled.
        while self.ep.pending() > 0 {
            if self.ep.wait_next_complete(Duration::from_millis(300)).is_none() {
                self.ep.cancel_all();
                while self.ep.pending() > 0 && self.ep.wait_next_complete(Duration::from_millis(200)).is_some() {}
                break;
            }
        }
    }
}
