import AppKit
import ApplicationServices
import Carbon
import OSLog

let dictationEventTag: Int64 = 0x54415352
private let insertionLog = Logger(subsystem: "local.tinyasr.dictation", category: "dictation")

private func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
    return value
}

private func canSet(_ element: AXUIElement, _ name: String) -> Bool {
    var settable = DarwinBoolean(false)
    return AXUIElementIsAttributeSettable(element, name as CFString, &settable) == .success &&
        settable.boolValue
}

private func relatedElement(_ element: AXUIElement, _ name: String) -> AXUIElement? {
    guard let value = attribute(element, name), CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
    return (value as! AXUIElement)
}

private func editableElement(from focused: AXUIElement, pid: pid_t) -> AXUIElement? {
    var candidate: AXUIElement? = focused
    for _ in 0..<5 {
        guard let element = candidate else { return nil }
        var owner: pid_t = 0
        guard AXUIElementGetPid(element, &owner) == .success, owner == pid else { return nil }
        AXUIElementSetMessagingTimeout(element, 0.12)
        let role = attribute(element, kAXRoleAttribute) as? String
        let subrole = attribute(element, kAXSubroleAttribute) as? String
        guard role != kAXSecureTextFieldSubrole, subrole != kAXSecureTextFieldSubrole,
              (attribute(element, kAXEnabledAttribute) as? Bool) != false else { return nil }
        let editable = attribute(element, "AXEditable") as? Bool
        let textRole = role == kAXTextFieldRole || role == kAXTextAreaRole || subrole == kAXSearchFieldSubrole
        if editable == true || (textRole && editable != false) ||
            canSet(element, kAXSelectedTextAttribute) ||
            (textRole && canSet(element, kAXValueAttribute)) {
            return element
        }
        guard role == kAXGroupRole || role == kAXStaticTextRole || role == kAXUnknownRole else { return nil }
        candidate = relatedElement(element, kAXParentAttribute)
    }
    return nil
}

private func focusedEditor(pid: pid_t) -> AXUIElement? {
    let app = AXUIElementCreateApplication(pid)
    let system = AXUIElementCreateSystemWide()
    AXUIElementSetMessagingTimeout(app, 0.12)
    AXUIElementSetMessagingTimeout(system, 0.12)
    let sources = [system, app] + [relatedElement(app, kAXFocusedWindowAttribute)].compactMap { $0 }
    for source in sources {
        guard let element = relatedElement(source, kAXFocusedUIElementAttribute) else { continue }
        if let nested = relatedElement(element, kAXFocusedUIElementAttribute),
           !CFEqual(nested, element), let editor = editableElement(from: nested, pid: pid) {
            return editor
        }
        if let editor = editableElement(from: element, pid: pid) { return editor }
    }
    return nil
}

private func currentSelection(_ element: AXUIElement) -> CFRange? {
    guard let raw = attribute(element, kAXSelectedTextRangeAttribute),
          CFGetTypeID(raw) == AXValueGetTypeID() else { return nil }
    let value = raw as! AXValue
    var range = CFRange()
    guard AXValueGetValue(value, .cfRange, &range), range.location >= 0, range.length >= 0 else { return nil }
    return range
}

private func setSelection(_ element: AXUIElement, _ range: CFRange) -> Bool {
    var range = range
    guard let value = AXValueCreate(.cfRange, &range) else { return false }
    return AXUIElementSetAttributeValue(element, kAXSelectedTextRangeAttribute as CFString, value) == .success
}

private func textInRange(_ element: AXUIElement, _ range: CFRange) -> String? {
    var range = range
    guard let value = AXValueCreate(.cfRange, &range) else { return nil }
    var result: CFTypeRef?
    guard AXUIElementCopyParameterizedAttributeValue(
        element, kAXStringForRangeParameterizedAttribute as CFString, value, &result
    ) == .success else { return nil }
    return result as? String
}

private func isWebEditor(_ element: AXUIElement) -> Bool {
    var ancestor = relatedElement(element, kAXParentAttribute)
    for _ in 0..<12 {
        guard let current = ancestor else { break }
        let role = attribute(current, kAXRoleAttribute) as? String
        if role == "AXWebArea" { return true }
        if role == kAXWindowRole { break }
        ancestor = relatedElement(current, kAXParentAttribute)
    }
    return false
}

final class FocusedWindowDestination {
    private static let keyboardInterval = 0.35

    private let pid: pid_t
    private let windowID: Int
    private let initialFocus: AXUIElement?
    private var applied = ""
    private var lastKeyboardEdit: TimeInterval?

