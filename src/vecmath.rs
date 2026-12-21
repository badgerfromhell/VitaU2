//! Small vector, matrix and angle helpers shared across the runtime.
//!
//! These lived in `main.rs`, which only compiles for the Vita target and so can
//! carry no tests at all - while being used by the wheel-contact solver, the
//! chassis solver, the camera and the renderer. That makes them the right first
//! thing to move out: nothing here touches `main.rs` state, every caller keeps
//! its spelling, and each function gets the test it never had.

pub fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn normalize(value: [f32; 3]) -> [f32; 3] {
    let length = dot(value, value).sqrt();
    if length <= 0.000_01 {
        [0.0, 0.0, 0.0]
    } else {
        [value[0] / length, value[1] / length, value[2] / length]
    }
}

pub fn triangle_normal(points: &[[f32; 3]; 3]) -> [f32; 3] {
    let ab = [
        points[1][0] - points[0][0],
        points[1][1] - points[0][1],
        points[1][2] - points[0][2],
    ];
    let ac = [
        points[2][0] - points[0][0],
        points[2][1] - points[0][1],
        points[2][2] - points[0][2],
    ];
    cross(ab, ac)
}

pub fn multiply_matrix(left: [f32; 16], right: [f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for column in 0..4 {
        for row in 0..4 {
            out[column * 4 + row] = (0..4)
                .map(|axis| left[axis * 4 + row] * right[column * 4 + axis])
                .sum();
        }
    }
    out
}

pub fn wrapped_angle_delta(target: f32, current: f32) -> f32 {
    let mut delta = target - current;
    while delta > std::f32::consts::PI {
        delta -= std::f32::consts::TAU;
    }
    while delta < -std::f32::consts::PI {
        delta += std::f32::consts::TAU;
    }
    delta
}

pub fn closest_point_on_segment(point: [f32; 2], a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    let edge = [b[0] - a[0], b[1] - a[1]];
    let length_squared = edge[0] * edge[0] + edge[1] * edge[1];
    if length_squared <= 0.000_001 {
        return a;
    }
    let t = (((point[0] - a[0]) * edge[0] + (point[1] - a[1]) * edge[1]) / length_squared)
        .clamp(0.0, 1.0);
    [a[0] + edge[0] * t, a[1] + edge[1] * t]
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-5;

    #[test]
    fn dot_and_cross_agree_with_the_right_hand_rule() {
        let x = [1.0, 0.0, 0.0];
        let y = [0.0, 1.0, 0.0];
        assert!(dot(x, y).abs() < EPS);
        assert_eq!(cross(x, y), [0.0, 0.0, 1.0]);
        assert_eq!(cross(y, x), [0.0, 0.0, -1.0]);
    }

    #[test]
    fn normalising_a_degenerate_vector_does_not_produce_nans() {
        for value in normalize([0.0, 0.0, 0.0]) {
            assert!(value.is_finite(), "a zero vector must not normalise to NaN");
        }
    }

    #[test]
    fn a_normalised_vector_has_unit_length() {
        let n = normalize([3.0, 4.0, 12.0]);
        assert!((dot(n, n).sqrt() - 1.0).abs() < EPS);
    }

    /// The sign of this is the whole basis of the signed wheel test: a face
    /// wound counter-clockwise seen from above is ground, and the same face
    /// wound the other way is a ceiling.
    #[test]
    fn triangle_winding_decides_the_sign_of_the_up_component() {
        let up = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let down = [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
        assert!(triangle_normal(&up)[2] > 0.0);
        assert!(triangle_normal(&down)[2] < 0.0);
    }

    #[test]
    fn a_degenerate_triangle_has_a_zero_normal_rather_than_a_nan() {
        let n = triangle_normal(&[[1.0, 2.0, 3.0]; 3]);
        assert_eq!(n, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn multiplying_by_the_identity_changes_nothing() {
        let identity = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let m = [
            2.0, 3.0, 5.0, 7.0, 11.0, 13.0, 17.0, 19.0, 23.0, 29.0, 31.0, 37.0, 41.0, 43.0, 47.0,
            53.0,
        ];
        assert_eq!(multiply_matrix(m, identity), m);
        assert_eq!(multiply_matrix(identity, m), m);
    }

    /// The camera blends toward a heading every frame; without wrapping, a car
    /// crossing due south makes it take the long way round.
    #[test]
    fn angle_delta_takes_the_short_way_across_the_seam() {
        let pi = std::f32::consts::PI;
        assert!((wrapped_angle_delta(-3.1, 3.1) - (2.0 * pi - 6.2)).abs() < 1e-4);
        assert!((wrapped_angle_delta(3.1, -3.1) + (2.0 * pi - 6.2)).abs() < 1e-4);
        assert!(wrapped_angle_delta(0.2, 0.1) > 0.0);
        assert!(wrapped_angle_delta(0.1, 0.2) < 0.0);
    }

    #[test]
    fn angle_delta_never_leaves_half_a_turn() {
        let pi = std::f32::consts::PI;
        let mut angle = -20.0f32;
        while angle < 20.0 {
            let delta = wrapped_angle_delta(angle, 0.0);
            assert!(delta.abs() <= pi + 1e-4, "{angle} gave {delta}");
            angle += 0.37;
        }
    }

    #[test]
    fn the_closest_point_on_a_segment_stays_on_it() {
        let a = [0.0, 0.0];
        let b = [10.0, 0.0];
        assert_eq!(closest_point_on_segment([5.0, 4.0], a, b), [5.0, 0.0]);
        assert_eq!(
            closest_point_on_segment([-7.0, 1.0], a, b),
            a,
            "clamped to the start"
        );
        assert_eq!(
            closest_point_on_segment([99.0, 1.0], a, b),
            b,
            "clamped to the end"
        );
    }

    #[test]
    fn a_zero_length_segment_returns_its_own_point() {
        let a = [4.0, -2.0];
        assert_eq!(closest_point_on_segment([100.0, 100.0], a, a), a);
    }
}
