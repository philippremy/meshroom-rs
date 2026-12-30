//! A program that is nothing but the check, and arithmetic that needs AVX2 after it. On an old
//! processor, it has to say so and return 1 (not be ended by a signal):
//!
//! ```sh
//! cargo build --release -p av-system --example old_processor --target x86_64-unknown-linux-musl
//! qemu-x86_64 -cpu Nehalem old_processor   # also SandyBridge (AVX only) and Haswell (all of it)
//! ```

use std::process::ExitCode;

av_system::check_processor!(window);

fn main() -> ExitCode {
    let values: Vec<f32> = (0..64).map(|i| i as f32).collect();
    let sum: f32 = std::hint::black_box(&values)
        .chunks(8)
        .map(|c| c.iter().map(|v| v.mul_add(2.0, 1.0)).sum::<f32>())
        .sum();
    println!("runs: {sum}");
    ExitCode::SUCCESS
}