    private init(pid: pid_t, windowID: Int, initialFocus: AXUIElement?) {
        self.pid = pid
        self.windowID = windowID
        self.initialFocus = initialFocus
    }

    static func capture(in pid: pid_t?) -> FocusedWindowDestination? {
        guard let pid, TextTarget.frontmostEditorPID == pid,
              let windowID = frontWindow(of: pid) else { return nil }
        let application = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(application, 0.12)
        let focus = relatedElement(application, kAXFocusedUIElementAttribute)
        let destination = FocusedWindowDestination(pid: pid, windowID: windowID, initialFocus: focus)
        return destination.isCurrent ? destination : nil
    }

    var hasInsertedText: Bool { !applied.isEmpty }
    var finalUpdateDelay: TimeInterval {
        guard let lastKeyboardEdit else { return 0 }
        return max(0, Self.keyboardInterval - (ProcessInfo.processInfo.systemUptime - lastKeyboardEdit))
    }

    func insert(_ text: String) -> Bool {
        TextTarget.paste(text, destinationIsCurrent: { isCurrent }) {
            guard isCurrent else { return false }
            return TextTarget.postKey(9, flags: .maskCommand, to: nil)
        }
    }

    // Some apps (notably Electron/web editors such as ChatGPT) expose no usable
    // focused Accessibility element while speech is in progress. Keep typing
    // into the original window through normal keyboard events instead of waiting
    // for the final transcript and pasting everything at once.
    func apply(_ transcript: Transcript, final: Bool) -> Bool {
        if !final, finalUpdateDelay > 0 { return true }
        let next = transcript.liveText
        guard !next.utf16.elementsEqual(applied.utf16) else { return true }
        guard !IsSecureEventInputEnabled(), isCurrent else { return false }

        var insertion: String
        var backspaces = 0
        if applied.isEmpty {
            insertion = next
        } else if next.hasPrefix(applied) {
            insertion = String(next.dropFirst(applied.count))
        } else {
            let prefix = zip(applied, next).prefix { String($0).utf16.elementsEqual(String($1).utf16) }
            let deleteSuffix = applied.dropFirst(prefix.count)
            let nextSuffix = String(next.dropFirst(prefix.count))
            // Without Accessibility we cannot verify the editor's contents, so
            // only blindly erase a short, ordinary suffix of what AVA typed.
            guard deleteSuffix.count <= 64,
                  deleteSuffix.allSatisfy({ !$0.isNewline && $0 != "\t" }) else { return true }
            backspaces = deleteSuffix.count
            insertion = nextSuffix
        }
        guard !insertion.isEmpty || backspaces > 0 else { return true }
        guard deliver(backspaces: backspaces, insertion: insertion) else { return false }
        applied = next
        lastKeyboardEdit = ProcessInfo.processInfo.systemUptime
        return true
    }

    private func deliver(backspaces: Int, insertion: String) -> Bool {
        guard isCurrent else { return false }
        if insertion.isEmpty {
            guard backspaces > 0 else { return true }
            let keys = [(CGKeyCode, CGEventFlags)](repeating: (51, []), count: backspaces)
            return TextTarget.postKeys(keys, to: nil)
        }
        return TextTarget.paste(insertion, destinationIsCurrent: { [self] in isCurrent }) { [self] in
            guard isCurrent else { return false }
            var keys = [(CGKeyCode, CGEventFlags)](repeating: (51, []), count: backspaces)
            keys.append((9, .maskCommand))
            return TextTarget.postKeys(keys, to: nil)
        }
    }

    private var isCurrent: Bool {
        guard TextTarget.frontmostEditorPID == pid, !IsSecureEventInputEnabled(),
              Self.frontWindow(of: pid) == windowID else { return false }
        let app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, 0.12)
        if let window = relatedElement(app, kAXFocusedWindowAttribute),
           (attribute(window, kAXModalAttribute) as? Bool) == true {
            return false
        }
        let currentFocus = relatedElement(app, kAXFocusedUIElementAttribute)
        if let initialFocus {
            guard let currentFocus, CFEqual(initialFocus, currentFocus) else { return false }
        }
        if let focused = currentFocus {
            let role = attribute(focused, kAXRoleAttribute) as? String
            let subrole = attribute(focused, kAXSubroleAttribute) as? String
            guard role != kAXSecureTextFieldSubrole, subrole != kAXSecureTextFieldSubrole,
                  (attribute(focused, kAXEnabledAttribute) as? Bool) != false else { return false }
            // Embedded editors can expose only a generic container to Accessibility.
            if let role, ![kAXGroupRole, kAXUnknownRole, kAXApplicationRole, kAXWindowRole,
                            kAXTextFieldRole, kAXTextAreaRole, kAXLayoutAreaRole,
                            kAXScrollAreaRole, "AXWebArea"].contains(role) {
                return false
            }
        }
        return TextTarget.frontmostEditorPID == pid
    }

    private static func frontWindow(of pid: pid_t) -> Int? {
        let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                kCGNullWindowID) as? [[String: Any]]
        let window = windows?.first {
            ($0[kCGWindowOwnerPID as String] as? Int) == Int(pid) &&
            ($0[kCGWindowLayer as String] as? Int) == 0
        }
        return window?[kCGWindowNumber as String] as? Int
    }
}

