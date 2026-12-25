//! The light values of UIKit's system colors in Xcode 27, which ibtool writes
//! beside a color's name whatever the document's resources say.
//! `fixtures/ibtool/SystemColors.xib` records them.

use super::Fallback;

/// The value of the system color `name`, or `None` for one not in the table.
#[allow(clippy::match_same_arms)] // A table, a color to a line.
pub(super) fn light(name: &str) -> Option<Fallback> {
    let rgb = |red: u8, green: u8, blue: u8, alpha: f64| {
        let [red, green, blue] = [red, green, blue].map(|c| f64::from(c) / 255.0);
        Fallback::Rgb(red, green, blue, alpha)
    };
    Some(match name {
        "systemRedColor" => rgb(255, 56, 60, 1.0),
        "systemOrangeColor" => rgb(255, 141, 40, 1.0),
        "systemYellowColor" => rgb(255, 204, 0, 1.0),
        "systemGreenColor" => rgb(52, 199, 89, 1.0),
        "systemMintColor" => rgb(0, 200, 179, 1.0),
        "systemTealColor" => rgb(0, 195, 208, 1.0),
        "systemCyanColor" => rgb(0, 192, 232, 1.0),
        "systemBlueColor" => rgb(0, 136, 255, 1.0),
        "systemIndigoColor" => rgb(97, 85, 245, 1.0),
        "systemPurpleColor" => rgb(203, 48, 224, 1.0),
        "systemPinkColor" => rgb(255, 45, 85, 1.0),
        "systemBrownColor" => rgb(172, 127, 94, 1.0),
        "systemGrayColor" => rgb(142, 142, 147, 1.0),
        "systemGray2Color" => rgb(174, 174, 178, 1.0),
        "systemGray3Color" => rgb(199, 199, 204, 1.0),
        "systemGray4Color" => rgb(209, 209, 214, 1.0),
        "systemGray5Color" => rgb(229, 229, 234, 1.0),
        "systemGray6Color" => rgb(242, 242, 247, 1.0),
        "labelColor" => Fallback::White(0.0, 1.0),
        "secondaryLabelColor" => rgb(60, 60, 67, 0.6),
        "tertiaryLabelColor" => rgb(60, 60, 67, 76.0 / 255.0),
        "quaternaryLabelColor" => rgb(60, 60, 67, 45.0 / 255.0),
        "systemBackgroundColor" => Fallback::White(1.0, 1.0),
        "secondarySystemBackgroundColor" => rgb(242, 242, 247, 1.0),
        "tertiarySystemBackgroundColor" => Fallback::White(1.0, 1.0),
        "systemGroupedBackgroundColor" => rgb(242, 242, 247, 1.0),
        "secondarySystemGroupedBackgroundColor" => Fallback::White(1.0, 1.0),
        "tertiarySystemGroupedBackgroundColor" => rgb(242, 242, 247, 1.0),
        "systemFillColor" => rgb(120, 120, 128, 0.2),
        "secondarySystemFillColor" => rgb(120, 120, 128, 0.16),
        "tertiarySystemFillColor" => rgb(118, 118, 128, 0.12),
        "quaternarySystemFillColor" => rgb(116, 116, 128, 0.08),
        "separatorColor" => rgb(60, 60, 67, 0.12),
        "opaqueSeparatorColor" => rgb(198, 198, 200, 1.0),
        "linkColor" => rgb(0, 122, 255, 1.0),
        "placeholderTextColor" => rgb(60, 60, 67, 76.0 / 255.0),
        "tintColor" => rgb(0, 136, 255, 1.0),
        _ => return None,
    })
}
