import CLoomBridge
import LoomBridge

public struct LoomFieldTextRuns: Equatable, Sendable {
    public struct Run: Equatable, Sendable {
        public let line: Int
        public let joinsPrevious: Bool
        public fileprivate(set) var isBackwards: Bool
        public fileprivate(set) var bytes: Range<Int>
        public fileprivate(set) var characters: [UInt8] = []
        public fileprivate(set) var words: [UInt8] = []
        public fileprivate(set) var endsWithBreak = false
        fileprivate let offset: Int
        fileprivate var units: [UInt8] = []

        fileprivate func offset(before character: Int) -> Int { units.prefix(max(0, character)).reduce(offset) { $0 + Int($1) } }

        fileprivate func holds(_ caret: Int) -> Bool {
            let end = offset(before: units.count)
            return offset <= caret && (caret < end || caret == end && !endsWithBreak)
        }
    }

    public struct Position: Equatable, Sendable {
        public let run: Int
        public let character: Int

        public init(run: Int, character: Int) {
            self.run = run
            self.character = character
        }
    }

    public static let longestRun = Int(UInt8.max)

    public let runs: [Run]

    public init(_ text: String, lineStarts: [Int], isBackwards: (_ line: Int, _ bytes: Range<Int>) -> Bool = { _, _ in false }) {
        let starts = lineStarts.map(Int64.init)
        var text = text
        let answer = withoutActuallyEscaping(isBackwards) { direction in
            var direction = direction
            return withUnsafeMutablePointer(to: &direction) { context in
                text.withUTF8 {
                    loom_field_text_runs($0.baseAddress, $0.count, starts, starts.count, context) {
                        context, line, start, end in
                        context.assumingMemoryBound(to: Direction.self).pointee(line, start..<end)
                    }
                }
            }
        }
        runs = (try? answer.bytes()).flatMap(Self.decode) ?? [
            Run(line: 0, joinsPrevious: false, isBackwards: false, bytes: 0..<0, offset: 0)
        ]
    }

    private typealias Direction = (Int, Range<Int>) -> Bool

    private static func decode(_ data: [UInt8]) -> [Run]? {
        var runs: [Run] = []
        var cursor = 0
        while cursor < data.count {
            guard data.count - cursor >= 28 else { return nil }
            let header = data.withUnsafeBytes { bytes in
                (0..<7).map { Int(UInt32(littleEndian: bytes.loadUnaligned(fromByteOffset: cursor + 4 * $0, as: UInt32.self))) }
            }
            cursor += 28
            let characters = header[5], words = header[6]
            guard header[2] >= header[1], characters <= longestRun, words <= characters,
                  2 * characters + words <= data.count - cursor else { return nil }
            let charactersEnd = cursor + characters
            let unitsEnd = charactersEnd + characters
            let wordsEnd = unitsEnd + words
            let flags = header[4]
            runs.append(Run(
                line: header[0], joinsPrevious: flags & 1 != 0, isBackwards: flags & 2 != 0,
                bytes: header[1]..<header[2], characters: Array(data[cursor..<charactersEnd]),
                words: Array(data[unitsEnd..<wordsEnd]), endsWithBreak: flags & 4 != 0,
                offset: header[3], units: Array(data[charactersEnd..<unitsEnd])
            ))
            cursor = wordsEnd
        }
        return runs.isEmpty ? nil : runs
    }

    public func position(of offset: Int, line: Int? = nil) -> Position {
        let index = runs.lastIndex { $0.line == line && $0.holds(offset) } ?? runs.lastIndex { $0.offset <= offset } ?? 0
        var end = runs[index].offset
        let character = runs[index].units.prefix { unit in
            end += Int(unit)
            return end <= offset
        }.count
        return Position(run: index, character: character)
    }

    public func offsets(in run: Int) -> [Int] {
        guard runs.indices.contains(run) else { return [] }
        return runs[run].units.reduce(into: [runs[run].offset]) { $0.append($0[$0.count - 1] + Int($1)) }
    }

    public func offset(of position: Position) -> (offset: Int, line: Int)? {
        guard runs.indices.contains(position.run) else { return nil }
        let run = runs[position.run]
        return (run.offset(before: position.character), run.line)
    }
}
