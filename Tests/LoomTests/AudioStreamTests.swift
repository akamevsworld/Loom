import XCTest
@testable import LoomAudio
import LoomAudioPayload

final class AudioStreamTests: XCTestCase {
    private final class Output: LoomAudioOutput {
        let capacity: Int
        let slots: Int
        var played: Int64?
        var bufferBytes: Int { 0 }
        var buffers: [[[Float]]] = []
        var submitted: [(slot: Int, ticket: Int?)] = []
        private var channels = 0

        init(capacity: Int, slots: Int = 1) {
            self.capacity = capacity
            self.slots = slots
        }

        func stop() { played = nil }

        func prepare(for clip: LoomAudioClip) -> Int {
            channels = clip.channels
            return slots
        }

        func fill(_ slot: Int, from stream: LoomAudioStream<Output>) -> (frames: Int, ended: Bool) {
            var buffer = [[Float]](repeating: [], count: channels)
            let frames = stream.read(max: capacity) { samples, count, channel, offset in
                XCTAssertEqual(buffer[channel].count, offset)
                buffer[channel].append(contentsOf: samples.prefix(count))
            }
            if frames > 0 { buffers.append(buffer) }
            return (frames, frames < capacity)
        }

        func schedule(_ slot: Int, stream: LoomAudioStream<Output>, ticket: Int?) {
            submitted.append((slot, ticket))
        }
    }

    func testLoopWrapsBothChannelsAtTheSourceRate() throws {
        let payload = LoomAudioPayload(sampleRate: 24000, channels: 2, frames: 3, samples: [0.25, 0.5, 1, -0.25, -0.5, -1])
        let clip = try LoomAudioClip(name: "loop", data: payload.encoded(), limits: .plugin)
        XCTAssertEqual(clip.frames, 6)
        XCTAssertEqual(clip.ownedByteCost, 0)

        let output = Output(capacity: 7)
        let stream = LoomAudioStream(output: output, offline: true)
        stream.start(clip, loop: true, from: 2.0 / 24000)
        XCTAssertEqual(output.buffers.first, [[1, 0.25, 0.5, 1, 0.25, 0.5, 1], [-1, -0.25, -0.5, -1, -0.25, -0.5, -1]])
        output.played = 7
        stream.service()
        XCTAssertEqual(output.buffers.last, [[0.25, 0.5, 1, 0.25, 0.5, 1, 0.25], [-0.25, -0.5, -1, -0.25, -0.5, -1, -0.25]])
        XCTAssertEqual(stream.bufferBytes, 4096 * MemoryLayout<Float>.stride)
    }

    func testOfflineRefillWaitsForPlaybackAndSubmitsThePartialTailOnce() {
        let output = Output(capacity: 2, slots: 2)
        let stream = LoomAudioStream(output: output, offline: true)
        let clip = LoomAudioClip.mono(name: "short", samples: [1, 2, 3, 4, 5])
        stream.start(clip, loop: false)
        XCTAssertEqual(output.submitted.map(\.slot), [0, 1])
        output.played = 1
        stream.service()
        XCTAssertEqual(output.buffers.count, 2)
        output.played = 2
        stream.service()
        output.played = 5
        stream.service()
        XCTAssertEqual(output.submitted.map(\.slot), [0, 1, 0])
        XCTAssertEqual(output.buffers, [[[1, 2]], [[3, 4]], [[5]]])
        stream.start(clip, loop: false, from: clip.duration)
        XCTAssertEqual(output.submitted.count, 3)
    }

    func testReplacedAndStoppedStreamsIgnoreLateCompletions() throws {
        let output = Output(capacity: 1)
        let stream = LoomAudioStream(output: output, offline: false)
        stream.start(.mono(name: "first", samples: [1, 2]), loop: true)
        let previous = try XCTUnwrap(output.submitted.first?.ticket)
        stream.start(.mono(name: "second", samples: [3, 4]), loop: true)
        let current = try XCTUnwrap(output.submitted.last?.ticket)
        stream.consumed(0, previous)
        stream.consumed(0, current)
        stream.stop()
        stream.consumed(0, current)
        XCTAssertEqual(output.buffers, [[[1]], [[3]], [[4]]])
    }
}