final class TextTarget {
    private static let keyboardInterval = 0.35

    private struct ClipboardBackup {
        let items: [NSPasteboardItem]
        let changeCount: Int
    }

    private static var pendingClipboard: ClipboardBackup?
    private let pid: pid_t
    private let element: AXUIElement
    private let initialSelection: CFRange?
    private let selection: CFRange?
    private let usesKeyPaste: Bool
    private let direct: Bool
    private let plainValue: Bool
    private var applied = ""
    private var wrote = false
    private var lastKeyboardEdit: TimeInterval?
    private lazy var keyboardRangeWritable = selection != nil
    private lazy var canReviseKeyboardText: Bool = {
        guard let initialSelection else { return false }
        return attribute(element, kAXValueAttribute) is String ||
            textInRange(element, CFRange(location: initialSelection.location, length: 0)) != nil
    }()

    private init(pid: pid_t, element: AXUIElement, role: String?) {
        self.pid = pid
        self.element = element
        initialSelection = currentSelection(element)
        selection = canSet(element, kAXSelectedTextRangeAttribute) ? initialSelection : nil
        // These editors handle typing through their normal keyboard input path.
        let bundleID = NSRunningApplication(processIdentifier: pid)?.bundleIdentifier
        let chatGPTEditor = bundleID == "com.openai.chat" || bundleID == "com.openai.codex"
        usesKeyPaste = chatGPTEditor || isWebEditor(element)
        direct = !usesKeyPaste && canSet(element, kAXSelectedTextAttribute)
        plainValue = !usesKeyPaste && role == kAXTextFieldRole && canSet(element, kAXValueAttribute)
    }

    static var frontmostEditorPID: pid_t? {
        guard let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier,
              pid != ProcessInfo.processInfo.processIdentifier else { return nil }
        return pid
    }

    static func focused(in pid: pid_t?) -> TextTarget? {
        guard let pid, frontmostEditorPID == pid, let element = focusedEditor(pid: pid) else { return nil }
        return TextTarget(pid: pid, element: element, role: attribute(element, kAXRoleAttribute) as? String)
    }

    var stillFocused: Bool {
        guard Self.frontmostEditorPID == pid, let focused = focusedEditor(pid: pid) else { return false }
        return CFEqual(focused, element)
    }

    private var canUpdateLive: Bool { selection != nil && (direct || plainValue) }
    var hasInsertedText: Bool { wrote }
    var finalUpdateDelay: TimeInterval {
        guard let lastKeyboardEdit else { return 0 }
        return max(0, Self.keyboardInterval - (ProcessInfo.processInfo.systemUptime - lastKeyboardEdit))
    }

