// Writes a synthetic JPEG that carries GPS, capture date, camera and orientation metadata,
// so tests can prove that derivatives drop all of it. Usage: make-fixture <out.jpg>
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let out = URL(fileURLWithPath: CommandLine.arguments[1])
let width = 1200, height = 800
let context = CGContext(
    data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
    space: CGColorSpace(name: CGColorSpace.sRGB)!,
    bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
let gradient = CGGradient(
    colorsSpace: CGColorSpace(name: CGColorSpace.sRGB)!,
    colors: [
        CGColor(red: 0.9, green: 0.4, blue: 0.1, alpha: 1),
        CGColor(red: 0.1, green: 0.3, blue: 0.8, alpha: 1),
    ] as CFArray,
    locations: [0, 1])!
context.drawLinearGradient(
    gradient, start: .zero, end: CGPoint(x: width, y: height), options: [])

let properties: [CFString: Any] = [
    kCGImagePropertyOrientation: 6,
    kCGImagePropertyGPSDictionary: [
        kCGImagePropertyGPSLatitude: 48.8584, kCGImagePropertyGPSLatitudeRef: "N",
        kCGImagePropertyGPSLongitude: 2.2945, kCGImagePropertyGPSLongitudeRef: "E",
    ],
    kCGImagePropertyExifDictionary: [
        kCGImagePropertyExifDateTimeOriginal: "2025:07:14 18:22:31",
        kCGImagePropertyExifOffsetTimeOriginal: "+02:00",
    ],
    kCGImagePropertyTIFFDictionary: [
        kCGImagePropertyTIFFMake: "Apple", kCGImagePropertyTIFFModel: "Fixture",
    ],
]
let destination = CGImageDestinationCreateWithURL(
    out as CFURL, UTType.jpeg.identifier as CFString, 1, nil)!
CGImageDestinationAddImage(destination, context.makeImage()!, properties as CFDictionary)
guard CGImageDestinationFinalize(destination) else { exit(1) }
