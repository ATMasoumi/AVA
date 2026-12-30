#include "../upstream/include/tinyasr.h"
#include "../upstream/include/tinylid.h"

#import <AVFoundation/AVFoundation.h>

// AVAudioNode.installTapOnBus raises an Objective-C exception (which Swift
// cannot catch) when the microphone format is invalid or has changed, for
// example after a Bluetooth/route change. These ObjC helpers convert the
// exception into a normal NSError so AVA can report the problem and keep
// running instead of aborting.
bool ava_install_tap(AVAudioNode *node, AVAudioFormat *format,
                     AVAudioNodeTapBlock block, NSError **error);
void ava_remove_tap(AVAudioNode *node);
