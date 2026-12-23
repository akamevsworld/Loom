import Foundation
import LoomCore
import XCTest
@testable import LoomUI

final class GlassWarmUpCacheTests: XCTestCase {
    func testFailureLeavesTheDeviceAvailableForAnotherAttempt() throws {
        let cache = LoomGlassWarmUpCache()
        XCTAssertFalse(cache.warm(7) { _, _ in false })
        let expected = Data(try XCTUnwrap(GlassProgramWarmup.program().encoded()))
        XCTAssertTrue(cache.warm(7) { side, program in
            XCTAssertEqual(side, GlassProgramWarmup.side)
            XCTAssertEqual(program, expected)
            return true
        })
        XCTAssertFalse(cache.warm(7) { _, _ in
            XCTFail("a successful warm-up must not be repeated")
            return true
        })
    }

    func testASecondDeviceCanWarmWhileTheFirstIsBusy() {
        let cache = LoomGlassWarmUpCache()
        XCTAssertTrue(cache.warm(7) { _, _ in
            XCTAssertFalse(cache.warm(7) { _, _ in true })
            XCTAssertTrue(cache.warm(8) { _, _ in true })
            return true
        })
        XCTAssertFalse(cache.warm(8) { _, _ in true })
    }
}
