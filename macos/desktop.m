#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>

// Rune's shortcuts report presses only. Register Space and P for the duration
// of a hover so we also get release without monitoring anyone's typing.
static EventHotKeyRef spaceKey, pinKey;
static EventHandlerRef spaceHandler;
static EventHotKeyID current;
static void (*spaceChanged)(bool, bool);

static OSStatus handleSpace(EventHandlerCallRef next, EventRef event, void *data) {
    (void)next;
    (void)data;
    EventHotKeyID key;
    if (GetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID,
                          NULL, sizeof(key), NULL, &key) != noErr ||
        key.id != current.id || !spaceKey) {
        return eventNotHandledErr;
    }
    if (key.signature == 'RnPn' && pinKey) {
        if (GetEventKind(event) == kEventHotKeyPressed) spaceChanged(true, true);
    } else if (key.signature == current.signature) {
        spaceChanged(GetEventKind(event) == kEventHotKeyPressed, false);
    } else return eventNotHandledErr;
    return noErr;
}

bool rs_watch_space(void (*callback)(bool, bool)) {
    if (!NSThread.isMainThread || spaceKey) return false;
    EventTargetRef target = GetApplicationEventTarget();
    EventTypeSpec events[] = {
        {kEventClassKeyboard, kEventHotKeyPressed},
        {kEventClassKeyboard, kEventHotKeyReleased},
    };
    if (!spaceHandler && InstallEventHandler(target, handleSpace, 2, events, NULL,
                                             &spaceHandler) != noErr) return false;
    current.signature = 'RnSh';
    current.id++;
    spaceChanged = callback;
    if (RegisterEventHotKey(kVK_Space, 0, current, target, kEventHotKeyExclusive, &spaceKey) != noErr) return false;
    EventHotKeyID pin = { 'RnPn', current.id };
    RegisterEventHotKey(kVK_ANSI_P, 0, pin, target, kEventHotKeyExclusive, &pinKey);
    return true;
}

void rs_unwatch_space(void) {
    if (!NSThread.isMainThread || !spaceKey) return;
    UnregisterEventHotKey(spaceKey);
    spaceKey = NULL;
    if (pinKey) UnregisterEventHotKey(pinKey);
    pinKey = NULL;
}

// Use the main signed bundle as its own login item. Reading status never
// registers the app, even when System Settings has revoked approval.
#import <ServiceManagement/ServiceManagement.h>

static bool isRuneShot(void) {
    return [NSBundle.mainBundle.bundleIdentifier isEqualToString:@"local.runeshot.app"];
}

int rs_login_status(void) {
    if (@available(macOS 13.0, *)) {
        if (isRuneShot()) {
            switch (SMAppService.mainAppService.status) {
            case SMAppServiceStatusNotRegistered: return 0;
            case SMAppServiceStatusEnabled: return 1;
            case SMAppServiceStatusRequiresApproval: return 2;
            case SMAppServiceStatusNotFound: return 3;
            }
        }
    }
    return -1;
}

bool rs_set_login(bool enabled) {
    if (@available(macOS 13.0, *)) {
        if (isRuneShot()) {
            SMAppService *service = SMAppService.mainAppService;
            NSError *error = nil;
            BOOL ok = enabled ? [service registerAndReturnError:&error]
                              : [service unregisterAndReturnError:&error];
            if (!ok) NSLog(@"Could not update RuneShot login item: %@", error.localizedDescription);
            return ok;
        }
    }
    return false;
}

void rs_review_login(void) {
    if (@available(macOS 13.0, *)) {
        [SMAppService openSystemSettingsLoginItems];
    }
}

#import <ScreenCaptureKit/ScreenCaptureKit.h>
bool rs_can_freeze(void) {
    if (@available(macOS 14, *)) return true;
    return false;
}

// Only the worker waits. Blocks retain their own storage, so a late callback
// cannot write into the Rust slice after timeout.
bool rs_snapshot(uint32_t display, uint32_t width, uint32_t height, void *out) {
    if (NSThread.isMainThread) return false;
    if (@available(macOS 14, *)) {
        @autoreleasepool {
            dispatch_semaphore_t done = dispatch_semaphore_create(0);
            __block NSData *result = nil;
            [SCShareableContent getShareableContentExcludingDesktopWindows:NO onScreenWindowsOnly:YES completionHandler:^(SCShareableContent *content, NSError *error) {
                if (error) { dispatch_semaphore_signal(done); return; }
                for (SCDisplay *screen in content.displays) {
                    if (screen.displayID != display) continue;
                    SCContentFilter *filter = [[SCContentFilter alloc] initWithDisplay:screen excludingWindows:@[]];
                    SCStreamConfiguration *config = [SCStreamConfiguration new];
                    config.width = width;
                    config.height = height;
                    config.showsCursor = NO;
                    config.colorSpaceName = kCGColorSpaceSRGB;
                    [SCScreenshotManager captureImageWithFilter:filter configuration:config completionHandler:^(CGImageRef img, NSError *failure) {
                        if (img && !failure) {
                            NSMutableData *data = [NSMutableData dataWithLength:(size_t)width*height*4];
                            CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
                            CGContextRef ctx = CGBitmapContextCreate(data.mutableBytes,width,height,8,width*4,space,kCGImageAlphaPremultipliedLast|kCGBitmapByteOrder32Big);
                            CGColorSpaceRelease(space);
                            if (ctx) {
                                CGContextDrawImage(ctx,CGRectMake(0,0,width,height),img);
                                CGContextRelease(ctx);
                                result = data;
                            }
                        }
                        dispatch_semaphore_signal(done);
                    }];
                    return;
                }
                dispatch_semaphore_signal(done);
            }];
            if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 8*NSEC_PER_SEC)) || !result) return false;
            memcpy(out, result.bytes, result.length);
            return true;
        }
    }
    return false;
}

double rs_pointer_x(void) { return NSEvent.mouseLocation.x; }
double rs_pointer_y(void) { return NSMaxY(NSScreen.screens.firstObject.frame)-NSEvent.mouseLocation.y; }
