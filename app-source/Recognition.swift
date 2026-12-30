import AVFoundation
import Foundation

enum SpeechLanguage: String {
    case persian = "fa"
    case english = "en"

    var model: String {
        switch self {
        case .persian: return "fa"
        case .english: return "en-ru-uk"
        }
    }

    var title: String {
        self == .persian ? "فارسی" : "English"
    }
}

enum LanguageMode: String {
    case auto = "auto"
    case persian = "fa"
    case english = "en"

    var language: SpeechLanguage? {
        switch self {
        case .auto: return nil
        case .persian: return .persian
        case .english: return .english
        }
    }

    var title: String {
        switch self {
        case .auto: return "تشخیص خودکار"
        case .persian: return "فارسی"
        case .english: return "English"
        }
    }
}

struct RecognitionError: LocalizedError {
    let details: String
    init(_ details: String) { self.details = details }
    var errorDescription: String? { details }
}

struct Transcript {
    struct Word: Decodable {
        let text: String
        let join: Bool?
    }

    struct Event: Decodable {
        let type: String
        let words: [Word]?
        let open: [Word]?
        let tail: [Word]?
    }

    private var committed = [Word]()
    private var partial = [Word]()
    private var beforeFinalFormatting: String?

    mutating func receive(_ json: UnsafePointer<CChar>?) {
        guard let json,
              let events = try? JSONDecoder().decode([Event].self, from: Data(String(cString: json).utf8))
        else { return }
        for event in events {
            switch event.type {
            case "commit":
                committed += event.words ?? []
                partial = []
            case "replace":
                beforeFinalFormatting = render(committed + partial)
                committed = event.words ?? []
                partial = []
            case "partial":
                partial = (event.open ?? []) + (event.tail ?? [])
            default: break
            }
        }
    }

    private func render(_ words: [Word]) -> String {
        var result = ""
        for word in words where !word.text.isEmpty {
            if !result.isEmpty && result.last?.isWhitespace == false &&
                word.text.first?.isWhitespace == false && word.join != true {
                result += " "
            }
            result += word.text
        }
        return result
    }

    var liveText: String { render(committed + partial) }
    var committedText: String { render(committed) }
    var unformattedFinalText: String { beforeFinalFormatting ?? liveText }
}

final class ModelStore {
    private let resources: URL
    private var models = [SpeechLanguage: OpaquePointer]()

    init(resources: URL) { self.resources = resources }

    deinit {
        for model in models.values { tinyasr_free(model) }
    }

    func model(for language: SpeechLanguage) throws -> OpaquePointer {
        if let model = models[language] { return model }
        let modelURL = resources.appendingPathComponent(language.model + ".tzf")
        let vadURL = resources.appendingPathComponent("silero_vad.onnx")
        var error = [CChar](repeating: 0, count: 512)
        guard let model = tinyasr_load_file(modelURL.path, vadURL.path, &error, error.count) else {
            throw RecognitionError(String(cString: error))
        }
        tinyasr_set_threads(model, UInt32(min(4, ProcessInfo.processInfo.activeProcessorCount)))
        models[language] = model
        return model
    }
}

final class NativeRecognition {
    private let session: OpaquePointer
    private var transcript = Transcript()

    init(model: OpaquePointer, language: SpeechLanguage) throws {
        var error = [CChar](repeating: 0, count: 512)
        guard let session = tinyasr_session_new(model, language.rawValue, {
            ProcessInfo.processInfo.systemUptime
        }, 4, 0, &error, error.count) else {
            throw RecognitionError(String(cString: error))
        }
        self.session = session
    }

    deinit { tinyasr_session_free(session) }

    func push(_ samples: [Float]) -> Transcript {
        samples.withUnsafeBufferPointer {
            transcript.receive(tinyasr_session_push(session, $0.baseAddress, $0.count))
        }
        return transcript
    }

    func finish() -> Transcript {
        transcript.receive(tinyasr_session_finish(session))
        return transcript
    }
}

final class PCMConverter {
    private let converter: AVAudioConverter

    init(input: AVAudioFormat) throws {
        guard input.sampleRate > 0, input.channelCount > 0,
              let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16_000,
                                         channels: 1, interleaved: false),
              let converter = AVAudioConverter(from: input, to: format) else {
            throw RecognitionError("The microphone audio format is unavailable.")
        }
        self.converter = converter
    }

    func samples(from buffer: AVAudioPCMBuffer) -> [Float] {
        let ratio = converter.outputFormat.sampleRate / converter.inputFormat.sampleRate
        let capacity = AVAudioFrameCount(ceil(Double(buffer.frameLength) * ratio) + 32)
        guard let output = AVAudioPCMBuffer(pcmFormat: converter.outputFormat, frameCapacity: capacity) else { return [] }
        var sent = false
        var error: NSError?
        let status = converter.convert(to: output, error: &error) { _, flag in
            if sent {
                flag.pointee = .noDataNow
                return nil
            }
            sent = true
            flag.pointee = .haveData
            return buffer
        }
        guard status != .error, let samples = output.floatChannelData?[0] else { return [] }
        return Array(UnsafeBufferPointer(start: samples, count: Int(output.frameLength)))
    }
}

