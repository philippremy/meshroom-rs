//! Checks that the processor has what the programs were compiled for.
//!
//! On Windows and Linux, x86-64 programs are compiled for x86-64-v3 (`.cargo/config.toml`): AVX2,
//! FMA and what came with them. An older processor would end them with an illegal instruction and
//! no word of why.
//!
//! `main` is too late for that: with link-time optimization, the standard library is compiled for
//! x86-64-v3 as well, with what it does before `main`. So the check is among the functions that
//! the system's startup code calls first. It is compiled the same way, so it must give the
//! compiler no reason to use vectors: it only looks at single words and calls the system, and
//! nothing of the standard library. `examples/old_processor.rs` is for trying it on an emulated
//! old processor, which has to be done again after a change here.

/// Put into a program's `main.rs`: the check, before `main` runs. With `window`, for a program
/// without a console, Windows shows the message in a box.
#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
#[macro_export]
macro_rules! check_processor {
    () => {
        $crate::check_processor!(@console);
    };
    (window) => {
        $crate::check_processor!(@window);
    };
    (@$how:ident) => {
        // Before the standard library's own, which has the number 99.
        #[cfg_attr(windows, unsafe(link_section = ".CRT$XCB"))]
        #[cfg_attr(not(windows), unsafe(link_section = ".init_array.00001"))]
        #[used]
        static CHECK_PROCESSOR: extern "C" fn() = $crate::processor::x86::$how;
    };
}

/// Nothing to check: the program is compiled for every processor of its kind.
#[cfg(not(all(target_arch = "x86_64", target_feature = "avx2")))]
#[macro_export]
macro_rules! check_processor {
    ($($how:ident)?) => {};
}

#[doc(hidden)]
#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
pub mod x86;
