#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>

// Rune's shortcuts report presses only. Register just Space for the duration
// of a hover so we also get release without monitoring anyone's typing.
static EventHotKeyRef spaceKey;
static EventHandlerRef spaceHandler;
static EventHotKeyID current;
static void (*spaceChanged)(bool);

static OSStatus handleSpace(EventHandlerCallRef next, EventRef event, void *data) {
    (void)next;
    (void)data;
    EventHotKeyID key;
    if (GetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID,
                          NULL, sizeof(key), NULL, &key) != noErr ||
        key.signature != current.signature || key.id != current.id || !spaceKey) {
        return eventNotHandledErr;
    }
    spaceChanged(GetEventKind(event) == kEventHotKeyPressed);
    return noErr;
}

bool rs_watch_space(void (*callback)(bool)) {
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
    return RegisterEventHotKey(kVK_Space, 0, current, target, kEventHotKeyExclusive, &spaceKey) == noErr;
}

void rs_unwatch_space(void) {
    if (!NSThread.isMainThread || !spaceKey) return;
    UnregisterEventHotKey(spaceKey);
    spaceKey = NULL;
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