final class Microphone {
    private var engine: AVAudioEngine?
    private var hasTap = false

    // Creates a fresh AVAudioEngine for every take. Reusing one engine across
    // microphone/route changes can leave it in a state where installing a tap
    // raises an Objective-C exception (the crash that aborted AVA). Installing
    // the tap through the ObjC bridge converts any such exception into an
    // NSError, and a second attempt with a fresh engine gives a settling
    // Bluetooth/default input a moment to become available.
    func start(onSamples: @escaping ([Float]) -> Void) throws {
        stop()
        var lastError: Error = RecognitionError("The microphone audio format is unavailable.")
        for attempt in 0..<2 {
            let engine = AVAudioEngine()
            let input = engine.inputNode
            let clientFormat = input.outputFormat(forBus: 0)
            let hardwareFormat = input.inputFormat(forBus: 0)
            var formats = [AVAudioFormat]()
            for candidate in [clientFormat, hardwareFormat] {
                guard candidate.sampleRate > 0, candidate.channelCount > 0,
                      !formats.contains(candidate) else { continue }
                formats.append(candidate)
            }
            if formats.isEmpty {
                lastError = RecognitionError("The microphone audio format is unavailable.")
            }
            for format in formats {
                let converter: PCMConverter
                do {
                    converter = try PCMConverter(input: format)
                } catch {
                    lastError = error
                    continue
                }
                var tapError: NSError?
                let block: AVAudioNodeTapBlock = { buffer, _ in
                    let samples = converter.samples(from: buffer)
                    if !samples.isEmpty { onSamples(samples) }
                }
                guard ava_install_tap(input, format, block, &tapError) else {
                    lastError = RecognitionError(tapError?.localizedDescription
                                                 ?? "The microphone audio format is unavailable.")
                    continue
                }
                self.engine = engine
                hasTap = true
                do {
                    try engine.start()
                    return
                } catch {
                    lastError = error
                    stop()
                }
                break
            }
            if attempt == 0 { Thread.sleep(forTimeInterval: 0.12) }
        }
        stop()
        throw lastError
    }

    func stop() {
        if let engine {
            if hasTap {
                ava_remove_tap(engine.inputNode)
                hasTap = false
            }
            engine.stop()
            self.engine = nil
        }
        hasTap = false
    }

    deinit { stop() }
}

// Wraps tinylid, the spoken-language classifier shipped in the same library.
// It looks at the speech found by Silero VAD and returns the likely language
// among Persian and English with how sure it is.
final class LanguageDetector {
    struct Result {
        let language: SpeechLanguage
        let winner: Float
        let ratio: Float
    }

    private let model: OpaquePointer
    private let persianIndex: Int
    private let englishIndex: Int
    private let languageCount: Int

    init?(resources: URL) {
        let lidURL = resources.appendingPathComponent("tinylid.bin")
        let vadURL = resources.appendingPathComponent("silero_vad.onnx")
        guard let lidData = try? Data(contentsOf: lidURL),
              let vadData = try? Data(contentsOf: vadURL) else { return nil }
        let model: OpaquePointer? = lidData.withUnsafeBytes { raw in
            tinylid_load(raw.bindMemory(to: UInt8.self).baseAddress, raw.count)
        }
        guard let model else { return nil }
        let vadStatus = vadData.withUnsafeBytes { raw in
            tinylid_set_vad(model, raw.bindMemory(to: UInt8.self).baseAddress, raw.count)
        }
        guard vadStatus == 0 else {
            tinylid_free(model)
            return nil
        }
        tinylid_set_threads(model, UInt32(min(4, ProcessInfo.processInfo.activeProcessorCount)))
        let count = Int(tinylid_num_languages(model))
        var persian = -1
        var english = -1
        for index in 0..<count {
            guard let code = tinylid_language(model, UInt32(index)) else { continue }
            let name = String(cString: code)
            if name == "fa" { persian = index }
            if name == "en" { english = index }
        }
        guard persian >= 0, english >= 0 else {
            tinylid_free(model)
            return nil
        }
        self.model = model
        self.persianIndex = persian
        self.englishIndex = english
        self.languageCount = count
    }

    deinit { tinylid_free(model) }

    func detect(_ samples: [Float]) -> Result? {
        guard !samples.isEmpty else { return nil }
        // tinylid only hears the first 30 seconds.
        let input = samples.count > 480_000 ? Array(samples.prefix(480_000)) : samples
        var speech = [Float](repeating: 0, count: input.count)
        let speechCount = input.withUnsafeBufferPointer { source in
            speech.withUnsafeMutableBufferPointer { target in
                tinylid_speech(model, source.baseAddress, source.count, target.baseAddress)
            }
        }
        guard speechCount > 0 else { return nil }
        var probabilities = [Float](repeating: 0, count: languageCount)
        let status = speech.withUnsafeBufferPointer { source in
            tinylid_predict(model, source.baseAddress, Int(speechCount), 16_000, 0, &probabilities)
        }
        guard status == 0 else { return nil }
        let persian = max(0, probabilities[persianIndex])
        let english = max(0, probabilities[englishIndex])
        let winner = max(persian, english)
        let loser = min(persian, english)
        guard winner > 0 else { return nil }
        return Result(language: persian >= english ? .persian : .english,
                      winner: winner, ratio: winner / max(loser, 0.000001))
    }
}

