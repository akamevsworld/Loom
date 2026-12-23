import Foundation
import LoomCore

extension GlassProgramContent {
    init?(bgra: Data, width: Int, height: Int, bytesPerRow: Int, rect: [Double]) {
        guard width > 0, height > 0, width <= bytesPerRow / 4 else { return nil }
        let row = width * 4
        guard bgra.count >= row, height - 1 <= (bgra.count - row) / bytesPerRow else { return nil }
        var bytes: [UInt8]
        if row == bytesPerRow {
            bytes = Array(bgra.prefix(row * height))
        } else {
            bytes = []
            bytes.reserveCapacity(row * height)
            for y in 0..<height {
                let start = bgra.startIndex + y * bytesPerRow
                bytes.append(contentsOf: bgra[start..<(start + row)])
            }
        }
        for i in stride(from: 0, to: bytes.count, by: 4) { bytes.swapAt(i, i + 2) }
        self.init(rgba: bytes, width: width, height: height, rect: rect)
    }
}
