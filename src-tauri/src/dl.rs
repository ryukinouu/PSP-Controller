//! Libraries of the system that are opened while the app runs and not linked into it: the
//! sound server's (libpulse) and PipeWire's. Each speaks to a service of the system and has to
//! be the system's own copy, not one packed into the AppImage; and the app still starts on a
//! system that has neither, and says what is missing where it would have used it.

use std::ffi::{c_void, CString};

/// Opens a library by the name the system's loader knows it under ("libpulse.so.0").
pub fn open(file: &str) -> Result<*mut c_void, String> {
    let name = CString::new(file).map_err(|e| e.to_string())?;
    // SAFETY: opens a library; its start-up code is the system's own.
    let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if handle.is_null() {
        return Err(format!("{file} is not on this system."));
    }
    Ok(handle)
}

/// The address of a function of an opened library.
pub fn symbol(handle: *mut c_void, file: &str, name: &str) -> Result<*mut c_void, String> {
    let wanted = CString::new(name).map_err(|e| e.to_string())?;
    // SAFETY: looks a name up in a library opened above.
    let at = unsafe { libc::dlsym(handle, wanted.as_ptr()) };
    if at.is_null() {
        return Err(format!("{file} on this system has no {name}."));
    }
    Ok(at)
}

/// Declares the functions used of a library as a structure of their addresses, with a `load`
/// that opens the library and finds each of them.
macro_rules! library {
    ($name:ident, $file:expr, { $( fn $function:ident($($argument:ty),* $(,)?) $(-> $result:ty)?; )* }) => {
        struct $name {
            $( $function: unsafe extern "C" fn($($argument),*) $(-> $result)?, )*
        }

        impl $name {
            fn load() -> Result<$name, String> {
                let handle = $crate::dl::open($file)?;
                Ok($name {
                    $(
                        // SAFETY: the address of the C function of that name, whose arguments
                        // and result are declared here as its header has them.
                        $function: unsafe {
                            std::mem::transmute::<*mut std::ffi::c_void, unsafe extern "C" fn($($argument),*) $(-> $result)?>(
                                $crate::dl::symbol(handle, $file, stringify!($function))?
                            )
                        },
                    )*
                })
            }
        }
    };
}
pub(crate) use library;
