import Foundation
import LoomCore
import XCTest
@testable import LoomUI

final class GlassProgramPixelsTests: XCTestCase {
    func testPaddedReadbackKeepsEachRowAndItsAlpha() throws {
        let rect: [Double] = [2, 4, 3, 2]
        var data = Data([99, 97, 95])
        data.append(contentsOf: [3, 2, 1, 4, 7, 6, 5, 8, 11, 10, 9, 12])
        data.append(Data(repeating: 255, count: 52))
        data.append(contentsOf: [15, 14, 13, 16, 19, 18, 17, 20, 23, 22, 21, 24])
        let content = try XCTUnwrap(GlassProgramContent(bgra: data.dropFirst(3), width: 3, height: 2, bytesPerRow: 64, rect: rect))
        XCTAssertEqual(content.rgba, Array(1...24))
        XCTAssertEqual(content.width, 3)
        XCTAssertEqual(content.height, 2)
        XCTAssertEqual(content.rect, rect)
    }

    func testPackedRowsIgnoreTrailingBytes() throws {
        let data = Data([33, 22, 11, 44, 7, 6, 5, 8, 255])
        let content = try XCTUnwrap(GlassProgramContent(bgra: data, width: 1, height: 2, bytesPerRow: 4, rect: [0, 0, 1, 2]))
        XCTAssertEqual(content.rgba, [11, 22, 33, 44, 5, 6, 7, 8])
    }

    func testInvalidReadbackReturnsNoContent() {
        let data = Data(repeating: 0, count: 67)
        for (width, height, stride) in [(1, 2, 64), (2, 2, 7), (0, 1, 4), (1, -1, 4), (1, Int.max, 4), (Int.max, 1, Int.max)] {
            XCTAssertNil(GlassProgramContent(bgra: data, width: width, height: height, bytesPerRow: stride, rect: [0, 0, 1, 2]))
        }
    }
}
