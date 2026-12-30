//! Turning stored frames upright.

/// How a frame is shown: the stored pixel `(x, y)` at `(a x + c y, b x + d y)`, moved so that
/// all are inside. Each is -1, 0 or 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn {
    a: isize,
    b: isize,
    c: isize,
    d: isize,
}

impl Turn {
    pub const NONE: Self = Self {
        a: 1,
        b: 0,
        c: 0,
        d: 1,
    };

    /// None unless it is by quarter turns, mirrored or not.
    pub fn new([a, b, c, d]: [f64; 4]) -> Option<Self> {
        let size = a.hypot(b);
        let whole = |v: f64| {
            let v = v / size;
            ((v - v.round()).abs() < 1e-3).then_some(v.round() as isize)
        };
        let turn = Self {
            a: whole(a)?,
            b: whole(b)?,
            c: whole(c)?,
            d: whole(d)?,
        };
        let determinant = turn.a * turn.d - turn.b * turn.c;
        (determinant.abs() == 1).then_some(turn)
    }

    /// The size and pixels of the upright frame. `pixel` gives those of the stored one.
    pub fn apply<P>(
        self,
        (width, height): (usize, usize),
        pixel: impl Fn(usize, usize) -> P,
    ) -> ((usize, usize), Vec<P>) {
        let size = if self.a == 0 {
            (height, width)
        } else {
            (width, height)
        };
        // Its inverse is its transpose.
        let start = |sum: isize, count: usize| if sum < 0 { count as isize - 1 } else { 0 };
        let (left, top) = (
            start(self.a + self.b, width),
            start(self.c + self.d, height),
        );
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..size.1 as isize {
            pixels.extend((0..size.0 as isize).map(|x| {
                let from = (
                    left + self.a * x + self.b * y,
                    top + self.c * x + self.d * y,
                );
                pixel(from.0 as usize, from.1 as usize)
            }));
        }
        (size, pixels)
    }
}

#[cfg(test)]
#[path = "../tests/unit/turn.rs"]
mod tests;
