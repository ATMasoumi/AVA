import Foundation
import IOKit.hid

// Some Apple keyboards expose Fn only through their vendor HID element.
final class FnHID {
    private let manager: IOHIDManager
    private let changed: (Bool) -> Void
    private static let fnPages = [0xff00, 0xff]

    init?(changed: @escaping (Bool) -> Void) {
        self.changed = changed
        let manager = IOHIDManagerCreate(kCFAllocatorDefault, IOOptionBits(kIOHIDOptionsTypeNone))
        self.manager = manager
        let fnDevices: [[String: Int]] = Self.fnPages.map {
            [kIOHIDPrimaryUsagePageKey: $0, kIOHIDPrimaryUsageKey: 3]
        }
        let keyboards = [kIOHIDDeviceUsagePageKey: 1, kIOHIDDeviceUsageKey: 6]
        IOHIDManagerSetDeviceMatchingMultiple(manager, (fnDevices + [keyboards]) as CFArray)
        let fnElements: [[String: Int]] = Self.fnPages.map {
            [kIOHIDElementUsagePageKey: $0, kIOHIDElementUsageKey: 3]
        }
        IOHIDManagerSetInputValueMatchingMultiple(manager, fnElements as CFArray)
        IOHIDManagerRegisterInputValueCallback(manager, { context, status, _, value in
            guard status == kIOReturnSuccess, let context else { return }
            let element = IOHIDValueGetElement(value)
            guard FnHID.fnPages.contains(Int(IOHIDElementGetUsagePage(element))),
                  IOHIDElementGetUsage(element) == 3 else { return }
            let listener = Unmanaged<FnHID>.fromOpaque(context).takeUnretainedValue()
            listener.changed(IOHIDValueGetIntegerValue(value) != 0)
        }, Unmanaged.passUnretained(self).toOpaque())
        IOHIDManagerScheduleWithRunLoop(manager, CFRunLoopGetMain(), CFRunLoopMode.commonModes.rawValue)
        guard IOHIDManagerOpen(manager, IOOptionBits(kIOHIDOptionsTypeNone)) == kIOReturnSuccess else {
            IOHIDManagerUnscheduleFromRunLoop(manager, CFRunLoopGetMain(), CFRunLoopMode.commonModes.rawValue)
            return nil
        }
    }

    deinit {
        IOHIDManagerUnscheduleFromRunLoop(manager, CFRunLoopGetMain(), CFRunLoopMode.commonModes.rawValue)
        IOHIDManagerClose(manager, IOOptionBits(kIOHIDOptionsTypeNone))
    }
}