    func apply(_ transcript: Transcript, final: Bool) -> Bool {
        if usesKeyPaste { return applyWithKeyboard(transcript, final: final) }
        guard final || canUpdateLive else { return true }
        let next = transcript.liveText
        guard next != applied else { return true }
        guard stillFocused else { return false }

        if let selection {
            guard let actual = currentSelection(element) else { return false }
            let expected = wrote
                ? CFRange(location: selection.location + applied.utf16.count, length: 0)
                : selection
            guard actual.location == expected.location, actual.length == expected.length else { return false }
            var prefixUnits = 0
            var sharedCharacters = 0
            if wrote {
                let previousRange = CFRange(location: selection.location, length: applied.utf16.count)
                if let text = textInRange(element, previousRange), text != applied { return false }
                for (left, right) in zip(applied, next) {
                    if !String(left).utf16.elementsEqual(String(right).utf16) { break }
                    prefixUnits += String(left).utf16.count
                    sharedCharacters += 1
                }
            }
            let range = CFRange(
                location: selection.location + prefixUnits,
                length: wrote ? applied.utf16.count - prefixUnits : selection.length
            )
            let insertion = String(next.dropFirst(sharedCharacters))
            let movedSelection = range.location != actual.location || range.length != actual.length
            if movedSelection {
                guard setSelection(element, range) else { return false }
            }
            if replaceLocally(insertion, range: range) {
                let end = CFRange(location: selection.location + next.utf16.count, length: 0)
                if let position = currentSelection(element), position.location != end.location || position.length != 0 {
                    _ = setSelection(element, end)
                }
            } else {
                let delivered = final && (insertion.isEmpty ? Self.postKey(51, to: pid) : paste(insertion))
                if !delivered {
                    if movedSelection { _ = setSelection(element, actual) }
                    return false
                }
            }
        } else {
            if let initialSelection {
                guard let actual = currentSelection(element), actual.location == initialSelection.location,
                      actual.length == initialSelection.length else { return false }
            }
            guard paste(next) else { return false }
        }

        wrote = true
        applied = next
        return true
    }

    private func applyWithKeyboard(_ transcript: Transcript, final: Bool) -> Bool {
        if !final, finalUpdateDelay > 0 { return true }
        let next: String
        if final {
            let formatted = transcript.liveText
            // Paragraph formatting can revise earlier words. Preserve the committed prefix
            // if the focused editor does not support replacing an inserted range.
            next = !canReviseKeyboardText && !formatted.hasPrefix(applied) ? transcript.unformattedFinalText : formatted
        } else {
            next = canReviseKeyboardText ? transcript.liveText : transcript.committedText
        }
        guard !next.utf16.elementsEqual(applied.utf16) else { return true }
        guard stillFocused, !IsSecureEventInputEnabled() else { return false }

        var insertion = next
        var selectionToRestore: CFRange?
        var backspaces = 0
        if wrote {
            let prefix = zip(applied, next).prefix { String($0).utf16.elementsEqual(String($1).utf16) }
            let prefixUnits = prefix.reduce(0) { $0 + String($1.0).utf16.count }
            insertion = String(next.dropFirst(prefix.count))

            if let initialSelection {
                let expectedEnd = initialSelection.location + applied.utf16.count
                guard let caret = currentSelection(element), caret.location == expectedEnd, caret.length == 0 else {
                    if final { insertionLog.notice("Could not confirm the caret after the keyboard insertion") }
                    return !final
                }

                if prefixUnits < applied.utf16.count {
                    guard canReviseKeyboardText else { return !final }
                    let writtenRange = CFRange(location: initialSelection.location, length: applied.utf16.count)
                    guard let written = keyboardText(in: writtenRange),
                          written.utf16.elementsEqual(applied.utf16) else {
                        if final { insertionLog.notice("Could not verify the inserted text before replacing it") }
                        return !final
                    }
                    let changedRange = CFRange(location: initialSelection.location + prefixUnits,
                                               length: applied.utf16.count - prefixUnits)
                    if keyboardRangeWritable {
                        if setSelection(element, changedRange),
                           let actual = currentSelection(element), actual.location == changedRange.location,
                           actual.length == changedRange.length {
                            selectionToRestore = caret
                        } else {
                            _ = setSelection(element, caret)
                            keyboardRangeWritable = false
                            insertionLog.notice("The editor did not accept the Accessibility selection range")
                        }
                    }
                    if selectionToRestore == nil {
                        let suffix = applied.dropFirst(prefix.count)
                        // Delete only a verified suffix of ordinary single-unit characters.
                        // Backspace can group combining marks and line breaks differently across editors.
                        guard suffix.count <= 64,
                              suffix.allSatisfy({ $0.utf16.count == 1 && !$0.isNewline && $0 != "\t" }),
                              let actual = currentSelection(element), actual.location == caret.location,
                              actual.length == 0 else { return !final }
                        backspaces = suffix.count
                    }
                }
            } else if prefixUnits < applied.utf16.count {
                return !final
            }
        }

        if !wrote {
            insertionLog.notice("Keyboard dictation: readable selection \(self.initialSelection != nil); writable range \(self.keyboardRangeWritable); readable text for revisions \(self.canReviseKeyboardText)")
        }
        var keys = [(CGKeyCode, CGEventFlags)](repeating: (51, []), count: backspaces)
        let delivered: Bool
        if insertion.isEmpty {
            if selectionToRestore != nil { keys.append((51, [])) }
            delivered = !keys.isEmpty && stillFocused && Self.postKeys(keys, to: nil)
        } else {
            keys.append((9, .maskCommand))
            delivered = Self.paste(insertion, destinationIsCurrent: { stillFocused }) {
                guard Self.frontmostEditorPID == pid else { return false }
                return Self.postKeys(keys, to: nil)
            }
        }
        guard delivered else {
            if let selectionToRestore { _ = setSelection(element, selectionToRestore) }
            return false
        }
        applied = next
        wrote = true
        lastKeyboardEdit = ProcessInfo.processInfo.systemUptime
        return true
    }

