// shrink <in.png> <size> <out.png> : exact box average, so shapes drawn on the small pixel grid stay sharp
import CoreGraphics
import Foundation
import ImageIO
let a = CommandLine.arguments, n = Int(a[2])!
let src = CGImageSourceCreateImageAtIndex(CGImageSourceCreateWithURL(URL(fileURLWithPath: a[1]) as CFURL, nil)!, 0, nil)!
let W = src.width, k = W / n, cs = CGColorSpace(name: CGColorSpace.sRGB)!
let info = CGImageAlphaInfo.premultipliedLast.rawValue
let c = CGContext(data: nil, width: W, height: W, bitsPerComponent: 8, bytesPerRow: W * 4, space: cs, bitmapInfo: info)!
c.setBlendMode(.copy); c.draw(src, in: CGRect(x: 0, y: 0, width: W, height: W))
let d = CGContext(data: nil, width: n, height: n, bitsPerComponent: 8, bytesPerRow: n * 4, space: cs, bitmapInfo: info)!
let s = c.data!.assumingMemoryBound(to: UInt8.self), o = d.data!.assumingMemoryBound(to: UInt8.self)
for y in 0..<n { for x in 0..<n { for ch in 0..<4 {
  var t = 0
  for j in 0..<k { for i in 0..<k { t += Int(s[((y * k + j) * W + x * k + i) * 4 + ch]) } }
  o[(y * n + x) * 4 + ch] = UInt8((t + k * k / 2) / (k * k)) } } }
let dst = CGImageDestinationCreateWithURL(URL(fileURLWithPath: a[3]) as CFURL, "public.png" as CFString, 1, nil)!
CGImageDestinationAddImage(dst, d.makeImage()!, nil); CGImageDestinationFinalize(dst)
