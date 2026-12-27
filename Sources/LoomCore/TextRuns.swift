import CLoomBridge
import Foundation
import LoomBridge

public struct LoomTextEdits {
    public var text: String { String(utf16Units: units[...]) }
    public let ranges: [NSRange?]
    fileprivate let units: [UInt16]

    public init?(_ text: String, marks: [(range: NSRange, replacement: String?)]) {
        guard text.utf8.count <= VM.stringLimit, marks.count <= VM.collectionLimit else { return nil }
        var replacements: [UInt8] = []
        let input = marks.map { mark -> LoomTextEditMark in
            guard let replacement = mark.replacement else {
                return LoomTextEditMark(offset: Int64(mark.range.location), length: Int64(mark.range.length), replacement_start: 1, replacement_end: 0)
            }
            let start = replacements.count
            replacements.append(contentsOf: replacement.utf8)
            return LoomTextEditMark(offset: Int64(mark.range.location), length: Int64(mark.range.length), replacement_start: start, replacement_end: replacements.count)
        }
        var text = text
        let answer = text.withUTF8 {
            loom_text_edits($0.baseAddress, $0.count, input, input.count, replacements, replacements.count)
        }
        guard let result = try? answer.numbers(), let count = result.first,
              result.count == 1 + Int(count) + 2 * marks.count else { return nil }
        units = result[1..<(1 + Int(count))].map(UInt16.init)
        ranges = stride(from: 1 + Int(count), to: result.count, by: 2).map { i in
            let start = result[i], end = result[i + 1]
            return start == UInt32.max ? nil : NSRange(location: Int(start), length: Int(end - start))
        }
    }
}

extension VM {
    private static let markRangeKeys: Set<String> = ["offset", "length", "text", "replacement"]

    static func textRuns(_ text: String, marks: [Value], base: LoomRecord?) -> Value {
        var fields: [LoomRecord] = []
        var edits: [(range: NSRange, replacement: String?)] = []
        for mark in marks.prefix(collectionLimit) {
            guard case let .record(record) = mark, let offset = record["offset"]?.asInt, let count = record["length"]?.asInt else { continue }
            fields.append(record)
            edits.append((NSRange(location: offset, length: count), record["replacement"]?.asString))
        }
        guard let resolved = LoomTextEdits(text, marks: edits) else { return .null }
        let units = resolved.units
        guard !units.isEmpty else { return .list([]) }
        var ranges: [(start: Int, end: Int, fields: LoomRecord)] = []
        var cuts: Set<Int> = [0, units.count]
        for (range, record) in zip(resolved.ranges, fields) {
            guard let range else { continue }
            ranges.append((range.location, NSMaxRange(range), record))
            cuts.insert(range.location)
            cuts.insert(NSMaxRange(range))
        }
        var points = cuts.sorted()
        let mergedTail = points.count > LoomSpans.maxSpans + 1
        if mergedTail { points.removeSubrange(LoomSpans.maxSpans..<(points.count - 1)) }
        var spans: [Value] = []
        spans.reserveCapacity(points.count - 1)
        var initial = base?.dictionary ?? [:]
        if base != nil { for key in markRangeKeys { initial[key] = nil } }
        for (from, to) in zip(points, points.dropFirst()) {
            var span = initial
            for range in ranges where range.start <= from && to <= range.end {
                for (key, value) in range.fields where !markRangeKeys.contains(key) { span[key] = value }
            }
            if mergedTail, to == units.count, ranges.contains(where: { $0.end > from && $0.fields["spoiler"]?.isTruthy == true }) {
                span["spoiler"] = .bool(true)
            }
            span["text"] = .string(String(utf16Units: units[from..<to]))
            spans.append(.record(span))
        }
        return .list(spans)
    }
}
