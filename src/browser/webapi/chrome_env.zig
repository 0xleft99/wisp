// Copyright (C) 2023-2026  Lightpanda (Selecy SAS)
//
// Compact Chrome-shaped Navigator extras used by risk engines (GeeTest, etc.).
// Patterns follow the small puppeteer-extra chrome.app / chrome.runtime
// evasions — implemented natively so we do not ship a stealth script bundle.

const std = @import("std");
const js = @import("../js/js.zig");
const Frame = @import("../Frame.zig");
const Execution = js.Execution;

pub fn registerTypes() []const type {
    return &.{
        UserActivation,
        ServiceWorkerContainer,
        ServiceWorkerRegistration,
        Clipboard,
        CredentialsContainer,
        LockManager,
        Keyboard,
        WebkitStorageQuota,
        Bluetooth,
        USB,
        HID,
        Serial,
        XRSystem,
        WakeLock,
        Presentation,
        MediaCapabilities,
        DevicePosture,
        Ink,
        NavigatorLogin,
        NavigatorManagedData,
        MediaSession,
        Scheduling,
        VirtualKeyboard,
        WindowControlsOverlay,
        CacheStorage,
        Cache,
        DocumentPictureInPicture,
    };
}

pub const UserActivation = struct {
    _pad: bool = false,

    pub fn getHasBeenActive(_: *const UserActivation, frame: *const Frame) bool {
        return frame.window._user_activation_sticky;
    }

    pub fn getIsActive(_: *const UserActivation, frame: *const Frame) bool {
        return frame.window._user_activation_transient;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(UserActivation);
        pub const Meta = struct {
            pub const name = "UserActivation";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const hasBeenActive = bridge.accessor(UserActivation.getHasBeenActive, null, .{});
        pub const isActive = bridge.accessor(UserActivation.getIsActive, null, .{});
    };
};

pub const ServiceWorkerRegistration = struct {
    _pad: bool = false,

    pub fn getActive(_: *const ServiceWorkerRegistration) ?[]const u8 {
        return null;
    }
    pub fn getInstalling(_: *const ServiceWorkerRegistration) ?[]const u8 {
        return null;
    }
    pub fn getWaiting(_: *const ServiceWorkerRegistration) ?[]const u8 {
        return null;
    }
    pub fn getScope(_: *const ServiceWorkerRegistration, frame: *const Frame) []const u8 {
        return frame.window.getOrigin();
    }
    pub fn unregister(_: *ServiceWorkerRegistration, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(true);
    }
    pub fn update(_: *ServiceWorkerRegistration, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise({});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(ServiceWorkerRegistration);
        pub const Meta = struct {
            pub const name = "ServiceWorkerRegistration";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const active = bridge.accessor(ServiceWorkerRegistration.getActive, null, .{ .null_as_undefined = true });
        pub const installing = bridge.accessor(ServiceWorkerRegistration.getInstalling, null, .{ .null_as_undefined = true });
        pub const waiting = bridge.accessor(ServiceWorkerRegistration.getWaiting, null, .{ .null_as_undefined = true });
        pub const scope = bridge.accessor(ServiceWorkerRegistration.getScope, null, .{});
        pub const unregister = bridge.function(ServiceWorkerRegistration.unregister, .{});
        pub const update = bridge.function(ServiceWorkerRegistration.update, .{});
    };
};

pub const ServiceWorkerContainer = struct {
    _pad: bool = false,
    _registration: ?*ServiceWorkerRegistration = null,

    pub fn getController(_: *const ServiceWorkerContainer) ?[]const u8 {
        return null;
    }

    fn registration(self: *ServiceWorkerContainer, exec: *Execution) !*ServiceWorkerRegistration {
        if (self._registration) |reg| return reg;
        const reg = try exec._factory.create(ServiceWorkerRegistration{});
        self._registration = reg;
        return reg;
    }

    pub fn getReady(self: *ServiceWorkerContainer, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(try self.registration(exec));
    }

    pub fn register(self: *ServiceWorkerContainer, _: js.Value, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(try self.registration(exec));
    }

    pub fn getRegistration(self: *ServiceWorkerContainer, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(try self.registration(exec));
    }

    pub fn getRegistrations(self: *ServiceWorkerContainer, exec: *Execution) !js.Promise {
        const reg = try self.registration(exec);
        var list = [_]*ServiceWorkerRegistration{reg};
        const regs: []const *ServiceWorkerRegistration = &list;
        return exec.js.local.?.resolvePromise(regs);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(ServiceWorkerContainer);
        pub const Meta = struct {
            pub const name = "ServiceWorkerContainer";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const controller = bridge.accessor(ServiceWorkerContainer.getController, null, .{ .null_as_undefined = true });
        pub const ready = bridge.accessor(ServiceWorkerContainer.getReady, null, .{});
        pub const register = bridge.function(ServiceWorkerContainer.register, .{});
        pub const getRegistration = bridge.function(ServiceWorkerContainer.getRegistration, .{});
        pub const getRegistrations = bridge.function(ServiceWorkerContainer.getRegistrations, .{});
    };
};

pub const Clipboard = struct {
    _pad: bool = false,

    pub fn writeText(_: *Clipboard, _: []const u8, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise({});
    }

    pub fn readText(_: *Clipboard, exec: *Execution) js.Promise {
        return exec.js.local.?.rejectPromise(.{ .generic_error = "Read permission denied." });
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Clipboard);
        pub const Meta = struct {
            pub const name = "Clipboard";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const writeText = bridge.function(Clipboard.writeText, .{});
        pub const readText = bridge.function(Clipboard.readText, .{});
    };
};

pub const CredentialsContainer = struct {
    _pad: bool = false,

    pub fn get(_: *CredentialsContainer, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(js.Undefined{});
    }
    pub fn create(_: *CredentialsContainer, exec: *Execution) js.Promise {
        return exec.js.local.?.rejectPromise(.{ .generic_error = "NotAllowedError" });
    }
    pub fn store(_: *CredentialsContainer, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(js.Undefined{});
    }
    pub fn preventSilentAccess(_: *CredentialsContainer, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise({});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(CredentialsContainer);
        pub const Meta = struct {
            pub const name = "CredentialsContainer";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const get = bridge.function(CredentialsContainer.get, .{});
        pub const create = bridge.function(CredentialsContainer.create, .{});
        pub const store = bridge.function(CredentialsContainer.store, .{});
        pub const preventSilentAccess = bridge.function(CredentialsContainer.preventSilentAccess, .{});
    };
};

pub const LockManager = struct {
    _pad: bool = false,

    pub fn request(_: *LockManager, _: js.Value, _: ?js.Value, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise({});
    }

    pub fn query(_: *LockManager, exec: *Execution) !js.Promise {
        const empty: []const []const u8 = &.{};
        return exec.js.local.?.resolvePromise(.{
            .pending = empty,
            .held = empty,
        });
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(LockManager);
        pub const Meta = struct {
            pub const name = "LockManager";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const request = bridge.function(LockManager.request, .{});
        pub const query = bridge.function(LockManager.query, .{});
    };
};

pub const Keyboard = struct {
    _pad: bool = false,

    pub fn lock(_: *Keyboard, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise({});
    }
    pub fn unlock(_: *Keyboard) void {}
    pub fn getLayoutMap(_: *Keyboard, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(exec.js.local.?.newArray(0));
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Keyboard);
        pub const Meta = struct {
            pub const name = "Keyboard";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const lock = bridge.function(Keyboard.lock, .{});
        pub const unlock = bridge.function(Keyboard.unlock, .{});
        pub const getLayoutMap = bridge.function(Keyboard.getLayoutMap, .{});
    };
};

// Chrome-only quota API. detectIncognito / Aliyun / Geetest probe this; if it
// is missing they reject with "cannot determine the browser".
pub const WebkitStorageQuota = struct {
    _pad: bool = false,

    pub fn queryUsageAndQuota(_: *WebkitStorageQuota, success: ?js.Function, _: ?js.Function) void {
        const cb = success orelse return;
        // ~120 GiB: typical Chrome temporary quota, well above incognito cuts.
        _ = cb.call(void, .{ @as(f64, 0), @as(f64, 120) * 1024 * 1024 * 1024 }) catch {};
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(WebkitStorageQuota);
        pub const Meta = struct {
            pub const name = "DeprecatedStorageQuota";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
            pub const hide_global = true;
        };
        pub const queryUsageAndQuota = bridge.function(WebkitStorageQuota.queryUsageAndQuota, .{});
    };
};

fn rejectChooser(exec: *Execution) js.Promise {
    return exec.js.local.?.rejectPromise(.{ .generic_error = "User cancelled the requestDevice() chooser." });
}

/// Desktop Chrome exposes these objects. A page only learns that the device
/// picker exists; choosing a device still waits for a user gesture.
pub const Bluetooth = struct {
    _pad: bool = false,

    pub fn getAvailability(_: *Bluetooth, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(true);
    }
    pub fn requestDevice(_: *Bluetooth, exec: *Execution) js.Promise {
        return rejectChooser(exec);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Bluetooth);
        pub const Meta = struct {
            pub const name = "Bluetooth";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
            pub const hide_global = true;
        };
        pub const getAvailability = bridge.function(Bluetooth.getAvailability, .{});
        pub const requestDevice = bridge.function(Bluetooth.requestDevice, .{});
    };
};

pub const USB = struct {
    _pad: bool = false,

    pub fn getDevices(_: *USB, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(exec.js.local.?.newArray(0));
    }
    pub fn requestDevice(_: *USB, exec: *Execution) js.Promise {
        return rejectChooser(exec);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(USB);
        pub const Meta = struct {
            pub const name = "USB";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
            pub const hide_global = true;
        };
        pub const getDevices = bridge.function(USB.getDevices, .{});
        pub const requestDevice = bridge.function(USB.requestDevice, .{});
    };
};

pub const HID = struct {
    _pad: bool = false,

    pub fn getDevices(_: *HID, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(exec.js.local.?.newArray(0));
    }
    pub fn requestDevice(_: *HID, exec: *Execution) js.Promise {
        return rejectChooser(exec);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(HID);
        pub const Meta = struct {
            pub const name = "HID";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
            pub const hide_global = true;
        };
        pub const getDevices = bridge.function(HID.getDevices, .{});
        pub const requestDevice = bridge.function(HID.requestDevice, .{});
    };
};

pub const Serial = struct {
    _pad: bool = false,

    pub fn getPorts(_: *Serial, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(exec.js.local.?.newArray(0));
    }
    pub fn requestPort(_: *Serial, exec: *Execution) js.Promise {
        return rejectChooser(exec);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Serial);
        pub const Meta = struct {
            pub const name = "Serial";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
            pub const hide_global = true;
        };
        pub const getPorts = bridge.function(Serial.getPorts, .{});
        pub const requestPort = bridge.function(Serial.requestPort, .{});
    };
};

pub const XRSystem = struct {
    _pad: bool = false,

    pub fn isSessionSupported(_: *XRSystem, mode: []const u8, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(std.mem.eql(u8, mode, "inline"));
    }
    pub fn requestSession(_: *XRSystem, exec: *Execution) js.Promise {
        return rejectChooser(exec);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(XRSystem);
        pub const Meta = struct {
            pub const name = "XRSystem";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
            pub const hide_global = true;
        };
        pub const isSessionSupported = bridge.function(XRSystem.isSessionSupported, .{});
        pub const requestSession = bridge.function(XRSystem.requestSession, .{});
    };
};

pub const WakeLock = struct {
    _pad: bool = false,

    pub fn request(_: *WakeLock, exec: *Execution) js.Promise {
        return exec.js.local.?.rejectPromise(.{ .generic_error = "NotAllowedError" });
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(WakeLock);
        pub const Meta = struct {
            pub const name = "WakeLock";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
            pub const hide_global = true;
        };
        pub const request = bridge.function(WakeLock.request, .{});
    };
};

const MediaCapabilitiesInfo = struct {
    pub const js_as_object = true;
    supported: bool = true,
    smooth: bool = true,
    powerEfficient: bool = true,
};

pub const MediaCapabilities = struct {
    _pad: bool = false,

    pub fn decodingInfo(_: *MediaCapabilities, _: ?js.Value, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(MediaCapabilitiesInfo{});
    }

    pub fn encodingInfo(_: *MediaCapabilities, _: ?js.Value, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(MediaCapabilitiesInfo{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(MediaCapabilities);
        pub const Meta = struct {
            pub const name = "MediaCapabilities";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const decodingInfo = bridge.function(MediaCapabilities.decodingInfo, .{});
        pub const encodingInfo = bridge.function(MediaCapabilities.encodingInfo, .{});
    };
};

pub const Presentation = struct {
    _pad: bool = false,

    pub fn getDefaultRequest(_: *const Presentation) ?js.Value.Global {
        return null;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Presentation);
        pub const Meta = struct {
            pub const name = "Presentation";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
            pub const hide_global = true;
        };
        pub const defaultRequest = bridge.accessor(Presentation.getDefaultRequest, null, .{});
    };
};

const Box = struct {
    pub const js_as_object = true;
    x: f64 = 0,
    y: f64 = 0,
    width: f64 = 0,
    height: f64 = 0,
    top: f64 = 0,
    right: f64 = 0,
    bottom: f64 = 0,
    left: f64 = 0,
};

/// Chrome on the Yuanbao page exposes these. A missing name is `undefined`
/// and changes the captcha environment.
pub const DevicePosture = struct {
    _pad: bool = false,

    pub fn getType(_: *const DevicePosture) []const u8 {
        return "continuous";
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(DevicePosture);
        pub const Meta = struct {
            pub const name = "DevicePosture";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const @"type" = bridge.accessor(DevicePosture.getType, null, .{});
    };
};

pub const Ink = struct {
    _pad: bool = false,

    pub fn requestPresenter(_: *Ink, exec: *Execution) js.Promise {
        return exec.js.local.?.rejectPromise(.{ .generic_error = "NotAllowedError" });
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Ink);
        pub const Meta = struct {
            pub const name = "Ink";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const requestPresenter = bridge.function(Ink.requestPresenter, .{});
    };
};

pub const NavigatorLogin = struct {
    _pad: bool = false,

    pub fn setStatus(_: *NavigatorLogin, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise({});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(NavigatorLogin);
        pub const Meta = struct {
            pub const name = "NavigatorLogin";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const setStatus = bridge.function(NavigatorLogin.setStatus, .{});
    };
};

pub const NavigatorManagedData = struct {
    _pad: bool = false,

    pub fn getManagedConfiguration(_: *NavigatorManagedData, _: ?js.Value, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(struct {
            pub const js_as_object = true;
        }{});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(NavigatorManagedData);
        pub const Meta = struct {
            pub const name = "NavigatorManagedData";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const getManagedConfiguration = bridge.function(NavigatorManagedData.getManagedConfiguration, .{});
    };
};

pub const MediaSession = struct {
    _pad: bool = false,

    pub fn getPlaybackState(_: *const MediaSession) []const u8 {
        return "none";
    }
    pub fn getMetadata(_: *const MediaSession) ?[]const u8 {
        return null;
    }
    pub fn setActionHandler(_: *MediaSession, _: []const u8, _: ?js.Function) void {}
    pub fn setPositionState(_: *MediaSession, _: ?js.Value) void {}

    pub const JsApi = struct {
        pub const bridge = js.Bridge(MediaSession);
        pub const Meta = struct {
            pub const name = "MediaSession";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const playbackState = bridge.accessor(MediaSession.getPlaybackState, null, .{});
        pub const metadata = bridge.accessor(MediaSession.getMetadata, null, .{ .null_as_undefined = true });
        pub const setActionHandler = bridge.function(MediaSession.setActionHandler, .{});
        pub const setPositionState = bridge.function(MediaSession.setPositionState, .{});
    };
};

pub const Scheduling = struct {
    _pad: bool = false,

    pub fn isInputPending(_: *Scheduling) bool {
        return false;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Scheduling);
        pub const Meta = struct {
            pub const name = "Scheduling";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const isInputPending = bridge.function(Scheduling.isInputPending, .{});
    };
};

pub const VirtualKeyboard = struct {
    _pad: bool = false,

    pub fn getBoundingRect(_: *const VirtualKeyboard) Box {
        return .{};
    }
    pub fn getOverlaysContent(_: *const VirtualKeyboard) bool {
        return false;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(VirtualKeyboard);
        pub const Meta = struct {
            pub const name = "VirtualKeyboard";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const boundingRect = bridge.accessor(VirtualKeyboard.getBoundingRect, null, .{});
        pub const overlaysContent = bridge.accessor(VirtualKeyboard.getOverlaysContent, null, .{});
    };
};

pub const WindowControlsOverlay = struct {
    _pad: bool = false,

    pub fn getVisible(_: *const WindowControlsOverlay) bool {
        return false;
    }
    pub fn getTitlebarAreaRect(_: *WindowControlsOverlay) Box {
        return .{};
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(WindowControlsOverlay);
        pub const Meta = struct {
            pub const name = "WindowControlsOverlay";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const visible = bridge.accessor(WindowControlsOverlay.getVisible, null, .{});
        pub const getTitlebarAreaRect = bridge.function(WindowControlsOverlay.getTitlebarAreaRect, .{});
    };
};

pub const Cache = struct {
    _pad: bool = false,

    pub fn match(_: *Cache, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(js.Undefined{});
    }
    pub fn keys(_: *Cache, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(exec.js.local.?.newArray(0));
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(Cache);
        pub const Meta = struct {
            pub const name = "Cache";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const match = bridge.function(Cache.match, .{});
        pub const keys = bridge.function(Cache.keys, .{});
    };
};

pub const CacheStorage = struct {
    _pad: bool = false,
    _cache: ?*Cache = null,

    fn cache(self: *CacheStorage, exec: *Execution) !*Cache {
        if (self._cache) |item| return item;
        const item = try exec._factory.create(Cache{});
        self._cache = item;
        return item;
    }

    pub fn open(self: *CacheStorage, _: []const u8, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(try self.cache(exec));
    }
    pub fn match(_: *CacheStorage, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(js.Undefined{});
    }
    pub fn has(_: *CacheStorage, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(false);
    }
    pub fn keys(_: *CacheStorage, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(exec.js.local.?.newArray(0));
    }
    pub fn deleteCache(_: *CacheStorage, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(false);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(CacheStorage);
        pub const Meta = struct {
            pub const name = "CacheStorage";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const open = bridge.function(CacheStorage.open, .{});
        pub const match = bridge.function(CacheStorage.match, .{});
        pub const has = bridge.function(CacheStorage.has, .{});
        pub const keys = bridge.function(CacheStorage.keys, .{});
        pub const delete = bridge.function(CacheStorage.deleteCache, .{});
    };
};

pub const DocumentPictureInPicture = struct {
    _pad: bool = false,

    pub fn requestWindow(_: *DocumentPictureInPicture, exec: *Execution) js.Promise {
        return exec.js.local.?.rejectPromise(.{ .generic_error = "NotAllowedError" });
    }
    pub fn getWindow(_: *const DocumentPictureInPicture) ?[]const u8 {
        return null;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(DocumentPictureInPicture);
        pub const Meta = struct {
            pub const name = "DocumentPictureInPicture";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const requestWindow = bridge.function(DocumentPictureInPicture.requestWindow, .{});
        pub const window = bridge.accessor(DocumentPictureInPicture.getWindow, null, .{ .null_as_undefined = true });
    };
};
