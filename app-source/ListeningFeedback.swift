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
    private static let barCount = 9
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
        let width: CGFloat = 2
        let spacing = (bounds.width - width) / CGFloat(levels.count - 1)
        let tallest = bounds.height - 4
        for (index, level) in levels.enumerated() {
            let taper = sin(CGFloat(index + 1) / CGFloat(levels.count + 1) * .pi)
            let height = 3 + (tallest - 3) * level * (0.42 + 0.58 * taper)
            let rect = NSRect(x: CGFloat(index) * spacing,
                              y: (bounds.height - height) / 2, width: width, height: height)
            AVAColor.silver.withAlphaComponent(0.48 + 0.52 * level).setFill()
            NSBezierPath(roundedRect: rect, xRadius: 1, yRadius: 1).fill()
        }
    }
}

private final class ControlButton: NSButton {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

final class ListeningFeedback: NSObject {
    private enum State: Equatable {
        case idle, hover, shortcut, recording, finishing, problem(String)
    }

    private let panel = ListeningPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel],
                                       backing: .buffered, defer: false)
    private let content = NSView()
    private let gradient = CAGradientLayer()
    private let dashImage = NSImage(size: NSSize(width: 26, height: 7), flipped: false) { _ in
        NSColor.black.withAlphaComponent(0.65).setFill()
        NSBezierPath(roundedRect: NSRect(x: 0, y: 1, width: 26, height: 5), xRadius: 2.5, yRadius: 2.5).fill()
        AVAColor.silver.setFill()
        NSBezierPath(roundedRect: NSRect(x: 1, y: 2, width: 24, height: 3), xRadius: 1.5, yRadius: 1.5).fill()
        return true
    }
    private let micImage = NSImage(systemSymbolName: "mic.fill", accessibilityDescription: nil)
    private let wave = VoiceWave()
    private let message = NSTextField(labelWithString: "")
    private let spinner = NSProgressIndicator()
    private lazy var startButton = button("mic.fill", label: "Start dictation", action: #selector(startClicked))
    private lazy var cancelButton = button("xmark", label: "Cancel dictation", action: #selector(cancelClicked))
    private lazy var finishButton = button("checkmark", label: "Finish dictation", action: #selector(finishClicked),
                                           primary: true)
    private let listeningSound = NSSound(contentsOfFile: "/System/Library/Sounds/Tink.aiff", byReference: true)
    private let stoppedSound = NSSound(contentsOfFile: "/System/Library/Sounds/Pop.aiff", byReference: true)
    private var hoverTimer: Timer?
    private var waveTimer: Timer?
    private var motionTimer: Timer?
    private var messageTask: DispatchWorkItem?
    private var state: State = .idle
    private var microphone: CGFloat = 0
    private let onStart: () -> Void
    private let onCancel: () -> Void
    private let onFinish: () -> Void

    init(onStart: @escaping () -> Void, onCancel: @escaping () -> Void, onFinish: @escaping () -> Void) {
        self.onStart = onStart
        self.onCancel = onCancel
        self.onFinish = onFinish
        super.init()

        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.level = .floating
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        panel.becomesKeyOnlyIfNeeded = true
        panel.collectionBehavior = [.canJoinAllSpaces, .canJoinAllApplications, .fullScreenAuxiliary,
                                    .transient, .ignoresCycle]
        panel.appearance = NSAppearance(named: .darkAqua)
        panel.title = "AVA Dictation"

        gradient.colors = [AVAColor.raised.cgColor, AVAColor.background.cgColor]
        gradient.startPoint = CGPoint(x: 0, y: 1)
        gradient.endPoint = CGPoint(x: 1, y: 0)
        gradient.borderWidth = 1
        gradient.borderColor = AVAColor.border.cgColor
        content.wantsLayer = true
        content.layer?.masksToBounds = true
        content.layer?.addSublayer(gradient)
        panel.contentView = content

        message.font = .systemFont(ofSize: 13, weight: .medium)
        message.textColor = AVAColor.silver
        message.alignment = .center
        message.lineBreakMode = .byTruncatingTail
        spinner.style = .spinning
        spinner.controlSize = .small
        spinner.isDisplayedWhenStopped = false
        spinner.setAccessibilityLabel("Finishing dictation")
        wave.setAccessibilityLabel("Microphone level")
        for view in [startButton, cancelButton, finishButton, wave, message, spinner] as [NSView] {
            content.addSubview(view)
        }
        startButton.layer?.backgroundColor = NSColor.clear.cgColor
        render(animated: false)
    }

    deinit {
        hoverTimer?.invalidate()
        waveTimer?.invalidate()
        motionTimer?.invalidate()
    }

    func show() {
        position(size: size)
        panel.orderFrontRegardless()
        let timer = Timer(timeInterval: 0.05, repeats: true) { [weak self] _ in
            self?.updatePointer()
        }
        RunLoop.main.add(timer, forMode: .common)
        hoverTimer = timer
    }

    func containsMouseEvent(_ event: CGEvent) -> Bool {
        guard panel.isVisible, let primary = NSScreen.screens.first else { return false }
        let appKitPoint = NSPoint(x: event.location.x, y: primary.frame.maxY - event.location.y)
        return panel.frame.contains(appKitPoint)
    }

    func start(fromControl: Bool) {
        messageTask?.cancel()
        microphone = 0
        wave.reset()
        transition(to: fromControl ? .recording : .shortcut)
        let timer = Timer(timeInterval: 1.0 / 30.0, repeats: true) { [weak self] _ in
            guard let self else { return }
            self.wave.setMicrophone(self.microphone)
            self.microphone *= 0.86
            self.wave.tick()
        }
        RunLoop.main.add(timer, forMode: .common)
        waveTimer?.invalidate()
        waveTimer = timer
        stoppedSound?.stop()
        listeningSound?.stop()
        listeningSound?.play()
    }

    func update(level: CGFloat) { microphone = level }

    func stop(finishing: Bool) {
        guard state == .recording || state == .shortcut else { return }
        waveTimer?.invalidate()
        waveTimer = nil
        listeningSound?.stop()
        stoppedSound?.stop()
        stoppedSound?.play()
        transition(to: finishing ? .finishing : .idle)
    }

    func complete() {
        if state == .finishing { transition(to: .idle) }
    }

    func problem(_ text: String) {
        messageTask?.cancel()
        transition(to: .problem(text))
        let task = DispatchWorkItem { [weak self] in self?.transition(to: .idle) }
        messageTask = task
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.8, execute: task)
    }

    @objc private func startClicked() { onStart() }
    @objc private func cancelClicked() { onCancel() }
    @objc private func finishClicked() { onFinish() }

    private func button(_ symbol: String, label: String, action: Selector, primary: Bool = false) -> NSButton {
        let icon = NSImage(systemSymbolName: symbol, accessibilityDescription: label)
        let button = ControlButton(image: icon ?? NSImage(), target: self, action: action)
        button.title = ""
        button.alternateTitle = ""
        button.image?.isTemplate = true
        button.imagePosition = .imageOnly
        button.symbolConfiguration = NSImage.SymbolConfiguration(pointSize: 11, weight: .semibold)
        button.contentTintColor = primary ? AVAColor.background : AVAColor.silver
        button.isBordered = false
        button.focusRingType = .none
        button.wantsLayer = true
        button.layer?.backgroundColor = (primary ? AVAColor.silver : AVAColor.raised).cgColor
        button.layer?.cornerRadius = 7
        button.setAccessibilityLabel(label)
        return button
    }

    private func transition(to next: State) {
        guard state != next else { return }
        state = next
        render(animated: panel.isVisible && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
    }

    private var size: NSSize {
        switch state {
        case .idle: return NSSize(width: 42, height: 12)
        case .hover: return NSSize(width: 46, height: 28)
        case .shortcut: return NSSize(width: 62, height: 26)
        case .recording: return NSSize(width: 118, height: 32)
        case .finishing: return NSSize(width: 42, height: 26)
        case .problem: return NSSize(width: 292, height: 42)
        }
    }

    private var dockVisibilityCheckedAt: TimeInterval = 0
    private var dockWasOnScreen = false

    private func dockIsOnScreen() -> Bool {
        let now = ProcessInfo.processInfo.systemUptime
        if now - dockVisibilityCheckedAt < 0.12 { return dockWasOnScreen }
        dockVisibilityCheckedAt = now
        guard let dock = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.dock").first,
              let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                       kCGNullWindowID) as? [[String: Any]] else {
            dockWasOnScreen = false
            return false
        }
        let pid = Int(dock.processIdentifier)
        dockWasOnScreen = windows.contains { window in
            guard let owner = window[kCGWindowOwnerPID as String] as? Int,
                  let layer = window[kCGWindowLayer as String] as? Int,
                  let alpha = window[kCGWindowAlpha as String] as? Double else { return false }
            return owner == pid && layer == 20 && alpha > 0.01
        }
        return dockWasOnScreen
    }

    private func dockFrame(for size: NSSize) -> NSRect? {
        let screens = NSScreen.screens
        func hasDockInset(_ screen: NSScreen) -> Bool {
            let frame = screen.frame
            let visible = screen.visibleFrame
            return visible.minY > frame.minY || visible.minX > frame.minX || visible.maxX < frame.maxX
        }
        guard let screen = screens.first(where: hasDockInset) ?? screens.first else { return nil }
        let frame = screen.frame
        let visible = screen.visibleFrame
        let hasDockArea = hasDockInset(screen)
        // `visibleFrame` still reserves the Dock's strip inside a full-screen
        // space, even though macOS removes the Dock from the display. Check
        // whether the Dock is actually on screen before leaving a gap for it.
        if dockIsOnScreen() && hasDockArea {
            return NSRect(x: (visible.midX - size.width / 2).rounded(), y: visible.minY + 10,
                          width: size.width, height: size.height)
        }
        // Dock is hidden (auto-hide, full-screen space, or absent): pin the
        // control to the bottom edge of the display.
        return NSRect(x: (frame.midX - size.width / 2).rounded(), y: frame.minY + 6,
                      width: size.width, height: size.height)
    }

    private func position(size: NSSize) {
        if let frame = dockFrame(for: size), panel.frame != frame {
            panel.setFrame(frame, display: true)
        }
    }

    private func updatePointer() {
        position(size: panel.frame.size)
        guard let target = dockFrame(for: size) else { return }
        let pointer = NSEvent.mouseLocation
        if state == .idle, target.contains(pointer) {
            transition(to: .hover)
        } else if state == .hover, !target.insetBy(dx: -5, dy: -5).contains(pointer) {
            transition(to: .idle)
        }
    }

    private func render(animated: Bool) {
        motionTimer?.invalidate()
        motionTimer = nil
        startButton.isHidden = state != .idle && state != .hover
        startButton.image = state == .idle ? dashImage : micImage
        cancelButton.isHidden = state != .recording
        finishButton.isHidden = state != .recording
        wave.isHidden = state != .recording && state != .shortcut
        message.isHidden = true
        spinner.stopAnimation(nil)

        if state == .finishing { spinner.startAnimation(nil) }
        if case let .problem(text) = state {
            message.stringValue = text
            message.isHidden = false
        }

        let target = size
        let targetOpacity: Float = state == .idle ? 0 : 1
        guard animated else {
            layout(size: target, shellOpacity: targetOpacity, controlOpacity: 1)
            return
        }

        let initial = panel.frame.size
        let initialOpacity = gradient.opacity
        let start = ProcessInfo.processInfo.systemUptime
        layout(size: initial, shellOpacity: initialOpacity, controlOpacity: state == .idle ? 1 : 0)
        let timer = Timer(timeInterval: 1.0 / 60.0, repeats: true) { [weak self] timer in
            guard let self else {
                timer.invalidate()
                return
            }
            let progress = min(1, (ProcessInfo.processInfo.systemUptime - start) / 0.20)
            let eased = progress * progress * (3 - 2 * progress)
            let dimensions = NSSize(width: initial.width + (target.width - initial.width) * eased,
                                    height: initial.height + (target.height - initial.height) * eased)
            let opacity = initialOpacity + (targetOpacity - initialOpacity) * Float(eased)
            self.layout(size: dimensions, shellOpacity: opacity,
                        controlOpacity: self.state == .idle ? 1 : max(0, 2 * eased - 1))
            if progress == 1 {
                timer.invalidate()
                self.motionTimer = nil
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        motionTimer = timer
    }

    private func layout(size: NSSize, shellOpacity: Float, controlOpacity: CGFloat) {
        position(size: size)
        let bounds = NSRect(origin: .zero, size: size)
        let midX = bounds.midX
        let midY = bounds.midY

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        gradient.frame = bounds
        gradient.cornerRadius = min(9, midY)
        gradient.opacity = shellOpacity
        startButton.frame = bounds
        cancelButton.frame = NSRect(x: 4, y: midY - 12, width: 24, height: 24)
        finishButton.frame = NSRect(x: size.width - 28, y: midY - 12, width: 24, height: 24)
        wave.frame = NSRect(x: midX - 23, y: midY - 8, width: 46, height: 16)
        spinner.frame = NSRect(x: midX - 8, y: midY - 8, width: 16, height: 16)
        message.frame = NSRect(x: 10, y: midY - 9, width: max(0, size.width - 20), height: 18)
        for view in [startButton, cancelButton, finishButton, wave, spinner, message] as [NSView] {
            view.alphaValue = controlOpacity
        }
        CATransaction.commit()
    }
}
