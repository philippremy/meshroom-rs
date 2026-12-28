//! Turning stored frames upright.
#![cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]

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
mod tests {
    use super::*;

    /// 1 2 3
    /// 4 5 6
    fn turned(turn: [f64; 4]) -> ((usize, usize), Vec<usize>) {
        Turn::new(turn).unwrap().apply((3, 2), |x, y| 1 + x + 3 * y)
    }

    #[test]
    fn frames_are_turned_upright() {
        assert_eq!(turned([1.0, 0.0, 0.0, 1.0]).1, [1, 2, 3, 4, 5, 6]);
        // Clockwise by 90 degrees, as a phone held upright writes.
        assert_eq!(
            turned([0.0, 1.0, -1.0, 0.0]),
            ((2, 3), vec![4, 1, 5, 2, 6, 3])
        );
        assert_eq!(turned([-1.0, 0.0, 0.0, -1.0]).1, [6, 5, 4, 3, 2, 1]);
        assert_eq!(
            turned([0.0, -1.0, 1.0, 0.0]),
            ((2, 3), vec![3, 6, 2, 5, 1, 4])
        );
        // Mirrored.
        assert_eq!(turned([-1.0, 0.0, 0.0, 1.0]).1, [3, 2, 1, 6, 5, 4]);
        assert_eq!(turned([0.0, 1.0, 1.0, 0.0]).1, [1, 4, 2, 5, 3, 6]);
        assert_eq!(Turn::new([0.7, 0.7, -0.7, 0.7]), None);
        assert_eq!(Turn::new([0.0; 4]), None);
    }
}
