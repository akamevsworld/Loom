import Foundation

enum LoomAudioPlayback {
    static let sampleRate = 48000.0
    static let chunkFrames: UInt32 = 4096
    static let slots = 3
    static let queue = DispatchQueue(label: "loom.audio.stream", qos: .userInteractive)
}

protocol LoomAudioOutput {
    var played: Int64? { get }
    var bufferBytes: Int { get }
    mutating func prepare(for clip: LoomAudioClip) -> Int
    func stop()
    func fill(_ slot: Int, from stream: LoomAudioStream<Self>) -> (frames: Int, ended: Bool)
    func schedule(_ slot: Int, stream: LoomAudioStream<Self>, ticket: Int?)
}

final class LoomAudioStream<Output: LoomAudioOutput> {
    private var output: Output
    private let offline: Bool
    private var slotEnds: [Int64] = []
    private var scheduledEnd: Int64 = 0
    private var generation = 0
    private var clip: LoomAudioClip?
    private var loop = false
    private var cursor = 0
    private var ended = true
    private var scratch: [Float] = []

    init(output: Output, offline: Bool) {
        self.output = output
        self.offline = offline
    }

    var bufferBytes: Int { output.bufferBytes + scratch.count * 4 }

    private func serial(_ work: () -> Void) {
        if offline { work() } else { LoomAudioPlayback.queue.sync(execute: work) }
    }

    func start(_ clip: LoomAudioClip, loop: Bool, from offset: Double = 0) {
        serial { generation += 1 }
        output.stop()
        serial {
            let slots = output.prepare(for: clip)
            if slotEnds.count != slots { slotEnds = [Int64](repeating: -1, count: slots) }
            if slots > 0, scratch.isEmpty { scratch = [Float](repeating: 0, count: Int(LoomAudioPlayback.chunkFrames)) }
            self.clip = clip
            self.loop = loop
            cursor = min(clip.sourceFrames, max(0, Int(offset * Double(clip.sourceRate))))
            ended = false
            scheduledEnd = 0
            for slot in slotEnds.indices {
                slotEnds[slot] = -1
                schedule(slot)
            }
        }
    }

    func stop() {
        serial {
            generation += 1
            clip = nil
            ended = true
        }
        output.stop()
    }

    func service() {
        guard offline, !ended, let played = output.played else { return }
        for slot in slotEnds.indices where slotEnds[slot] >= 0 && slotEnds[slot] <= played {
            slotEnds[slot] = -1
            scheduledEnd = max(scheduledEnd, played)
            schedule(slot)
            if ended { break }
        }
    }

    func consumed(_ slot: Int, _ ticket: Int) {
        guard ticket == generation, !ended else { return }
        schedule(slot)
    }

    private func schedule(_ slot: Int) {
        guard slotEnds.indices.contains(slot), !ended else { return }
        let result = output.fill(slot, from: self)
        ended = result.ended || result.frames <= 0
        guard result.frames > 0 else { return }
        if offline {
            scheduledEnd += Int64(result.frames)
            slotEnds[slot] = scheduledEnd
        }
        output.schedule(slot, stream: self, ticket: offline ? nil : generation)
    }

    @inline(__always) func read(max wanted: Int, store: ([Float], Int, Int, Int) -> Void) -> Int {
        guard let clip, clip.sourceFrames > 0 else { return 0 }
        let capacity = min(scratch.count, Swift.max(0, wanted))
        var filled = 0
        var position = cursor
        while filled < capacity {
            if position >= clip.sourceFrames {
                guard loop else { break }
                position = 0
            }
            let n = min(capacity - filled, clip.sourceFrames - position)
            for channel in 0..<clip.channels {
                clip.read(channel: channel, from: position, count: n, into: &scratch, at: 0)
                store(scratch, n, channel, filled)
            }
            filled += n
            position += n
        }
        cursor = position
        return filled
    }
}
