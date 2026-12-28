import AppKit
import ApplicationServices
import AVFoundation
import OSLog

private let fnKey: Int64 = 63
private let diagnostics = Logger(subsystem: "local.tinyasr.dictation", category: "dictation")

final class DictationRun {
    let id = UUID()
    let target: TextTarget?
    let destinationPID: pid_t?
    let fromControl: Bool
    var windowDestination: FocusedWindowDestination?
    var acceptingText = true
    var liveInsertionFailed = false
    var finishing = false
    var receivedAudio = false
    var detectedLanguage: SpeechLanguage?
    var lastMeterDraw: TimeInterval = 0

    init(target: TextTarget?, destinationPID: pid_t?, windowDestination: FocusedWindowDestination?,
         fromControl: Bool, language: SpeechLanguage?) {
        self.target = target
        self.destinationPID = destinationPID
        self.windowDestination = windowDestination
        self.fromControl = fromControl
        self.detectedLanguage = language
    }
}

final class DictationApp: NSObject, NSApplicationDelegate {
    private let recognition = RecognitionWorker(resources: Bundle.main.resourceURL!)
    private let microphone = Microphone()
    private lazy var history = DictationHistory()
    private lazy var historyWindow = HistoryWindow(history: history)
    private lazy var feedback = ListeningFeedback(
        onStart: { [weak self] in self?.beginFromControl() },
        onCancel: { [weak self] in self?.cancelFromControl() },
        onFinish: { [weak self] in self?.stop() }
    )
    private var mode = LanguageMode(rawValue: UserDefaults.standard.string(forKey: "language") ?? "") ?? .auto
    private var run: DictationRun?
    private var tap: CFMachPort?
    private var source: CFRunLoopSource?
    private var grabbedFn = false
    private var rawFnDown = false
    private var quartzFnDown = false
    private var startRequest: DispatchWorkItem?
    private var accessibilityAllowed = false
    private var microphoneAccess: AVAuthorizationStatus = .notDetermined
    private var permissionState = ""
    private var requestedInputMonitoring = false
    private var hid: FnHID?
    private var watcher: Timer?
    private var appSwitchObserver: NSObjectProtocol?
    private var recordingIcon = false
    private var statusItem: NSStatusItem!
    private let statusLine = NSMenuItem(title: "", action: nil, keyEquivalent: "")
    private var autoItem: NSMenuItem!
    private var englishItem: NSMenuItem!
    private var persianItem: NSMenuItem!
    private var inputItem: NSMenuItem!
    private var accessibilityItem: NSMenuItem!
    private var microphoneItem: NSMenuItem!
    private var failure: String?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let ownPID = ProcessInfo.processInfo.processIdentifier
        if let identifier = Bundle.main.bundleIdentifier,
           NSRunningApplication.runningApplications(withBundleIdentifier: identifier).contains(where: {
               $0.processIdentifier != ownPID && !$0.isTerminated
           }) {
            diagnostics.notice("Another copy is running")
            NSApplication.shared.terminate(nil)
            return
        }
        installMenu()
        feedback.show()
        showHistory()
        appSwitchObserver = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main
        ) { [weak self] _ in self?.cancelForInteraction() }
        promptForPermissions()
        refresh()
        watcher = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            self?.refresh()
        }
        prepareLanguage()
    }

    func applicationWillTerminate(_ notification: Notification) {
        startRequest?.cancel()
        TextTarget.restoreClipboard()
        microphone.stop()
        watcher?.invalidate()
        if let appSwitchObserver { NSWorkspace.shared.notificationCenter.removeObserver(appSwitchObserver) }
        hid = nil
        if let source { CFRunLoopRemoveSource(CFRunLoopGetMain(), source, .commonModes) }
        if let tap { CFMachPortInvalidate(tap) }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        showHistory()
        return false
    }

    private func item(_ title: String, _ action: Selector) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
        item.target = self
        return item
    }

    private func installMenu() {
        let mainMenu = NSMenu()
        let appMenuItem = NSMenuItem()
        let appMenu = NSMenu()
        let historyItem = item("Dictation History", #selector(showHistory))
        historyItem.keyEquivalent = "1"
        appMenu.addItem(historyItem)
        appMenu.addItem(.separator())
        let quitItem = item("Quit AVA", #selector(quit))
        quitItem.keyEquivalent = "q"
        appMenu.addItem(quitItem)
        appMenuItem.submenu = appMenu
        mainMenu.addItem(appMenuItem)

        let editMenuItem = NSMenuItem()
        let editMenu = NSMenu(title: "Edit")
        editMenu.addItem(NSMenuItem(title: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c"))
        editMenuItem.submenu = editMenu
        mainMenu.addItem(editMenuItem)
        NSApplication.shared.mainMenu = mainMenu

        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        let menu = NSMenu()
        menu.autoenablesItems = false
        statusLine.isEnabled = false
        menu.addItem(statusLine)
        menu.addItem(item("Dictation History", #selector(showHistory)))
        let helpLine = NSMenuItem(title: "روی فیلد متن کلیک کنید و Fn را نگه دارید", action: nil, keyEquivalent: "")
        helpLine.isEnabled = false
        menu.addItem(helpLine)
        menu.addItem(.separator())
        autoItem = item("تشخیص خودکار زبان", #selector(chooseAuto))
        persianItem = item("فارسی", #selector(choosePersian))
        englishItem = item("English", #selector(chooseEnglish))
        menu.addItem(autoItem)
        menu.addItem(persianItem)
        menu.addItem(englishItem)
        menu.addItem(.separator())
        microphoneItem = item("دسترسی میکروفون…", #selector(requestMicrophone))
        accessibilityItem = item("دسترسی Accessibility…", #selector(requestAccessibility))
        inputItem = item("دسترسی Input Monitoring…", #selector(requestInput))
        menu.addItem(microphoneItem)
        menu.addItem(accessibilityItem)
        menu.addItem(inputItem)
        menu.addItem(.separator())
        menu.addItem(item("خروج از AVA", #selector(quit)))
        statusItem.menu = menu
        statusItem.button?.image = NSImage(systemSymbolName: "mic", accessibilityDescription: "AVA")
    }

    // Ask for the missing permissions as soon as the app launches, so a fresh
    // install or an update does not silently do nothing when Fn is held.
    private func promptForPermissions() {
        let trusted = AXIsProcessTrusted()
        if !trusted {
            let prompt = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
            _ = AXIsProcessTrustedWithOptions([prompt: true] as CFDictionary)
        }
        if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined {
            AVCaptureDevice.requestAccess(for: .audio) { [weak self] _ in
                DispatchQueue.main.async { self?.refresh() }
            }
        }
    }

    private func refresh() {
        let trusted = AXIsProcessTrusted()
        accessibilityAllowed = trusted
        microphoneAccess = AVCaptureDevice.authorizationStatus(for: .audio)
        let inputAllowed = trusted && CGPreflightListenEventAccess()
        if trusted, !requestedInputMonitoring {
            requestedInputMonitoring = true
            if !inputAllowed { _ = CGRequestListenEventAccess() }
        }
        if trusted, tap == nil { installEventTap() }
        if trusted, hid == nil, inputAllowed {
            hid = FnHID { [weak self] down in self?.rawFn(down) }
        }
        let state = "accessibility=\(trusted) microphone=\(microphoneAccess.rawValue) inputMonitoring=\(inputAllowed) quartz=\(tap != nil) hid=\(hid != nil)"
        if permissionState != state {
            permissionState = state
            diagnostics.notice("Permissions \(state, privacy: .public)")
        }
        let mic = microphoneAccess
        let running = run != nil
        autoItem.state = mode == .auto ? .on : .off
        persianItem.state = mode == .persian ? .on : .off
        englishItem.state = mode == .english ? .on : .off
        autoItem.isEnabled = !running
        persianItem.isEnabled = !running
        englishItem.isEnabled = !running
        microphoneItem.isHidden = mic == .authorized
        accessibilityItem.isHidden = trusted
        inputItem.isHidden = !trusted || (tap != nil && hid != nil)

        if let run {
            if run.finishing {
                statusLine.title = "در حال تکمیل متن…"
            } else if let detected = run.detectedLanguage {
                statusLine.title = "در حال دیکته به " + detected.title
            } else if mode == .auto {
                statusLine.title = "در حال تشخیص زبان…"
            } else {
                statusLine.title = "در حال دیکته به " + mode.title
            }
        } else if !trusted {
            statusLine.title = "برای تایپ، Accessibility را فعال کنید"
        } else if mic != .authorized {
            statusLine.title = "برای ضبط، دسترسی میکروفون را فعال کنید"
        } else if tap == nil && hid == nil {
            statusLine.title = "برای دریافت Fn، Input Monitoring را فعال کنید"
        } else if let failure {
            statusLine.title = failure
        } else if mode == .auto {
            statusLine.title = "آمادهٔ دیکته (تشخیص خودکار فارسی/English)"
        } else {
            statusLine.title = "آمادهٔ دیکته به " + mode.title
        }
        statusItem.button?.toolTip = statusLine.title
        let isRecording = running && run?.finishing == false
        if recordingIcon != isRecording {
            recordingIcon = isRecording
            let icon = NSImage(systemSymbolName: isRecording ? "mic.fill" : "mic",
                               accessibilityDescription: "AVA")
            icon?.isTemplate = true
            statusItem.button?.image = icon
        }
    }

    @objc private func chooseAuto() { choose(.auto) }
    @objc private func choosePersian() { choose(.persian) }
    @objc private func chooseEnglish() { choose(.english) }
    @objc private func quit() { NSApplication.shared.terminate(nil) }

    @objc private func showHistory() {
        if historyWindow.window?.isMiniaturized == true { historyWindow.window?.deminiaturize(nil) }
        historyWindow.showWindow(nil)
        NSApplication.shared.activate()
        historyWindow.window?.makeKeyAndOrderFront(nil)
    }

    private func choose(_ mode: LanguageMode) {
        guard run == nil else { return }
        self.mode = mode
        UserDefaults.standard.set(mode.rawValue, forKey: "language")
        failure = nil
        prepareLanguage()
        refresh()
    }

    private func prepareLanguage() {
        recognition.prewarm(mode) { [weak self] error in self?.showError(error) }
    }

    private func showError(_ error: Error) {
        failure = "AVA: " + error.localizedDescription
        refresh()
    }

    @objc private func requestMicrophone() {
        if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined {
            AVCaptureDevice.requestAccess(for: .audio) { [weak self] _ in
                DispatchQueue.main.async { self?.refresh() }
            }
        } else {
            settings("Privacy_Microphone")
        }
    }

    @objc private func requestAccessibility() {
        let prompt = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        _ = AXIsProcessTrustedWithOptions([prompt: true] as CFDictionary)
        settings("Privacy_Accessibility")
    }

    @objc private func requestInput() {
        if !CGPreflightListenEventAccess() { _ = CGRequestListenEventAccess() }
        settings("Privacy_ListenEvent")
    }

    private func settings(_ page: String) {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?" + page) {
            NSWorkspace.shared.open(url)
        }
    }

    private func installEventTap() {
        let types: [CGEventType] = [.flagsChanged, .keyDown, .keyUp, .leftMouseDown, .rightMouseDown, .otherMouseDown]
        let mask: CGEventMask = types.reduce(0) { $0 | (1 << $1.rawValue) }
        guard let tap = CGEvent.tapCreate(
            tap: .cgSessionEventTap, place: .headInsertEventTap, options: .defaultTap,
            eventsOfInterest: mask, callback: { _, kind, event, context in
                guard let context else { return Unmanaged.passUnretained(event) }
                let app = Unmanaged<DictationApp>.fromOpaque(context).takeUnretainedValue()
                return app.handle(kind, event: event) ? nil : Unmanaged.passUnretained(event)
            }, userInfo: Unmanaged.passUnretained(self).toOpaque()
        ), let source = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, tap, 0) else { return }
        self.tap = tap
        self.source = source
        CFRunLoopAddSource(CFRunLoopGetMain(), source, .commonModes)
        CGEvent.tapEnable(tap: tap, enable: true)
    }

    private func handle(_ type: CGEventType, event: CGEvent) -> Bool {
        if type == .tapDisabledByTimeout || type == .tapDisabledByUserInput {
            diagnostics.notice("Quartz event tap interrupted")
            if let tap { CGEvent.tapEnable(tap: tap, enable: true) }
            releaseFn()
            cancelForInteraction()
            return false
        }
        if event.getIntegerValueField(.eventSourceUserData) == dictationEventTag { return false }
        let code = event.getIntegerValueField(.keyboardEventKeycode)
        if code == fnKey && (type == .flagsChanged || type == .keyDown || type == .keyUp) {
            let down = type == .keyDown || (type == .flagsChanged && event.flags.contains(.maskSecondaryFn))
            if down {
                quartzFnDown = true
                return pressFn(flags: event.flags)
            }
            let consumed = grabbedFn
            if quartzFnDown || !rawFnDown { releaseFn() }
            quartzFnDown = false
            return consumed
        }
        if type != .flagsChanged && type != .keyUp {
            if type == .leftMouseDown, let run, run.fromControl, run.windowDestination != nil,
               feedback.containsMouseEvent(event) { return false }
            cancelForInteraction()
        }
        return false
    }

    private func rawFn(_ down: Bool) {
        guard rawFnDown != down else { return }
        rawFnDown = down
        if down {
            _ = pressFn(flags: CGEventSource.flagsState(.combinedSessionState))
        } else {
            releaseFn()
        }
    }

    private func pressFn(flags: CGEventFlags) -> Bool {
        if grabbedFn { return true }
        let otherModifiers: CGEventFlags = [.maskCommand, .maskAlternate, .maskControl, .maskShift]
        guard flags.intersection(otherModifiers).isEmpty, run == nil else { return false }
        grabbedFn = true
        diagnostics.notice("Fn down")
        let task = DispatchWorkItem { [weak self] in self?.beginFromShortcut() }
        startRequest = task
        DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(90), execute: task)
        return true
    }

    private func beginFromShortcut() {
        startRequest = nil
        guard grabbedFn, run == nil else { return }
        guard accessibilityAllowed else {
            reportProblem("دسترسی Accessibility لازم است.")
            return
        }
        guard microphoneAccess == .authorized else {
            reportProblem("دسترسی میکروفون لازم است.")
            if microphoneAccess == .notDetermined { requestMicrophone() }
            return
        }
        start(fromControl: false)
    }

    private func beginFromControl() {
        guard run == nil else { return }
        microphoneAccess = AVCaptureDevice.authorizationStatus(for: .audio)
        guard microphoneAccess == .authorized else {
            reportProblem("دسترسی میکروفون لازم است.")
            requestMicrophone()
            return
        }
        start(fromControl: true)
    }

    private func cancelFromControl() {
        guard let run, run.fromControl, !run.finishing else { return }
        diagnostics.notice("Dictation canceled from the floating control")
        run.acceptingText = false
        stop()
    }

    private func releaseFn() {
        guard grabbedFn else { return }
        diagnostics.notice("Fn up")
        grabbedFn = false
        startRequest?.cancel()
        startRequest = nil
        guard let run, !run.fromControl else { return }
        DispatchQueue.main.async { [weak self, weak run] in
            guard let self, let run, self.run === run else { return }
            self.stop()
        }
    }

    private func reportProblem(_ message: String) {
        diagnostics.notice("Dictation unavailable: \(message, privacy: .public)")
        failure = message
        feedback.problem(message)
        refresh()
    }

    private func cancelForInteraction() {
        startRequest?.cancel()
        startRequest = nil
        guard let run else { return }
        run.windowDestination = nil
        guard !run.fromControl, run.target != nil else { return }
        run.acceptingText = false
        if !run.finishing {
            DispatchQueue.main.async { [weak self] in
                guard let self, self.run === run else { return }
                self.stop()
            }
        }
    }

    private func start(fromControl: Bool) {
        let destinationPID = TextTarget.frontmostEditorPID
        let trusted = AXIsProcessTrusted()
        let target = trusted ? TextTarget.focused(in: destinationPID) : nil
        let windowDestination = trusted ? FocusedWindowDestination.capture(in: destinationPID) : nil
        let run = DictationRun(target: target, destinationPID: destinationPID,
                               windowDestination: windowDestination, fromControl: fromControl, language: mode.language)
        self.run = run
        failure = nil
        let destinationID = destinationPID.flatMap { NSRunningApplication(processIdentifier: $0)?.bundleIdentifier }
        diagnostics.notice("Dictation destination: \(destinationID ?? "none", privacy: .public); accessible field: \(target != nil)")
        let runMode = mode
        recognition.begin(run.id, mode: runMode, failed: { [weak self, weak run] error in
            guard let self, let run, self.run === run else { return }
            run.acceptingText = false
            self.showError(error)
            self.stop()
            self.feedback.problem("مدل دیکته بارگیری نشد.")
        }, languageDetected: { [weak self, weak run] language in
            guard let self, let run, self.run === run, run.acceptingText else { return }
            run.detectedLanguage = language
            diagnostics.notice("Language detected: \(language.rawValue, privacy: .public)")
            self.refresh()
        })
        do {
            try microphone.start { [weak self, weak run] samples in
                guard let self, let run else { return }
                let level = microphoneLevel(samples)
                DispatchQueue.main.async { [weak self, weak run] in
                    guard let self, let run, self.run === run, !run.finishing else { return }
                    if !run.receivedAudio {
                        run.receivedAudio = true
                        diagnostics.notice("Received microphone samples")
                    }
                    let now = ProcessInfo.processInfo.systemUptime
                    if now - run.lastMeterDraw >= 0.045 {
                        run.lastMeterDraw = now
                        self.feedback.update(level: level)
                    }
                }
                self.recognition.push(samples, id: run.id) { [weak self, weak run] transcript in
                    guard let self, let run, self.run === run, run.acceptingText else { return }
                    self.history.updateDraft(transcript.liveText, language: run.detectedLanguage)
                    guard !run.finishing, !run.fromControl, !run.liveInsertionFailed else { return }
                    if let target = run.target {
                        if !target.apply(transcript, final: false) {
                            run.liveInsertionFailed = true
                        }
                    } else if let windowDestination = run.windowDestination {
                        if !windowDestination.apply(transcript, final: false) {
                            run.liveInsertionFailed = true
                        }
                    }
                }
            }
            diagnostics.notice("Microphone started")
            history.beginDraft(language: run.detectedLanguage)
            feedback.start(fromControl: fromControl)
            DispatchQueue.main.asyncAfter(deadline: .now() + 2.0) { [weak self, weak run] in
                guard let self, let run, self.run === run, !run.finishing, !run.receivedAudio else { return }
                run.acceptingText = false
                self.stop()
                self.reportProblem("صدایی از میکروفون دریافت نشد.")
            }
        } catch {
            run.acceptingText = false
            showError(error)
            stop()
            feedback.problem("میکروفون باز نشد.")
        }
        refresh()
    }

    private func stop() {
        guard let run, !run.finishing else { return }
        run.finishing = true
        microphone.stop()
        if run.acceptingText {
            history.finishDraft()
        } else {
            history.clearDraft()
        }
        feedback.stop(finishing: run.acceptingText)
        diagnostics.notice("Microphone stopped")
        refresh()
        recognition.end(run.id, discard: !run.acceptingText) { [weak self, weak run] transcript in
            guard let self, let run, self.run === run else { return }
            let delay = max(run.target?.finalUpdateDelay ?? 0, run.windowDestination?.finalUpdateDelay ?? 0)
            if delay > 0 {
                DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self, weak run] in
                    guard let self, let run else { return }
                    self.finish(run, transcript: transcript)
                }
            } else {
                self.finish(run, transcript: transcript)
            }
        }
    }

    private func finish(_ run: DictationRun, transcript: Transcript?) {
        guard self.run === run else { return }
        self.run = nil
        feedback.complete()
        history.clearDraft()
        if run.acceptingText, let transcript {
            let text = transcript.liveText
            if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                if !run.fromControl {
                    if let target = run.target {
                        _ = target.apply(transcript, final: true)
                    } else {
                        _ = run.windowDestination?.apply(transcript, final: true)
                    }
                }
                if run.receivedAudio { reportProblem("گفتاری تشخیص داده نشد.") }
            } else {
                history.add(id: run.id, text: text, language: run.detectedLanguage)
                diagnostics.notice("Final transcript added to dictation history")
                if let target = run.target {
                    if target.apply(transcript, final: true) {
                        diagnostics.notice("Final transcript delivered to the focused editor")
                    } else if target.hasInsertedText != true,
                              let windowDestination = run.windowDestination, windowDestination.insert(text) {
                        diagnostics.notice("Final paste sent to the original focused window")
                    } else {
                        reportProblem("نوشتن در این فیلد ممکن نشد. متن در تاریخچه ذخیره شد.")
                    }
                } else if let windowDestination = run.windowDestination {
                    if windowDestination.apply(transcript, final: true) {
                        diagnostics.notice("Final transcript delivered through the fallback window editor")
                    } else {
                        reportProblem("نوشتن در این فیلد ممکن نشد. متن در تاریخچه ذخیره شد.")
                    }
                } else if let target = TextTarget.focused(in: run.destinationPID) {
                    if target.apply(transcript, final: true) {
                        diagnostics.notice("Final transcript delivered to the focused editor")
                    } else {
                        reportProblem("نوشتن در این فیلد ممکن نشد. متن در تاریخچه ذخیره شد.")
                    }
                } else {
                    diagnostics.notice("No focused editor available for the final transcript")
                }
            }
        }
        refresh()
    }
}

private func transcribeTestFile(_ path: String, language: SpeechLanguage, resources: URL) throws {
    let models = ModelStore(resources: resources)
    let session = try NativeRecognition(model: models.model(for: language), language: language)
    let file = try AVAudioFile(forReading: URL(fileURLWithPath: path))
    let converter = try PCMConverter(input: file.processingFormat)
    guard let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: 4096) else {
        throw RecognitionError("Could not allocate an audio buffer.")
    }
    var sawLiveText = false
    while file.framePosition < file.length {
        try file.read(into: buffer)
        let live = session.push(converter.samples(from: buffer))
        sawLiveText = sawLiveText || !live.liveText.isEmpty
    }
    let final = session.finish().liveText
    guard sawLiveText, !final.isEmpty else { throw RecognitionError("No streaming speech was recognized.") }
    print(final)
}

let arguments = CommandLine.arguments
if arguments.count == 4, arguments[1] == "--self-test", let language = SpeechLanguage(rawValue: arguments[2]) {
    do {
        try transcribeTestFile(arguments[3], language: language, resources: Bundle.main.resourceURL!)
    } catch {
        fputs(error.localizedDescription + "\n", stderr)
        exit(1)
    }
} else {
    let app = NSApplication.shared
    let delegate = DictationApp()
    app.setActivationPolicy(.regular)
    app.delegate = delegate
    app.run()
}
