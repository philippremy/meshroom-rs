//! Identifiers derived from contents.
//!
//! Upstream hashes with the C++ standard library, whose results differ between its
//! implementations, so its identifiers differ between platforms. These are XXH64 over an
//! encoding fixed here, and are the same everywhere.

use xxhash_rust::xxh64::Xxh64;

use crate::IndexT;

/// Builds an identifier from a sequence of values.
#[derive(Clone)]
pub struct IdHasher(Xxh64);

impl Default for IdHasher {
    fn default() -> Self {
        Self(Xxh64::new(0))
    }
}

impl IdHasher {
    pub fn new() -> Self {
        Self::default()
    }

    /// The length goes first, so that neighbouring strings cannot run into each other.
    pub fn text(&mut self, text: &str) {
        self.integer(text.len() as u64);
        self.0.update(text.as_bytes());
    }

    pub fn integer(&mut self, value: u64) {
        self.0.update(&value.to_le_bytes());
    }

    pub fn number(&mut self, value: f64) {
        // Both zeros compare equal, so they must hash equally.
        let value = if value == 0.0 { 0.0 } else { value };
        self.integer(value.to_bits());
    }

    /// The identifier: below 2^31, as upstream's view identifiers are, and therefore never
    /// [`UNDEFINED_INDEX`](crate::UNDEFINED_INDEX).
    pub fn finish(&self) -> IndexT {
        (self.0.digest() & 0x7fff_ffff) as IndexT
    }

    /// The identifier, or if something else has it already, the next one for these values that
    /// is free.
    pub fn finish_unused(&self, taken: impl Fn(IndexT) -> bool) -> IndexT {
        let mut id = self.finish();
        let mut attempt = 0;
        while taken(id) {
            attempt += 1;
            let mut next = self.clone();
            next.integer(attempt);
            id = next.finish();
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(texts: &[&str]) -> IndexT {
        let mut hasher = IdHasher::new();
        for text in texts {
            hasher.text(text);
        }
        hasher.finish()
    }

    #[test]
    fn identifiers_never_change() {
        // A change here changes the identifiers of every scene.
        // XXH64 of nothing is 0xEF46DB3751D8E999.
        assert_eq!(of(&[]), 0x51D8_E999);
        let mut hasher = IdHasher::new();
        hasher.text("IMG_1024");
        hasher.integer(4032);
        hasher.number(4.89);
        assert_eq!(hasher.finish(), 421_183_429);
    }

    #[test]
    fn fields_do_not_run_together() {
        assert_ne!(of(&["ab", "c"]), of(&["a", "bc"]));
    }

    #[test]
    fn a_taken_identifier_is_passed_over() {
        let hasher = IdHasher::new();
        let first = hasher.finish();
        let second = hasher.finish_unused(|id| id == first);
        assert_ne!(first, second);
        assert_eq!(second, hasher.finish_unused(|id| id == first));
    }
}
