//! Keeps the library of the game in memory until the process ends.
//!
//! Godot unloads the library when the game quits. The worker threads of
//! `rayon` live as long as the process: there is no call that stops them.
//! A thread that still looks for work then runs code that is gone, and the
//! game crashes after it saved everything (S-134: 1 of 6 runs on a busy
//! computer). The nodes wait for their own jobs, but they cannot see when
//! a thread goes to sleep.
//!
//! So the game takes its library once more and never gives it back. The
//! editor does not do this: it must unload the library to load a new build.

use std::ffi::c_void;

/// Takes the library that holds this function, for the life of the process.
/// Gives false if the system refused, and the game goes on as before.
pub fn keep_loaded() -> bool {
    let here = keep_loaded as fn() -> bool as *const c_void;
    system::keep(here)
}

#[cfg(unix)]
mod system {
    use std::ffi::{c_char, c_int, c_void};
    use std::ptr;

    /// `Dl_info` of `dlfcn.h`.
    #[repr(C)]
    struct DlInfo {
        file: *const c_char,
        base: *mut c_void,
        symbol: *const c_char,
        address: *mut c_void,
    }

    extern "C" {
        fn dladdr(address: *const c_void, info: *mut DlInfo) -> c_int;
        fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
    }

    /// `RTLD_LAZY`, the same number on Linux and macOS.
    const LAZY: c_int = 1;

    pub fn keep(here: *const c_void) -> bool {
        let mut info = DlInfo {
            file: ptr::null(),
            base: ptr::null_mut(),
            symbol: ptr::null(),
            address: ptr::null_mut(),
        };
        // SAFETY: `here` is an address in this library, and `info` has the
        // layout of `Dl_info`. `dlopen` gets the name that `dladdr` gave for
        // a library that is loaded, so it runs no new code. It only counts
        // one more user, and nobody closes that one.
        unsafe {
            dladdr(here, &mut info) != 0
                && !info.file.is_null()
                && !dlopen(info.file, LAZY).is_null()
        }
    }
}

#[cfg(windows)]
mod system {
    use std::ffi::c_void;
    use std::ptr;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
    }

    /// `GET_MODULE_HANDLE_EX_FLAG_PIN`: the module stays until the process
    /// ends.
    const PIN: u32 = 1;
    /// `GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS`: `name` is an address in
    /// the module.
    const FROM_ADDRESS: u32 = 4;

    pub fn keep(here: *const c_void) -> bool {
        let mut module = ptr::null_mut();
        // SAFETY: with `FROM_ADDRESS`, `name` is an address in a loaded
        // module and is not read as text. `module` is a valid place for the
        // result.
        unsafe { GetModuleHandleExW(PIN | FROM_ADDRESS, here.cast(), &mut module) != 0 }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::ffi::{c_int, c_void};

    extern "C" {
        fn abs(n: c_int) -> c_int;
    }

    /// The test runs in a program, and `dlopen` refuses a program. So it
    /// takes the C library, which is a library like the one of the game.
    /// `tools/check.sh` looks at the real one.
    #[test]
    fn the_system_gives_a_library_once_more() {
        let there = abs as unsafe extern "C" fn(c_int) -> c_int as *const c_void;
        assert!(super::system::keep(there));
    }

    #[test]
    fn an_address_outside_all_libraries_is_refused() {
        assert!(!super::system::keep(std::ptr::null()));
    }
}
