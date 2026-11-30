import UIKit

private struct SymbolMaster: Hashable, Decodable {
    let name, weight, size: String
}

private struct CachedMaster: Hashable, Decodable {
    let name, weight, size: String
    let display: Int
}

private struct SymbolCatalog: Decodable {
    let names: [String]
    let generated: Set<SymbolMaster>
    let cached: Set<CachedMaster>
}

@available(iOS 17.0, *)
@MainActor func checkCustomSymbols(xcode: Bundle, linuxWidget: Bundle, xcodeWidget: Bundle) {
    let url = Bundle.main.url(forResource: "CoMapsSymbols", withExtension: "json")!
    let catalogs = try! JSONDecoder().decode([String: SymbolCatalog].self, from: Data(contentsOf: url))
    let sizes: [(CGFloat, UIImage.SymbolWeight, UIImage.SymbolScale, CGFloat, UIUserInterfaceStyle)] = [
        (15, .regular, .medium, 2, .light), (17, .regular, .medium, 3, .light), (20, .regular, .medium, 1, .dark),
        (17.03, .regular, .medium, 3, .light), (29, .bold, .large, 2, .dark), (21, .ultraLight, .small, 1, .light)
    ]
    let masterModes: [(String, UIImage.SymbolConfiguration?, Double?)] = [
        ("default", nil, nil), ("multicolor", .preferringMulticolor(), nil)
    ]
    let modes = masterModes + [
        ("monochrome", .preferringMonochrome(), nil), ("hierarchical", .init(hierarchicalColor: .systemOrange), nil),
        ("palette", .init(paletteColors: [.systemIndigo, .systemYellow, .systemTeal]), nil),
        ("variable 0", .preferringMulticolor(), 0), ("variable 0.75", .preferringMulticolor(), 0.75)
    ]
    let weights: [UIImage.SymbolWeight: String] = [.ultraLight: "Ultralight", .thin: "Thin", .light: "Light",
        .regular: "Regular", .medium: "Medium", .semibold: "Semibold", .bold: "Bold", .heavy: "Heavy", .black: "Black"]
    let scales: [UIImage.SymbolScale: String] = [.small: "Small", .medium: "Medium", .large: "Large"]
    var cases = sizes.map { ($0, modes) }
    for weight in weights.keys.sorted(by: { $0.rawValue < $1.rawValue }) {
        for scale in [UIImage.SymbolScale.small, .medium, .large] where weight != .regular || scale != .medium {
            cases.append(((17, weight, scale, 2, .light), masterModes))
        }
    }
    var comparisons = 0, failures = 0
    for (catalog, linux, native) in [("app", Bundle.main, xcode), ("widget", linuxWidget, xcodeWidget)] {
        let assets = catalogs[catalog]!
        for ((points, weight, size, display, style), sampleModes) in cases {
            let traits = UITraitCollection {
                $0.displayScale = display
                $0.userInterfaceStyle = style
                $0.layoutDirection = .leftToRight
            }
            let base = UIImage.SymbolConfiguration(pointSize: points, weight: weight, scale: size)
            traits.performAsCurrent {
                for name in assets.names {
                    let master = CachedMaster(name: name, weight: weights[weight]!, size: scales[size]!, display: Int(display))
                    let cached = assets.cached.contains(master) && [15, 17, 20].contains(points.rounded())
                    let generated = assets.generated.contains(SymbolMaster(name: name, weight: master.weight, size: master.size))
                    for (mode, colors, variable) in sampleModes {
                        autoreleasepool {
                            let config = (colors.map { base.applying($0) } ?? base).withTraitCollection(traits)
                            let label = "\(catalog)/\(name) \(master.weight)-\(master.size) \(mode), \(points)pt at \(display)x"
                            func load(_ bundle: Bundle) -> UIImage {
                                let image: UIImage?
                                if let variable {
                                    image = UIImage(named: name, in: bundle, variableValue: variable, configuration: config)
                                } else {
                                    image = UIImage(named: name, in: bundle, with: config)
                                }
                                guard let image, image.isSymbolImage else { fatalError("Missing \(label) in \(bundle)") }
                                return image
                            }
                            let test = load(linux), reference = load(native)
                            comparisons += 1
                            let reason: String?
                            if test.size != reference.size || test.baselineOffsetFromBottom != reference.baselineOffsetFromBottom
                                || test.alignmentRectInsets != reference.alignmentRectInsets {
                                func layout(_ image: UIImage) -> String {
                                    let baseline = String(describing: image.baselineOffsetFromBottom)
                                    return "\(image.size), baseline \(baseline), insets \(image.alignmentRectInsets)"
                                }
                                reason = "layout differs: Xcode \(layout(reference)), Linux \(layout(test))"
                            } else {
                                reason = SymbolPixels(test, scale: display).difference(from: SymbolPixels(reference, scale: display),
                                    cached: cached, fractional: points != points.rounded(), generated: generated)
                            }
                            if let reason {
                                failures += 1
                                if failures <= 20 { print("\(label): \(reason)"); fflush(stdout) }
                            }
                        }
                    }
                }
            }
        }
    }
    precondition(failures == 0, "\(failures) of \(comparisons) custom symbol renderings differ")
    print("Compared CoMaps symbols in UIKit: \(catalogs["app"]!.names.count) app and \(catalogs["widget"]!.names.count) widget sets, \(comparisons) renderings")
}
