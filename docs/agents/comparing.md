# Matching upstream's numbers

Based on upstream `fd2149bba`. The scripts are in `baseline`, whose README says how to run them.

- **Test each program on the baseline's inputs**, so that differences don't add up across stages.
- **Compare in two tiers:** math we port within tolerances; where a crate replaces a C++ library, by quality (cameras reconstructed, reprojection error).
- **Bit equality is not realistic.** AppleClang fuses multiply-add on arm64 and Rust doesn't. Each algorithm has its own tolerance.
- **Random sampling can match.** Seeds default to a fixed value, and `mt19937` is fully specified. `std::uniform_int_distribution` and `std::shuffle` are not, so `av_numeric::random` has libc++'s versions.
- **IDs.** Upstream builds view, intrinsic, rig and image group IDs with `std::hash`, which differs between platforms. The port's are XXH64 over an encoding of its own (`av_core::IdHasher`), so comparisons match views by image path and intrinsics by content.
