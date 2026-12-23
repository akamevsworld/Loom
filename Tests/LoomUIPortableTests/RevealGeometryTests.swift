import XCTest
import LoomCore
@testable import LoomUI

final class RevealGeometryTests: XCTestCase {
    func testCenteredOffsetReturnsNilWhenContentFitsViewport() {
        let geometry = LoomRevealGeometry(viewport: 400, insetTop: 20, insetBottom: 20, contentHeight: 350, scale: 2)
        XCTAssertNil(geometry.centeredOffset(rowY: 100, rowHeight: 40))
    }

    func testCenteredOffsetClampsAndCentersRows() {
        let geometry = LoomRevealGeometry(viewport: 200, insetTop: 10, insetBottom: 10, contentHeight: 1000, scale: 2)
        XCTAssertEqual(geometry.centeredOffset(rowY: 20, rowHeight: 30), 10)
        XCTAssertEqual(geometry.centeredOffset(rowY: 500, rowHeight: 40), 425)
        XCTAssertEqual(geometry.centeredOffset(rowY: 950, rowHeight: 30), 800)
        XCTAssertEqual(geometry.centeredOffset(rowY: 300, rowHeight: 300), 300)
    }

    func testNearRevealFlashesImmediatelyAndFitsTheSpringToTheScroll() {
        let timing = LoomRevealTiming(near: true)
        XCTAssertEqual(timing, .spring)
        XCTAssertEqual(timing.flashDelay, 0)
        XCTAssertEqual(LoomRevealTiming.springDuration, 0.5)
        XCTAssertEqual(LoomRevealTiming.springDuration / Double(timing.speed), 0.35, accuracy: 0.000001)
    }

    func testFarRevealDelaysTheFlashUntilTheGlideEnds() {
        let timing = LoomRevealTiming(near: false)
        XCTAssertEqual(timing, .glide)
        XCTAssertEqual(timing.flashDelay, 0.35)
        XCTAssertEqual(timing.speed, 1)
    }

    func testFarRevealCurveOvershootsAndClampsEndpoints() {
        let curve = LoomTimingCurve(LoomRevealTiming.far)
        XCTAssertEqual(curve.value(at: -0.2), 0)
        XCTAssertEqual(curve.value(at: 0), 0)
        XCTAssertGreaterThan(curve.value(at: 0.5), 0.7)
        XCTAssertGreaterThan(curve.value(at: 0.98), 1)
        XCTAssertEqual(curve.value(at: 1), 1)
        XCTAssertEqual(curve.value(at: 1.5), 1)
    }
}
