import Dispatch

final class LoomGlassWarmUp {
    static let shared = LoomGlassWarmUp()

    private let devices = LoomGlassWarmUpCache()

    func start(_ gpui: LoomGlassGPUI, completion: ((Bool) -> Void)? = nil) {
        DispatchQueue.global(qos: .userInitiated).async {
            let encoded = gpui.warmUp(using: self.devices)
            completion?(encoded)
        }
    }
}
