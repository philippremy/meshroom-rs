use std::arch::x86_64::__cpuid;

macro_rules! message {
    () => {
        "This program needs a processor with AVX2 (x86-64-v3): Intel Core from 2013 on, AMD \
         Ryzen, or newer."
    };
}
/// ASCII, which is the same in every code page.
const LINE: &str = concat!(message!(), "\n");

pub extern "C" fn console() {
    if !has_v3() {
        system::write(LINE);
        system::exit();
    }
}

pub extern "C" fn window() {
    if !has_v3() {
        system::write(LINE);
        #[cfg(windows)]
        system::show(concat!(message!(), "\0"));
        system::exit();
    }
}

/// `is_x86_feature_detected!` would not look: it knows what the program is compiled for.
#[inline(never)]
fn has_v3() -> bool {
    // SSE3, SSSE3, FMA, CMPXCHG16B, SSE4.1, SSE4.2, MOVBE, POPCNT, OSXSAVE, AVX and F16C.
    const LEAF_1_ECX: u32 = 1
        | 1 << 9
        | 1 << 12
        | 1 << 13
        | 1 << 19
        | 1 << 20
        | 1 << 22
        | 1 << 23
        | 1 << 27
        | 1 << 28
        | 1 << 29;
    // BMI1, AVX2 and BMI2.
    const LEAF_7_EBX: u32 = 1 << 3 | 1 << 5 | 1 << 8;
    // LAHF and LZCNT.
    const EXTENDED_ECX: u32 = 1 | 1 << 5;
    // One after the other: a leaf is only there if the ones before say so.
    __cpuid(0).eax >= 7
        && __cpuid(0x8000_0000).eax > 0x8000_0000
        && __cpuid(1).ecx & LEAF_1_ECX == LEAF_1_ECX
        && __cpuid(7).ebx & LEAF_7_EBX == LEAF_7_EBX
        && __cpuid(0x8000_0001).ecx & EXTENDED_ECX == EXTENDED_ECX
        && system_keeps_registers()
}

/// Whether the system saves the wide registers when it switches between programs.
fn system_keeps_registers() -> bool {
    const SSE_AND_AVX: u32 = 0b110;
    let enabled: u32;
    // SAFETY: called only where OSXSAVE is set, which says that this instruction is there.
    unsafe {
        std::arch::asm!("xgetbv", in("ecx") 0, out("eax") enabled, out("edx") _,
            options(nomem, nostack, preserves_flags));
    }
    enabled & SSE_AND_AVX == SSE_AND_AVX
}

#[cfg(unix)]
mod system {
    use std::ffi::c_void;

    unsafe extern "C" {
        #[link_name = "write"]
        fn write_to(file: i32, bytes: *const c_void, count: usize) -> isize;
        fn _exit(code: i32) -> !;
    }

    pub fn write(text: &str) {
        // SAFETY: as many bytes as there are.
        unsafe { write_to(2, text.as_ptr().cast(), text.len()) };
    }

    pub fn exit() -> ! {
        // SAFETY: nothing has started yet that would have to end first.
        unsafe { _exit(1) }
    }
}

#[cfg(windows)]
mod system {
    use std::{ffi::c_void, ptr::null_mut};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn WriteFile(
            file: *mut c_void,
            bytes: *const u8,
            count: u32,
            written: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
        fn ExitProcess(code: u32) -> !;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxA(window: *mut c_void, text: *const u8, title: *const u8, kind: u32) -> i32;
    }

    pub fn write(text: &str) {
        const STD_ERROR_HANDLE: u32 = -12_i32 as u32;
        let mut written = 0;
        // SAFETY: as many bytes as there are. Without a console the handle is none, which
        // `WriteFile` refuses.
        unsafe {
            let file = GetStdHandle(STD_ERROR_HANDLE);
            WriteFile(
                file,
                text.as_ptr(),
                text.len() as u32,
                &mut written,
                null_mut(),
            );
        }
    }

    /// In a box. The text ends with a zero.
    pub fn show(text: &str) {
        const ICON_ERROR: u32 = 0x10;
        // SAFETY: both texts end with a zero, and no window is given.
        unsafe {
            MessageBoxA(
                null_mut(),
                text.as_ptr(),
                c"Meshroom".as_ptr().cast(),
                ICON_ERROR,
            );
        }
    }

    pub fn exit() -> ! {
        // SAFETY: nothing has started yet that would have to end first.
        unsafe { ExitProcess(1) }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/processor/x86.rs"]
mod tests;
