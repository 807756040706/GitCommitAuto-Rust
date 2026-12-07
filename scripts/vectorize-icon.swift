import AppKit
let p = CommandLine.arguments[1]
let bitmap = NSBitmapImageRep(data: try Data(contentsOf: URL(fileURLWithPath: p)))!
let w = bitmap.pixelsWide, h = bitmap.pixelsHigh
var groups: [String: String] = [:]
for y in 0..<h {
    for x in 0..<w {
        let c = bitmap.colorAt(x: x, y: y)!.usingColorSpace(.deviceRGB)!
        let a = Int((c.alphaComponent * 255).rounded())
        if a == 0 { continue }
        let key = String(format: "#%02x%02x%02x", Int((c.redComponent*255).rounded()), Int((c.greenComponent*255).rounded()), Int((c.blueComponent*255).rounded())) + (a == 255 ? "" : String(format: "\" opacity=\"%.4f", Double(a)/255))
        groups[key, default: ""] += "M\(x) \(y)h1v1h-1z"
    }
}
print("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 \(w) \(h)\">")
for key in groups.keys.sorted() { print("<path fill=\"\(key)\" d=\"\(groups[key]!)\"/>") }
print("</svg>")
