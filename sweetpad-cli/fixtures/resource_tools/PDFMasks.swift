import UIKit

struct AlphaRaster {
    let width: Int
    let height: Int
    let pixels: [UInt8]

    @MainActor init(_ name: String, in bundle: Bundle, traits: UITraitCollection) {
        guard let image = UIImage(named: name, in: bundle, compatibleWith: traits),
              let raster = image.cgImage, image.scale == traits.displayScale else {
            fatalError("Missing \(name) at \(traits.displayScale)x in \(bundle.bundleURL.lastPathComponent)")
        }
        width = raster.width
        height = raster.height
        let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        context.setBlendMode(.copy)
        context.draw(raster, in: CGRect(x: 0, y: 0, width: width, height: height))
        let rgba = context.data!.assumingMemoryBound(to: UInt8.self)
        pixels = (0..<(width * height)).map { rgba[$0 * 4 + 3] }
    }

    subscript(x: Int, y: Int) -> UInt8 { pixels[y * width + x] }
}

@available(iOS 17.0, *)
@MainActor func pdfTraits(scale: Int) -> UITraitCollection {
    UITraitCollection {
        $0.displayScale = CGFloat(scale)
        $0.layoutDirection = .leftToRight
        $0.userInterfaceStyle = .light
    }
}

@available(iOS 17.0, *)
@MainActor func checkPDFMasks(linux: Bundle, xcode: Bundle) {
    for scale in 1...3 {
        let traits = pdfTraits(scale: scale)
        for bundle in [xcode, linux] {
            let mask = AlphaRaster("AlphaCutout", in: bundle, traits: traits)
            precondition(mask.width == 16 * scale && mask.height == 12 * scale, "Wrong AlphaCutout dimensions at \(scale)x")
            precondition(mask[0, 0] == 0 && mask[3 * scale, 3 * scale] == 255 && mask[6 * scale, 6 * scale] == 0,
                         "Lost the AlphaCutout mask at \(scale)x in \(bundle.bundleURL.lastPathComponent)")
            precondition(abs(Int(mask[8 * scale, 6 * scale]) - 128) <= 1, "Wrong partial alpha in \(bundle)")
        }
    }
}
