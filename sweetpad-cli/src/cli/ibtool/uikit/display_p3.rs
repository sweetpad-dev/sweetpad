//! Display P3 to extended sRGB, the space `UIColor`'s components are in.
//!
//! The two share the D65 white point and the transfer curve, so only the
//! primaries differ. A color outside sRGB's gamut lands outside 0…1.

/// Linear Display P3 to linear sRGB.
const MATRIX: [[f64; 3]; 3] = [
    [1.224_940_176_280_561, -0.224_940_176_280_561, 0.0],
    [-0.042_056_954_709_688, 1.042_056_954_709_688, 0.0],
    [
        -0.019_637_554_590_334,
        -0.078_636_045_550_632,
        1.098_273_600_140_966,
    ],
];

pub(super) fn to_extended_srgb(components: [f64; 3]) -> [f64; 3] {
    let linear = components.map(decode);
    MATRIX.map(|row| encode(row.iter().zip(linear).map(|(m, c)| m * c).sum()))
}

fn decode(value: f64) -> f64 {
    let magnitude = value.abs();
    let linear = if magnitude <= 0.04045 {
        magnitude / 12.92
    } else {
        ((magnitude + 0.055) / 1.055).powf(2.4)
    };
    linear.copysign(value)
}

fn encode(value: f64) -> f64 {
    let magnitude = value.abs();
    let encoded = if magnitude <= 0.003_130_8 {
        magnitude * 12.92
    } else {
        1.055 * magnitude.powf(1.0 / 2.4) - 0.055
    };
    encoded.copysign(value)
}

#[cfg(test)]
mod tests {
    use super::to_extended_srgb;

    fn assert_close(actual: [f64; 3], expected: [f64; 3]) {
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < 5e-4, "{actual:?} isn't {expected:?}");
        }
    }

    #[test]
    fn a_display_p3_color_keeps_what_srgb_cannot_hold() {
        assert_close(
            to_extended_srgb([1.0, 0.0, 0.0]),
            [1.0930, -0.2267, -0.1501],
        );
        assert_close(
            to_extended_srgb([0.0, 1.0, 0.0]),
            [-0.5116, 1.0183, -0.3107],
        );
    }

    #[test]
    fn grays_are_the_same_in_both_spaces() {
        for gray in [0.0, 0.02, 0.5, 1.0] {
            assert_close(to_extended_srgb([gray; 3]), [gray; 3]);
        }
    }
}
