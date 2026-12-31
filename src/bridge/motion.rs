//! Where everything is at each moment. Plain numbers only, so it can be tested without a browser.
use std::f32::consts::{PI, TAU};

/// Column-major 4x4 matrix, as WebGL wants it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat(pub [f32; 16]);
pub type V3 = [f32; 3];

impl Mat {
    pub fn scale(x: f32, y: f32, z: f32) -> Mat {
        Mat([x, 0., 0., 0., 0., y, 0., 0., 0., 0., z, 0., 0., 0., 0., 1.])
    }
    pub fn shift(v: V3) -> Mat {
        Mat([1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., v[0], v[1], v[2], 1.])
    }
    pub fn turn_x(a: f32) -> Mat {
        let (s, c) = a.sin_cos();
        Mat([1., 0., 0., 0., 0., c, s, 0., 0., -s, c, 0., 0., 0., 0., 1.])
    }
    pub fn turn_y(a: f32) -> Mat {
        let (s, c) = a.sin_cos();
        Mat([c, 0., -s, 0., 0., 1., 0., 0., s, 0., c, 0., 0., 0., 0., 1.])
    }
    pub fn turn_z(a: f32) -> Mat {
        let (s, c) = a.sin_cos();
        Mat([c, s, 0., 0., -s, c, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.])
    }
    pub fn perspective(fov: f32, aspect: f32, near: f32, far: f32) -> Mat {
        let f = 1.0 / (fov / 2.0).tan();
        let d = near - far;
        Mat([f / aspect, 0., 0., 0., 0., f, 0., 0., 0., 0., (far + near) / d, -1., 0., 0., 2. * far * near / d, 0.])
    }
    pub fn at(&self, p: V3) -> V3 {
        let m = &self.0;
        std::array::from_fn(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r])
    }
}
impl std::ops::Mul for Mat {
    type Output = Mat;
    fn mul(self, b: Mat) -> Mat {
        Mat(std::array::from_fn(|i| (0..4).map(|k| self.0[k * 4 + i % 4] * b.0[i / 4 * 4 + k]).sum()))
    }
}

// ---------- Layout ----------

/// Bridge pieces, left to right. The ones in `LOOSE` are the broken middle.
pub const PIECES: usize = 17;
pub const PIECE: f32 = 0.53;
pub const LOOSE: std::ops::Range<usize> = 5..11;
const HALF: f32 = PIECES as f32 * PIECE / 2.0;
/// Where each side of the bridge is held by its letter.
const V_X: f32 = -2.7;
const K_X: f32 = 1.7;

fn deck(x: f32) -> f32 {
    1.2 + 0.55 * (1.0 - (x / HALF).powi(2))
}
fn rest(i: usize) -> (V3, f32) {
    let x = (i as f32 - (PIECES / 2) as f32) * PIECE;
    ([x, deck(x), 0.0], (-1.1 * x / (HALF * HALF)).atan())
}

// ---------- Timing, in seconds ----------

/// The gap is left open long enough to be noticed.
pub const HOLD: f32 = 1.2;
const JOIN: f32 = 0.95;
const STEP: f32 = 0.24;
/// The last piece lands.
pub const LOCK: f32 = HOLD + 0.2 + 2.0 * STEP + JOIN;
const WALK: f32 = 3.2;
pub const PEOPLE: usize = 8;
/// Nothing moves after this.
pub const END: f32 = LOCK + 0.3 + 0.28 * 3.0 + WALK + 0.2;

fn ramp(t: f32, start: f32, length: f32) -> f32 {
    ((t - start) / length).clamp(0.0, 1.0)
}
fn smooth(p: f32) -> f32 {
    p * p * (3.0 - 2.0 * p)
}
/// Goes slightly past the target and settles back, like something clicking into place.
fn snap(p: f32) -> f32 {
    let q = p - 1.0;
    1.0 + 2.3 * q * q * q + 1.3 * q * q
}
/// How far apart the two sides still are, 1 to 0.
fn apart(t: f32) -> f32 {
    1.0 - smooth(ramp(t, HOLD, LOCK - HOLD))
}
/// The whole deck gives a little when the last piece lands, most in the middle.
fn bounce(x: f32, t: f32) -> f32 {
    let s = t - LOCK;
    if s <= 0.0 || t >= END {
        return 0.0;
    }
    -0.16 * (s * 13.0).sin() * (-s * 3.6).exp() * (1.0 - (x / HALF).powi(2))
}

// ---------- Placement ----------

/// The V (`side` -1) or the K (`side` 1). They lean away from each other until joined.
pub fn letter(side: f32, t: f32) -> Mat {
    let a = apart(t);
    Mat::shift([side * 0.5 * a, 0.0, 0.0]) * Mat::turn_z(-side * 0.075 * a)
}

/// Offset and turn of each loose piece while broken.
const DRIFT: [(V3, V3); 6] = [
    ([-0.35, -0.75, 0.35], [0.5, 0.3, -0.75]),
    ([-0.15, 0.75, -0.3], [-0.6, 0.5, 0.5]),
    ([-0.2, -1.0, 0.6], [0.9, -0.4, 0.35]),
    ([0.2, 1.25, 0.2], [0.5, 0.7, -0.45]),
    ([0.1, -0.7, -0.4], [-0.7, 0.3, 0.8]),
    ([0.4, 0.45, 0.45], [0.6, -0.6, 0.65]),
];

