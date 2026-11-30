import UIKit

@available(iOS 17.0, *)
@MainActor func checkLayeredSymbol(linux: Bundle, xcode: Bundle) {
    // Badge has two static vector masters. Use a large point size so UIKit draws
    // the authored layers on both backends, including the monochrome cutout.
    let colors: [UIImage.SymbolConfiguration] = [
        .preferringMonochrome(), .preferringMulticolor(), .init(hierarchicalColor: .systemOrange),
        .init(paletteColors: [.systemIndigo, .systemYellow]),
    ]
    for size: UIImage.SymbolScale in [.small, .medium] {
        let base = UIImage.SymbolConfiguration(pointSize: 40, weight: .regular, scale: size)
        for display: CGFloat in [1, 2, 3] {
            let traits = UITraitCollection {
                $0.displayScale = display
                $0.userInterfaceStyle = .light
            }
            traits.performAsCurrent {
                var renderings: [[UInt8]] = []
                for color in colors {
                    let config = base.applying(color).withTraitCollection(traits)
                    func load(_ bundle: Bundle) -> UIImage {
                        guard let image = UIImage(named: "Badge", in: bundle, with: config), image.isSymbolImage else {
                            fatalError("Missing Badge \(size) in \(bundle)")
                        }
                        return image
                    }
                    let actual = load(linux), reference = load(xcode)
                    precondition(actual.size == reference.size && actual.baselineOffsetFromBottom == reference.baselineOffsetFromBottom
                                 && actual.alignmentRectInsets == reference.alignmentRectInsets, "Badge layout differs")
                    let pixels = SymbolPixels(actual, scale: display)
                    if let reason = pixels.difference(from: SymbolPixels(reference, scale: display),
                                                      cached: false, fractional: false, generated: false) {
                        preconditionFailure("Badge \(size) at \(display)x: \(reason)")
                    }
                    renderings.append(pixels.rgba)
                }
                precondition(Set(renderings).count == colors.count, "Badge lost a rendering mode")
            }
        }
    }
    print("Compared both Badge masters in four rendering modes at 1x, 2x and 3x")
}
