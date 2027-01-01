// Make the opaque app icon from the packaged Bear PDF artwork on macOS.
import ImageIO
import UniformTypeIdentifiers
import CoreGraphics
import Foundation

let artwork = URL(fileURLWithPath: "../../packaging/bear-pdf-512.png")
let destination = URL(
    fileURLWithPath: "Assets.xcassets/AppIcon.appiconset/Icon.png"
)
let size = 1024
guard let source = CGImageSourceCreateWithURL(artwork as CFURL, nil),
      let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
      let output = CGImageDestinationCreateWithURL(
          destination as CFURL, UTType.png.identifier as CFString, 1, nil
      ),
      let context = CGContext(
          data: nil, width: size, height: size,
          bitsPerComponent: 8, bytesPerRow: 0,
          space: CGColorSpaceCreateDeviceRGB(),
          bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
      ) else { fatalError("Cannot load the Bear PDF icon.") }
let bounds = CGRect(x: 0, y: 0, width: CGFloat(size), height: CGFloat(size))
// Fill the transparent corners from the top middle of the source tile.
// iOS applies its own continuous corner radius.
let pixel = CGRect(x: CGFloat(image.width / 2), y: 4, width: 1, height: 1)
guard let background = image.cropping(to: pixel) else {
    fatalError("Cannot sample the icon.")
}
context.draw(background, in: bounds)
context.interpolationQuality = .high
context.draw(image, in: bounds)
guard let icon = context.makeImage() else {
    fatalError("Cannot render the icon.")
}
CGImageDestinationAddImage(output, icon, nil)
guard CGImageDestinationFinalize(output) else {
    fatalError("Cannot save the icon.")
}
