import Foundation
import LoomCore

final class LoomGlassWarmUpCache {
    private let lock = NSLock()
    private var claimed = Set<UInt64>()

    func warm(_ deviceID: UInt64, encode: (Int, Data) -> Bool) -> Bool {
        guard lock.withLock({ claimed.insert(deviceID).inserted }) else { return false }
        guard let bytes = GlassProgramWarmup.program().encoded(), encode(GlassProgramWarmup.side, Data(bytes)) else {
            lock.withLock { _ = claimed.remove(deviceID) }
            return false
        }
        return true
    }
}