final class RecognitionWorker {
    private let queue = DispatchQueue(label: "local.tinyasr.recognition", qos: .userInitiated)
    private let models: ModelStore
    private let resources: URL
    private var detector: LanguageDetector?
    private var detectorChecked = false
    private var session: NativeRecognition?
    private var currentID: UUID?
    private var pending = [Float]()
    private var mode: LanguageMode = .auto
    private var buffered = [Float]()
    private var nextDetection = 0
    private var onLanguage: ((SpeechLanguage) -> Void)?
    private var onFailure: ((Error) -> Void)?

    init(resources: URL) {
        self.resources = resources
        models = ModelStore(resources: resources)
    }

    private func languageDetector() -> LanguageDetector? {
        if !detectorChecked {
            detectorChecked = true
            detector = LanguageDetector(resources: resources)
        }
        return detector
    }

    func prewarm(_ mode: LanguageMode, failed: @escaping (Error) -> Void) {
        queue.async {
            do {
                switch mode {
                case .auto:
                    _ = try self.models.model(for: .persian)
                    _ = try self.models.model(for: .english)
                    _ = self.languageDetector()
                case .persian:
                    _ = try self.models.model(for: .persian)
                case .english:
                    _ = try self.models.model(for: .english)
                }
            } catch {
                DispatchQueue.main.async { failed(error) }
            }
        }
    }

    func begin(_ id: UUID, mode: LanguageMode, failed: @escaping (Error) -> Void,
               languageDetected: @escaping (SpeechLanguage) -> Void) {
        queue.async {
            self.pending.removeAll(keepingCapacity: true)
            self.buffered.removeAll(keepingCapacity: true)
            self.session = nil
            self.currentID = id
            self.mode = mode
            self.nextDetection = 0
            self.onLanguage = languageDetected
            self.onFailure = failed
            guard let language = mode.language else { return } // Auto waits for audio.
            do {
                let model = try self.models.model(for: language)
                self.session = try NativeRecognition(model: model, language: language)
            } catch {
                DispatchQueue.main.async { failed(error) }
            }
        }
    }

    func push(_ samples: [Float], id: UUID, update: @escaping (Transcript) -> Void) {
        queue.async {
            guard self.currentID == id else { return }
            if let session = self.session {
                self.pending += samples
                guard self.pending.count >= 2560 else { return }
                let transcript = session.push(self.pending)
                self.pending.removeAll(keepingCapacity: true)
                DispatchQueue.main.async { update(transcript) }
            } else if self.mode == .auto {
                self.buffered += samples
                self.tryDetectLanguage(update: update)
            }
        }
    }

    private func tryDetectLanguage(update: @escaping (Transcript) -> Void) {
        guard buffered.count >= 8000, buffered.count >= nextDetection else { return }
        nextDetection = buffered.count + 4000
        guard let detector = languageDetector() else {
            adopt(.persian, liveUpdate: update)
            return
        }
        // Wait for a clear winner before starting recognition, so a first word
        // that sounds ambiguous does not lock the whole sentence to a language.
        guard let result = detector.detect(buffered), result.winner >= 0.06, result.ratio >= 2.5 else { return }
        adopt(result.language, liveUpdate: update)
    }

    private func adopt(_ language: SpeechLanguage, liveUpdate: ((Transcript) -> Void)?) {
        do {
            let model = try models.model(for: language)
            let session = try NativeRecognition(model: model, language: language)
            self.session = session
            let audio = buffered
            buffered.removeAll(keepingCapacity: true)
            if let onLanguage {
                self.onLanguage = nil
                DispatchQueue.main.async { onLanguage(language) }
            }
            let transcript = session.push(audio)
            if let liveUpdate {
                DispatchQueue.main.async { liveUpdate(transcript) }
            }
        } catch {
            buffered.removeAll(keepingCapacity: true)
            if let onFailure {
                DispatchQueue.main.async { onFailure(error) }
            }
        }
    }

    func end(_ id: UUID, discard: Bool, update: @escaping (Transcript?) -> Void) {
        queue.async {
            guard self.currentID == id else {
                DispatchQueue.main.async { update(nil) }
                return
            }
            if !discard, self.session == nil, self.mode == .auto {
                // Time is up: pick the most likely language even with little evidence.
                let detected = self.languageDetector()?.detect(self.buffered)?.language ?? .persian
                self.adopt(detected, liveUpdate: nil)
            }
            var transcript: Transcript?
            if !discard, let session = self.session {
                if !self.pending.isEmpty { _ = session.push(self.pending) }
                transcript = session.finish()
            }
            self.session = nil
            self.currentID = nil
            self.pending.removeAll(keepingCapacity: true)
            self.buffered.removeAll(keepingCapacity: true)
            self.onLanguage = nil
            self.onFailure = nil
            DispatchQueue.main.async { update(transcript) }
        }
    }
}
