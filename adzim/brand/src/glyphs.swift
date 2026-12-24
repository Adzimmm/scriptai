// glyphs <PostScript font> <size> <string> : prints the outlines as SVG path data, baseline at 0,0
import CoreText
import Foundation
let a = CommandLine.arguments
let f = CTFontCreateWithName(a[1] as CFString, CGFloat(Double(a[2])!), nil)
var x: CGFloat = 0, out = ""
func p(_ q: CGPoint) -> String { String(format: "%.2f %.2f", q.x, -q.y) }
for u in a[3].utf16 {
  var c = u, g = CGGlyph(0)
  CTFontGetGlyphsForCharacters(f, &c, &g, 1)
  var t = CGAffineTransform(translationX: x, y: 0)
  if let path = CTFontCreatePathForGlyph(f, g, &t) {
    path.applyWithBlock { e in let q = e.pointee.points
      switch e.pointee.type {
      case .moveToPoint: out += "M" + p(q[0])
      case .addLineToPoint: out += "L" + p(q[0])
      case .addQuadCurveToPoint: out += "Q" + p(q[0]) + " " + p(q[1])
      case .addCurveToPoint: out += "C" + p(q[0]) + " " + p(q[1]) + " " + p(q[2])
      case .closeSubpath: out += "Z"
      @unknown default: break } }
  }
  var adv = CGSize.zero; CTFontGetAdvancesForGlyphs(f, .horizontal, &g, &adv, 1); x += adv.width
}
print(out)
