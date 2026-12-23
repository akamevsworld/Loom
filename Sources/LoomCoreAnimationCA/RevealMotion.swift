import Foundation
import LoomCore

public enum LoomRevealMotion {
    public static let key = "reveal"
    public static let duration = LoomRevealTiming.duration
    public static let far = LoomRevealTiming.far
    public static let flashName = "loom.reveal.flash"

    static let springMass: CGFloat = 3
    static let springStiffness: CGFloat = 1000
    static let springDamping: CGFloat = 500
    static let flashOpacity = 0.5
}

public struct LoomVectorLayerKey: Hashable {
    public let digest: UInt64
    public let width: Int
    public let height: Int
    public let current: UInt32
    public let tint: UInt32

    public init(digest: UInt64, width: Int, height: Int, current: UInt32, tint: UInt32) {
        self.digest = digest
        self.width = width
        self.height = height
        self.current = current
        self.tint = tint
    }
}
