import AppKit
import ApplicationServices

let dictationEventTag: Int64 = 0x54415352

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

private func focusedElement(pid: pid_t) -> AXUIElement? {
    let app = AXUIElementCreateApplication(pid)
    let system = AXUIElementCreateSystemWide()
    AXUIElementSetMessagingTimeout(app, 0.12)
    AXUIElementSetMessagingTimeout(system, 0.12)
    for source in [app, system] {
        guard let value = attribute(source, kAXFocusedUIElementAttribute),
              CFGetTypeID(value) == AXUIElementGetTypeID() else { continue }
        let element = value as! AXUIElement
        var actualPID: pid_t = 0
        guard AXUIElementGetPid(element, &actualPID) == .success && actualPID == pid else { continue }
        AXUIElementSetMessagingTimeout(element, 0.12)
        return element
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

final class TextTarget {
    private let pid: pid_t
    private let element: AXUIElement
    private let selection: CFRange?
    private let direct: Bool
    private let plainValue: Bool
    private var applied = ""
    private var wrote = false

    private init(pid: pid_t, element: AXUIElement, role: String?) {
        self.pid = pid
        self.element = element
        selection = canSet(element, kAXSelectedTextRangeAttribute) ? currentSelection(element) : nil
        direct = canSet(element, kAXSelectedTextAttribute)
        plainValue = role == kAXTextFieldRole && canSet(element, kAXValueAttribute)
    }

    static func focused() -> TextTarget? {
        guard let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier,
              pid != ProcessInfo.processInfo.processIdentifier,
              let element = focusedElement(pid: pid) else { return nil }
        let role = attribute(element, kAXRoleAttribute) as? String
        let subrole = attribute(element, kAXSubroleAttribute) as? String
        let editable = attribute(element, "AXEditable") as? Bool
        let enabled = attribute(element, kAXEnabledAttribute) as? Bool
        guard subrole != kAXSecureTextFieldSubrole, role != kAXSecureTextFieldSubrole,
              enabled != false, editable != false,
              role == kAXTextFieldRole || role == kAXTextAreaRole ||
                subrole == kAXSearchFieldSubrole || editable == true else { return nil }
        return TextTarget(pid: pid, element: element, role: role)
    }

    var stillFocused: Bool {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
              let focused = focusedElement(pid: pid) else { return false }
        return CFEqual(focused, element)
    }

    func apply(_ transcript: Transcript, final: Bool) -> Bool {
        let next = (selection != nil || final) ? transcript.liveText : transcript.stableText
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
            if range.location != actual.location || range.length != actual.length {
                guard setSelection(element, range) else { return false }
            }
            if replaceLocally(insertion, range: range) {
                let end = CFRange(location: selection.location + next.utf16.count, length: 0)
                if let position = currentSelection(element), position.location != end.location || position.length != 0 {
                    _ = setSelection(element, end)
                }
            } else if insertion.isEmpty {
                guard postKey(51, unicode: nil) else { return false }
            } else {
                guard send(insertion) else { return false }
            }
        } else {
            // Editors without a writable range get append-only text. Never simulate deletion in these editors.
            guard next.hasPrefix(applied), send(String(next.dropFirst(applied.count))) else { return false }
        }

        wrote = true
        applied = next
        return true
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

    private func send(_ text: String) -> Bool {
        var units = [UInt16]()
        for character in text {
            let item = Array(String(character).utf16)
            if units.count + item.count > 16, !units.isEmpty {
                guard postKey(0, unicode: units) else { return false }
                units.removeAll(keepingCapacity: true)
            }
            units += item
        }
        return units.isEmpty || postKey(0, unicode: units)
    }

    private func postKey(_ code: CGKeyCode, unicode: [UInt16]?) -> Bool {
        guard let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true),
              let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false) else { return false }
        for event in [down, up] {
            event.flags = []
            event.setIntegerValueField(.eventSourceUserData, value: dictationEventTag)
            if let unicode {
                unicode.withUnsafeBufferPointer {
                    event.keyboardSetUnicodeString(stringLength: $0.count, unicodeString: $0.baseAddress)
                }
            }
            event.postToPid(pid)
        }
        return true
    }
}