pub fn piece(i: usize, t: f32) -> Mat {
    let (c, slope) = rest(i);
    let settled = Mat::shift([c[0], c[1] + bounce(c[0], t), c[2]]) * Mat::turn_z(slope);
    if LOOSE.contains(&i) {
        let k = i - LOOSE.start;
        // From the two sides towards the middle.
        let order = k.min(LOOSE.len() - 1 - k) as f32;
        let left = 1.0 - snap(ramp(t, HOLD + 0.2 + order * STEP, JOIN));
        if left == 0.0 {
            return settled;
        }
        let (off, turn) = DRIFT[k];
        let float = 0.07 * (t * 2.1 + k as f32 * 1.7).sin();
        return Mat::shift([off[0] * left, (off[1] + float) * left, off[2] * left])
            * settled
            * Mat::turn_x(turn[0] * left)
            * Mat::turn_y(turn[1] * left)
            * Mat::turn_z(turn[2] * left);
    }
    // Still held by a letter, with the broken end sagging.
    let side = if i < LOOSE.start { -1.0 } else { 1.0 };
    let hold = if side < 0.0 { V_X } else { K_X };
    let sag = side * 0.17 * apart(t);
    letter(side, t) * Mat::shift([hold, 1.4, 0.0]) * Mat::turn_z(sag) * Mat::shift([-hold, -1.4, 0.0]) * settled
}

/// Heights differ, as people's do.
const HEIGHT: [f32; PEOPLE] = [1.15, 1.04, 1.24, 0.98, 1.2, 1.08, 1.26, 1.1];

/// People come from both ends and stop together over the join.
pub fn person(i: usize, t: f32) -> Mat {
    let from_left = i < PEOPLE / 2;
    let turn = if from_left { PEOPLE / 2 - 1 - i } else { i - PEOPLE / 2 };
    let p = ramp(t, LOCK + 0.3 + turn as f32 * 0.28, WALK);
    let going = 1.0 - (1.0 - p).powf(1.6);
    let start = if from_left { -HALF + 0.1 } else { HALF - 0.1 };
    let end = -0.12 + (i as f32 - (PEOPLE as f32 - 1.0) / 2.0) * 0.37;
    let x = start + (end - start) * going;
    let hop = 0.07 * (going * 9.0 * PI).sin().abs();
    let lean = 0.05 * (going * 9.0 * PI).sin();
    let size = HEIGHT[i] * smooth(ramp(p, 0.0, 0.08));
    let lane = if i.is_multiple_of(2) { 0.76 } else { 0.62 };
    Mat::shift([x, deck(x) + 0.07 + bounce(x, t) + hop, lane]) * Mat::turn_z(lean) * Mat::scale(size, size, size)
}

/// Eye position and view matrix. `look` is the pointer, -1 to 1 each way.
pub fn camera(aspect: f32, t: f32, look: (f32, f32)) -> (V3, Mat) {
    const FOV: f32 = 28.0 / 360.0 * TAU;
    let slope = (FOV / 2.0).tan();
    // Far enough back for the scene to fit whichever way the screen is shaped.
    let back = (2.95 / slope).max(4.75 / (slope * aspect)) + 1.2;
    let yaw = -0.30 - 0.22 * apart(t) - look.0 * 0.28;
    let pitch = 0.2 + look.1 * 0.09;
    let view = Mat::shift([0.0, 0.0, -back]) * Mat::turn_x(pitch) * Mat::turn_y(yaw) * Mat::shift([0.05, -2.05, 0.0]);
    let eye = (Mat::shift([-0.05, 2.05, 0.0]) * Mat::turn_y(-yaw) * Mat::turn_x(-pitch)).at([0.0, 0.0, back]);
    (eye, Mat::perspective(FOV, aspect, back - 9.0f32.min(back - 1.0), back + 14.0) * view)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ends(i: usize, t: f32) -> (V3, V3) {
        (piece(i, t).at([-PIECE / 2.0, 0., 0.]), piece(i, t).at([PIECE / 2.0, 0., 0.]))
    }
    fn gap(i: usize, t: f32) -> f32 {
        let (a, b) = (ends(i, t).1, ends(i + 1, t).0);
        (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
    }

    #[test]
    fn starts_broken_and_ends_joined() {
        for i in LOOSE.start - 1..LOOSE.end {
            assert!(gap(i, 0.0) > 0.3, "piece {i} should start apart, gap {}", gap(i, 0.0));
        }
        for i in 0..PIECES - 1 {
            assert!(gap(i, END) < 0.03, "piece {i} should end joined, gap {}", gap(i, END));
        }
    }

    #[test]
    fn the_join_lies_between_the_letters() {
        let (first, last) = (rest(LOOSE.start).0[0], rest(LOOSE.end - 1).0[0]);
        assert!(first > V_X && last < K_X);
        for i in 0..PEOPLE {
            let x = person(i, END).at([0.; 3])[0];
            assert!(x > V_X && x < K_X, "person {i} stops at {x}");
        }
    }

    #[test]
    fn nothing_moves_after_the_end() {
        for i in 0..PIECES {
            assert_eq!(piece(i, END), piece(i, END + 5.0));
        }
        for i in 0..PEOPLE {
            assert_eq!(person(i, END), person(i, END + 5.0));
        }
    }

    #[test]
    fn everything_stays_in_view() {
        for aspect in [0.9, 1.2, 1.8, 3.5] {
            for t in [0.0, HOLD, LOCK, END] {
                let (_, m) = camera(aspect, t, (0.0, 0.0));
                for (side, p) in [(-1.0, [-4.05, 4.82, 0.0]), (1.0, [3.8, 4.72, 0.0]), (1.0, [3.9, 0.0, 0.0])] {
                    let p = letter(side, t).at(p);
                    let w = m.0[3] * p[0] + m.0[7] * p[1] + m.0[11] * p[2] + m.0[15];
                    let q = m.at(p);
                    assert!((q[0] / w).abs() < 1.0 && (q[1] / w).abs() < 1.0, "{p:?} at {t}s, shape {aspect}");
                }
            }
        }
    }
}
