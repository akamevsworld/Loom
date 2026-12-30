import CLoomBridge
import LoomBridge

public struct LoomSpellingCheck: Equatable, Sendable {
    public let checked: Range<Int>
    public let misspellings: [Range<Int>]
    public let typed: Range<Int>?
}

public struct LoomSpellingWord: Equatable, Sendable {
    public let range: Range<Int>
    public let text: String

    public static func finished(in letters: [UInt16]) -> (word: LoomSpellingWord, startsSentence: Bool)? {
        guard let found = (try? loom_spelling_finished(letters, letters.count).numbers())?.map(Int.init), found.count == 3 else { return nil }
        return (LoomSpellingWord(range: found[0] ..< found[1], text: String(decoding: letters[found[0] ..< found[1]], as: UTF16.self)), found[2] != 0)
    }
}

public final class LoomSpellingChecker {
    public typealias Work = (_ find: @escaping @Sendable () -> [UInt32], _ done: @escaping ([UInt32]) -> Void) -> Void

    public var onChange: (() -> Void)?
    public private(set) var revision = 0
    private let speller: LoomBridgeObject
    private let work: Work?

    private init(_ speller: LoomBridgeObject, _ work: Work?) { (self.speller, self.work) = (speller, work) }

    public convenience init?(_ id: UInt64, work: Work? = nil) {
        guard let speller = try? LoomBridgeObject(LoomBridgeAnswer(id: id, length: 0, state: LOOM_BRIDGE_DONE)) else { return nil }
        self.init(speller, work)
    }

    public convenience init?(affixes: String, words: String, work: Work? = nil) {
        let (affixes, words) = (Array(affixes.utf8), Array(words.utf8))
        guard let speller = try? LoomBridgeObject(loom_spelling_open(affixes, affixes.count, words, words.count)) else { return nil }
        self.init(speller, work)
    }

    public func misspellings(in text: String) -> [Range<Int>] {
        let letters = Array(text.utf16)
        return check(letters, in: letters.indices).misspellings
    }

    public func check(_ letters: [UInt16], in range: Range<Int>, typingAt caret: Int? = nil, mostLetters: Int = .max, longestTurn: UInt64 = .max) -> LoomSpellingCheck {
        let answer = speller.use { loom_spelling_check($0, letters, letters.count, range.lowerBound, range.upperBound, caret ?? .max, mostLetters, longestTurn) }
        guard let found = (try? answer.numbers())?.map(Int.init), found.count > 4 else { return LoomSpellingCheck(checked: range, misspellings: [], typed: nil) }
        let before = revision
        perform(found[0])
        guard revision == before else { return check(letters, in: range, typingAt: caret, mostLetters: mostLetters, longestTurn: longestTurn) }
        return LoomSpellingCheck(checked: found[1] ..< found[2], misspellings: stride(from: 5, to: found.count - 1, by: 2).map { found[$0] ..< found[$0 + 1] },
                                 typed: found[3] < Int(UInt32.max) ? found[3] ..< found[4] : nil)
    }

    public func suggestions(for word: String, limit: Int = 8, isWanted: @escaping @Sendable () -> Bool = { true }, done: @escaping ([String]) -> Void) {
        search(word, limit, false, isWanted) { done(Array($0.dropFirst())) }
    }

    public func correction(for word: LoomSpellingWord, startsSentence: Bool, isWanted: @escaping @Sendable () -> Bool = { true }, done: @escaping (String?) -> Void) {
        search(word.text, 8, startsSentence, isWanted) { done($0.first.flatMap { $0.isEmpty ? nil : $0 }) }
    }

    public func ignore(_ word: String) { accept(word, keeps: false) }

    public func learn(_ word: String) { accept(word, keeps: true) }

    private func search(_ word: String, _ limit: Int, _ startsSentence: Bool, _ isWanted: @escaping @Sendable () -> Bool, _ done: @escaping ([String]) -> Void) {
        let letters = Array(word.utf16)
        run({ [speller] in isWanted() ? (try? speller.use { loom_spelling_suggestions($0, letters, letters.count, max(0, limit), startsSentence) }.numbers()) ?? [] : [] }) {
            done(String(decoding: $0.map { UInt16(truncatingIfNeeded: $0) }, as: UTF16.self).split(separator: "\n", omittingEmptySubsequences: false).dropLast().map(String.init))
        }
    }

    private func accept(_ word: String, keeps: Bool) {
        let letters = Array(word.utf16)
        take((try? speller.use { loom_spelling_accept($0, letters, letters.count, keeps) }.numbers()) ?? [])
    }

    private func perform(_ jobs: Int) {
        for _ in 0 ..< jobs {
            run({ [speller, waits = work != nil] in (try? speller.use { loom_spelling_work($0, waits) }.numbers()) ?? [] }) { [weak self] in self?.take($0) }
        }
    }

    private func run(_ find: @escaping @Sendable () -> [UInt32], _ done: @escaping ([UInt32]) -> Void) {
        if let work { work(find, done) } else { done(find()) }
    }

    private func take(_ told: [UInt32]) {
        guard told.count == 2 else { return }
        if told[0] > revision {
            revision = Int(told[0])
            onChange?()
        }
        perform(Int(told[1]))
    }
}
