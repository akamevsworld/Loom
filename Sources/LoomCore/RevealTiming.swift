package enum LoomRevealTiming {
    package static let duration = 0.35
    package static let springDuration = 0.5
    package static let far = LoomTiming.bezier(0.5, 1.0 + 0.4 / 3.0, 1, 1)

    case spring
    case glide

    package init(near: Bool) { self = near ? .spring : .glide }

    package var flashDelay: Double { self == .spring ? 0 : Self.duration }
    package var speed: Float { self == .spring ? Float(Self.springDuration / Self.duration) : 1 }
}
