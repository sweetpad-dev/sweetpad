import UIKit

private extension AlphaRaster {
    func checkInterior(against reference: AlphaRaster, name: String, scale: Int) {
        precondition(width == reference.width && height == reference.height, "\(name) has different dimensions at \(scale)x")
        precondition(pixels.contains { $0 > 0 } && reference.pixels.contains { $0 > 0 },
                     "\(name) rendered empty at \(scale)x")
        guard width > 2 && height > 2 else { return }
        let neighbors = [-width - 1, -width, -width + 1, -1, 1, width - 1, width, width + 1]
        // Core Graphics and Hayro can antialias contours differently. Sample solid and
        // clear interiors at least one pixel away from a change in the reference mask.
        for y in 1..<(height - 1) {
            for x in 1..<(width - 1) {
                let i = y * width + x, expected = reference.pixels[i]
                if (expected == 0 || expected == 255) && abs(Int(expected) - Int(pixels[i])) > 8
                    && neighbors.allSatisfy({ reference.pixels[i + $0] == expected }) {
                    preconditionFailure("\(name) at \(scale)x (\(x), \(y)): expected interior alpha \(expected), got \(pixels[i])")
                }
            }
        }
    }
}

@available(iOS 17.0, *)
@MainActor func checkCoMapsPDFs(xcode: Bundle) {
    let list = Bundle.main.url(forResource: "CoMapsPDFs", withExtension: "json")!
    let names = try! JSONDecoder().decode([String].self, from: Data(contentsOf: list))
    for scale in 1...3 {
        let traits = pdfTraits(scale: scale)
        for name in names {
            autoreleasepool {
                let reference = AlphaRaster(name, in: xcode, traits: traits)
                let linux = AlphaRaster(name, in: .main, traits: traits)
                linux.checkInterior(against: reference, name: name, scale: scale)
                if name == "ic_booking_plus" || name == "ic_booking_minus" {
                    for mask in [reference, linux] {
                        precondition(mask.width == 22 * scale && mask.height == 22 * scale, "Wrong \(name) dimensions")
                        precondition(mask[0, 0] == 0 && mask[11 * scale, 11 * scale] == 0
                                     && mask[3 * scale, 11 * scale] == 255, "Lost the \(name) ring at \(scale)x")
                        precondition(mask[11 * scale, 7 * scale] == (name == "ic_booking_plus" ? 0 : 255),
                                     "Lost the \(name) cutout at \(scale)x")
                    }
                }
            }
        }
    }
    print("Compared \(names.count) CoMaps PDF masks at 1x, 2x and 3x")
}
