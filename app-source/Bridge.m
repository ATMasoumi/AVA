#import "Bridge.h"

bool ava_install_tap(AVAudioNode *node, AVAudioFormat *format,
                     AVAudioNodeTapBlock block, NSError **error) {
    @try {
        [node installTapOnBus:0 bufferSize:1024 format:format block:block];
        return true;
    } @catch (NSException *exception) {
        if (error != NULL) {
            NSString *reason = exception.reason ?: @"The microphone audio format is unavailable.";
            *error = [NSError errorWithDomain:@"local.tinyasr.audio"
                                         code:1
                                     userInfo:@{NSLocalizedDescriptionKey: reason}];
        }
        return false;
    }
}

void ava_remove_tap(AVAudioNode *node) {
    @try {
        [node removeTapOnBus:0];
    } @catch (NSException *exception) {
        // The engine may already have dropped the tap during a route change.
    }
}
