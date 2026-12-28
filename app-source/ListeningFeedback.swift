import AppKit

func microphoneLevel(_ samples: [Float]) -> CGFloat {
    guard !samples.isEmpty else { return 0 }
    let energy = samples.reduce(Float.zero) { $0 + $1 * $1 }
    let db = 20 * log10(max(0.00001, sqrt(energy / Float(samples.count))))
    return CGFloat(min(1, max(0, (db + 54) / 42)))
}

private final class ListeningPanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}

final class VoiceWave: NSView {
    private static let barCount = 17
    private var levels = [CGFloat](repeating: 0, count: VoiceWave.barCount)
    private var phase: CGFloat = 0
    private var microphone: CGFloat = 0

    func reset() {
        levels = [CGFloat](repeating: 0, count: levels.count)
        phase = 0
        microphone = 0
        needsDisplay = true
    }

    func setMicrophone(_ level: CGFloat) {
        microphone = min(1, max(0, level))
    }

    // Called once per animation frame while listening. Silence still draws a
    // gentle travelling ripple so it is obvious that dictation is active.
    func tick() {
        phase += 0.26
        microphone *= 0.82
        let idle = 0.22 + 0.12 * sin(phase * 0.55)
        let ripple = 0.05 * sin(phase * 1.7)
        push(max(idle + ripple, microphone))
    }

    private func push(_ level: CGFloat) {
        let previous = levels.last ?? 0
        levels.removeFirst()
        levels.append(max(level, previous * 0.72))
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        let width: CGFloat = 3
        let spacing = (bounds.width - width) / CGFloat(levels.count - 1)
        let tallest = bounds.height - 4
        for (index, level) in levels.enumerated() {
            let taper = sin(CGFloat(index + 1) / CGFloat(levels.count + 1) * .pi)
            let height = 4 + (tallest - 4) * level * (0.42 + 0.58 * taper)
            let rect = NSRect(x: CGFloat(index) * spacing,
                              y: (bounds.height - height) / 2, width: width, height: height)
            NSColor(srgbRed: 0.50, green: 0.91, blue: 0.81,
                    alpha: 0.40 + 0.60 * level).setFill()
            NSBezierPath(roundedRect: rect, xRadius: 1.5, yRadius: 1.5).fill()
        }
    }
}

final class ListeningFeedback {
    private let panel: NSPanel
    private let label: NSTextField
    private let wave = VoiceWave()
    private let listeningSound = NSSound(contentsOfFile: "/System/Library/Sounds/Tink.aiff", byReference: true)
    private let stoppedSound = NSSound(contentsOfFile: "/System/Library/Sounds/Pop.aiff", byReference: true)
    private var hideTask: DispatchWorkItem?
    private var waveTimer: Timer?
    private var microphone: CGFloat = 0
    private var listening = false

    init() {
        panel = ListeningPanel(contentRect: NSRect(x: 0, y: 0, width: 272, height: 54),
                               styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.level = .floating
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        panel.ignoresMouseEvents = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient, .ignoresCycle]

        let content = NSView(frame: NSRect(x: 0, y: 0, width: 272, height: 54))
        content.wantsLayer = true
        content.layer?.backgroundColor = NSColor(srgbRed: 0.045, green: 0.14, blue: 0.18, alpha: 0.96).cgColor
        content.layer?.cornerRadius = 21
        content.layer?.borderWidth = 1
        content.layer?.borderColor = NSColor(white: 1, alpha: 0.17).cgColor
        wave.frame = NSRect(x: 16, y: 8, width: 104, height: 38)
        content.addSubview(wave)

        label = NSTextField(labelWithString: "")
        label.font = .systemFont(ofSize: 13, weight: .semibold)
        label.textColor = .white
        label.alignment = .center
        label.lineBreakMode = .byTruncatingTail
        content.addSubview(label)
        panel.contentView = content
    }

    deinit {
        waveTimer?.invalidate()
    }

    func start(auto: Bool) {
        hideTask?.cancel()
        listening = true
        microphone = 0
        wave.reset()
        wave.isHidden = false
        label.frame = NSRect(x: 124, y: 18, width: 136, height: 18)
        label.stringValue = auto ? "تشخیص زبان…" : "در حال گوش دادن…"
        startWaveTimer()
        show()
        stoppedSound?.stop()
        listeningSound?.stop()
        listeningSound?.play()
    }

    func languageDetected(_ language: SpeechLanguage) {
        guard listening else { return }
        label.stringValue = language == .persian ? "زبان: فارسی" : "زبان: English"
    }

    func update(level: CGFloat) {
        guard listening else { return }
        microphone = level
    }

    private func startWaveTimer() {
        waveTimer?.invalidate()
        let timer = Timer(timeInterval: 1.0 / 30.0, repeats: true) { [weak self] _ in
            guard let self, self.listening else { return }
            self.wave.setMicrophone(self.microphone)
            self.microphone *= 0.86
            self.wave.tick()
        }
        RunLoop.main.add(timer, forMode: .common)
        waveTimer = timer
    }

    func stop() {
        guard listening else { return }
        listening = false
        waveTimer?.invalidate()
        waveTimer = nil
        microphone = 0
        listeningSound?.stop()
        stoppedSound?.stop()
        stoppedSound?.play()
        panel.orderOut(nil)
    }

    func problem(_ message: String) {
        hideTask?.cancel()
        waveTimer?.invalidate()
        waveTimer = nil
        listening = false
        wave.isHidden = true
        label.frame = NSRect(x: 14, y: 18, width: 244, height: 18)
        label.stringValue = message
        show()
        let task = DispatchWorkItem { [weak self] in self?.panel.orderOut(nil) }
        hideTask = task
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.5, execute: task)
    }

    private func show() {
        let pointer = NSEvent.mouseLocation
        if let frame = (NSScreen.screens.first { $0.frame.contains(pointer) } ?? NSScreen.main)?.visibleFrame {
            panel.setFrameOrigin(NSPoint(x: frame.midX - panel.frame.width / 2, y: frame.minY + 36))
        }
        panel.orderFrontRegardless()
    }
}