    private func keyboardText(in range: CFRange) -> String? {
        if let text = textInRange(element, range) { return text }
        guard let value = attribute(element, kAXValueAttribute) as? String else { return nil }
        let text = value as NSString
        guard range.location <= text.length, range.length <= text.length - range.location else { return nil }
        return text.substring(with: NSRange(location: range.location, length: range.length))
    }

    private func replaceLocally(_ text: String, range: CFRange) -> Bool {
        if direct, AXUIElementSetAttributeValue(element, kAXSelectedTextAttribute as CFString,
                                                text as CFString) == .success {
            return true
        }
        guard plainValue, let value = attribute(element, kAXValueAttribute) as? String else { return false }
        let original = value as NSString
        guard range.location <= original.length,
              range.length <= original.length - range.location else { return false }
        let replacement = original.replacingCharacters(
            in: NSRange(location: range.location, length: range.length), with: text
        )
        return AXUIElementSetAttributeValue(element, kAXValueAttribute as CFString,
                                            replacement as CFString) == .success
    }

    private func paste(_ text: String) -> Bool {
        Self.paste(text, destinationIsCurrent: { stillFocused }) {
            Self.postKey(9, flags: .maskCommand, to: pid)
        }
    }

    fileprivate static func paste(_ text: String, destinationIsCurrent: () -> Bool, deliver: () -> Bool) -> Bool {
        guard destinationIsCurrent() else { return false }
        let pasteboard = NSPasteboard.general
        let priorChangeCount = pasteboard.changeCount
        let original: [NSPasteboardItem]
        if let pending = pendingClipboard, priorChangeCount == pending.changeCount {
            original = pending.items
        } else {
            var snapshot: [NSPasteboardItem] = []
            for item in pasteboard.pasteboardItems ?? [] {
                let copy = NSPasteboardItem()
                for type in item.types {
                    guard let data = item.data(forType: type), copy.setData(data, forType: type) else { return false }
                }
                snapshot.append(copy)
            }
            original = snapshot
        }
        guard destinationIsCurrent(), pasteboard.changeCount == priorChangeCount else { return false }
        pasteboard.clearContents()
        let ready = pasteboard.setString(text, forType: .string)
        let changeCount = pasteboard.changeCount
        pendingClipboard = ClipboardBackup(items: original, changeCount: changeCount)
        guard ready, deliver() else {
            restoreClipboard(changeCount: changeCount)
            return false
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(500)) {
            Self.restoreClipboard(changeCount: changeCount)
        }
        return true
    }

    static func restoreClipboard() {
        if let pending = pendingClipboard { restoreClipboard(changeCount: pending.changeCount) }
    }

    private static func restoreClipboard(changeCount: Int) {
        guard let pending = pendingClipboard, pending.changeCount == changeCount else { return }
        pendingClipboard = nil
        let pasteboard = NSPasteboard.general
        guard pasteboard.changeCount == changeCount else { return }
        pasteboard.clearContents()
        if !pending.items.isEmpty { pasteboard.writeObjects(pending.items) }
    }

    fileprivate static func postKey(_ code: CGKeyCode, flags: CGEventFlags = [], to pid: pid_t?) -> Bool {
        postKeys([(code, flags)], to: pid)
    }

    fileprivate static func postKeys(_ keys: [(CGKeyCode, CGEventFlags)], to pid: pid_t?) -> Bool {
        guard CGPreflightPostEventAccess() else {
            insertionLog.notice("macOS denied synthetic keyboard events")
            return false
        }
        var events: [CGEvent] = []
        for (code, flags) in keys {
            guard let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true),
                  let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false) else { return false }
            for event in [down, up] {
                event.flags = flags
                event.setIntegerValueField(.eventSourceUserData, value: dictationEventTag)
                events.append(event)
            }
        }
        for event in events {
            if let pid {
                event.postToPid(pid)
            } else {
                event.post(tap: .cghidEventTap)
            }
        }
        return true
    }
}
