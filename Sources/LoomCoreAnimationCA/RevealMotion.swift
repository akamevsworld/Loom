import LoomCore
import Foundation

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
