// Copyright (C) 2023-2025  Lightpanda (Selecy SAS)
//
// Francis Bouvier <francis@lightpanda.io>
// Pierre Tachoire <pierre@lightpanda.io>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as
// published by the Free Software Foundation, either version 3 of the
// License, or (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

const std = @import("std");
const builtin = @import("builtin");

const js = @import("../js/js.zig");
const Frame = @import("../Frame.zig");
const fingerprint = @import("../fingerprint.zig");
const sdk_trace = @import("../sdk_trace.zig");
const Execution = js.Execution;

const default_languages = [_][]const u8{ "en-US", "en" };

const PluginArray = @import("PluginArray.zig");
const MimeTypeArray = @import("PluginArray.zig").MimeTypeArray;
const Permissions = @import("Permissions.zig");
const ModelContext = @import("ModelContext.zig");
const StorageManager = @import("StorageManager.zig");
const NavigatorUAData = @import("NavigatorUAData.zig");
const Geolocation = @import("geolocation/Geolocation.zig");
const chrome_env = @import("chrome_env.zig");
const EventTarget = @import("EventTarget.zig");

pub fn registerTypes() []const type {
    return &.{ Navigator, NetworkInformation, BatteryManager, MediaDevices, MediaDeviceInfo, GPU, GPUAdapter, GPUDevice, GPUSupportedFeatures, WGSLLanguageFeatures, FeatureIter };
}

const Navigator = @This();

comptime {
    // An inline child at offset 0 has the same address as the Navigator.
    // A lazy pointer may sit there; that does not publish a second object.
    for ([_][]const u8{ "_plugins", "_mime_types", "_permissions", "_storage", "_ua_data", "_connection", "_media_devices", "_gpu", "_user_activation", "_clipboard", "_credentials", "_locks", "_keyboard", "_webkit_storage", "_bluetooth", "_usb", "_hid", "_serial", "_xr", "_wake_lock", "_presentation", "_media_capabilities", "_device_posture", "_ink", "_login", "_managed", "_media_session", "_scheduling", "_virtual_keyboard", "_window_controls_overlay" }) |name| {
        if (@offsetOf(Navigator, name) == 0) @compileError(name ++ " aliases the Navigator");
    }
}

// Keep all JS-visible children at distinct addresses.
_identity_anchor: u8 align(16) = 0,
_plugins: PluginArray = .{},
_mime_types: MimeTypeArray = .{},
_permissions: Permissions = .{},
_geolocation: ?*Geolocation = null,
_plugin_items: [5]?*PluginArray.Plugin = .{null} ** 5,
_mime_items: [2]?*PluginArray.MimeType = .{null} ** 2,
_storage: StorageManager = .{},
_ua_data: NavigatorUAData = .{},
_connection: ?*NetworkInformation = null,
_battery: ?*BatteryManager = null,
_media_devices: MediaDevices = .{},
_gpu: GPU = .{},
_user_activation: chrome_env.UserActivation = .{},
_clipboard: chrome_env.Clipboard = .{},
_credentials: chrome_env.CredentialsContainer = .{},
_locks: chrome_env.LockManager = .{},
_keyboard: chrome_env.Keyboard = .{},
_webkit_storage: chrome_env.WebkitStorageQuota = .{},
_bluetooth: chrome_env.Bluetooth = .{},
_usb: chrome_env.USB = .{},
_hid: chrome_env.HID = .{},
_serial: chrome_env.Serial = .{},
_xr: chrome_env.XRSystem = .{},
_wake_lock: chrome_env.WakeLock = .{},
_presentation: chrome_env.Presentation = .{},
_media_capabilities: chrome_env.MediaCapabilities = .{},
_device_posture: chrome_env.DevicePosture = .{},
_ink: chrome_env.Ink = .{},
_login: chrome_env.NavigatorLogin = .{},
_managed: chrome_env.NavigatorManagedData = .{},
_media_session: chrome_env.MediaSession = .{},
_scheduling: chrome_env.Scheduling = .{},
_virtual_keyboard: chrome_env.VirtualKeyboard = .{},
_window_controls_overlay: chrome_env.WindowControlsOverlay = .{},
_languages: ?js.Value.Global = null,

pub const init: Navigator = .{};

pub fn getServiceWorker(_: *Navigator, exec: *const Execution) !?*@import("ServiceWorkerContainer.zig") {
    return switch (exec.js.global) {
        .frame => |frame| @import("ServiceWorkerContainer.zig").forFrame(frame),
        .worker => null,
    };
}

pub fn getUserAgent(_: *const Navigator, exec: *const Execution) []const u8 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.str(.user_agent)) |ua| break :blk ua;
        }
        break :blk exec.session.browser.http_client.getUserAgent();
    };
    return sdk_trace.tapStr("navigator.userAgent", v);
}

pub fn languageList() []const []const u8 {
    if (fingerprint.get()) |snap| {
        const langs = snap.languages();
        if (langs.len > 0) return langs;
    }
    return &default_languages;
}

pub fn getLanguages(_: *const Navigator) []const []const u8 {
    return languageList();
}

pub fn getLanguagesCached(self: *Navigator, exec: *Execution) !js.Value.Global {
    if (self._languages) |cached| return cached;
    const langs = languageList();
    var arr = exec.js.local.?.newArray(@intCast(langs.len));
    for (langs, 0..) |lang, i| {
        _ = try arr.set(@intCast(i), lang, .{});
    }
    const persisted = try arr.toValue().persist();
    self._languages = persisted;
    var buf: [128]u8 = undefined;
    var n: usize = 0;
    for (langs, 0..) |lang, i| {
        if (i > 0 and n < buf.len) {
            buf[n] = ',';
            n += 1;
        }
        const take = @min(lang.len, buf.len - n);
        @memcpy(buf[n..][0..take], lang[0..take]);
        n += take;
    }
    sdk_trace.noteEnv("navigator.languages", .get, null, buf[0..n], .window);
    return persisted;
}

pub fn getConnection(self: *Navigator, exec: *Execution) !*NetworkInformation {
    sdk_trace.tapCall("navigator.connection", "", "");
    if (self._connection) |connection| return connection;
    const connection = try NetworkInformation.init(exec);
    self._connection = connection;
    return connection;
}

pub fn getBattery(self: *Navigator, exec: *Execution) !js.Promise {
    sdk_trace.tapCall("navigator.getBattery", "", "");
    if (self._battery == null) {
        self._battery = try BatteryManager.init(exec);
    }
    return exec.js.local.?.resolvePromise(self._battery.?);
}

pub fn getMediaDevices(self: *Navigator) *MediaDevices {
    sdk_trace.tapCall("navigator.mediaDevices", "", "");
    return &self._media_devices;
}

pub fn getBluetooth(self: *Navigator) *chrome_env.Bluetooth {
    return &self._bluetooth;
}
pub fn getUsb(self: *Navigator) *chrome_env.USB {
    return &self._usb;
}
pub fn getHid(self: *Navigator) *chrome_env.HID {
    return &self._hid;
}
pub fn getSerial(self: *Navigator) *chrome_env.Serial {
    return &self._serial;
}
pub fn getXr(self: *Navigator) *chrome_env.XRSystem {
    return &self._xr;
}
pub fn getWakeLock(self: *Navigator) *chrome_env.WakeLock {
    return &self._wake_lock;
}
pub fn getPresentation(self: *Navigator) *chrome_env.Presentation {
    return &self._presentation;
}
pub fn getMediaCapabilities(self: *Navigator) *chrome_env.MediaCapabilities {
    return &self._media_capabilities;
}
pub fn getDevicePosture(self: *Navigator) *chrome_env.DevicePosture {
    return &self._device_posture;
}
pub fn getInk(self: *Navigator) *chrome_env.Ink {
    return &self._ink;
}
pub fn getLogin(self: *Navigator) *chrome_env.NavigatorLogin {
    return &self._login;
}
pub fn getManaged(self: *Navigator) *chrome_env.NavigatorManagedData {
    return &self._managed;
}
pub fn getMediaSession(self: *Navigator) *chrome_env.MediaSession {
    return &self._media_session;
}
pub fn getScheduling(self: *Navigator) *chrome_env.Scheduling {
    return &self._scheduling;
}
pub fn getVirtualKeyboard(self: *Navigator) *chrome_env.VirtualKeyboard {
    return &self._virtual_keyboard;
}
pub fn getWindowControlsOverlay(self: *Navigator) *chrome_env.WindowControlsOverlay {
    return &self._window_controls_overlay;
}
pub fn requestMIDIAccess(_: *Navigator, _: ?js.Value, exec: *Execution) !js.Promise {
    return exec.js.local.?.rejectPromise(.{ .generic_error = "SecurityError" });
}

pub fn getGpu(self: *Navigator) *GPU {
    sdk_trace.tapCall("navigator.gpu", "", "");
    return &self._gpu;
}

pub fn getUserActivation(self: *Navigator) *chrome_env.UserActivation {
    return &self._user_activation;
}

pub fn getClipboard(self: *Navigator) *chrome_env.Clipboard {
    return &self._clipboard;
}

pub fn getCredentials(self: *Navigator) *chrome_env.CredentialsContainer {
    return &self._credentials;
}

pub fn getLocks(self: *Navigator) *chrome_env.LockManager {
    return &self._locks;
}

pub fn getKeyboard(self: *Navigator) *chrome_env.Keyboard {
    return &self._keyboard;
}

pub fn getGamepads(_: *const Navigator, exec: *Execution) js.Value {
    return exec.js.local.?.newArray(4).toValue();
}

pub fn vibrate(_: *const Navigator, _: js.Value) bool {
    return true;
}

pub fn getDoNotTrack(_: *const Navigator) ?[]const u8 {
    if (fingerprint.get()) |snap| {
        if (snap.str(.do_not_track)) |dnt| {
            return if (dnt.len == 0) null else dnt;
        }
    }
    return null;
}

pub fn getAppName(_: *const Navigator) []const u8 {
    if (fingerprint.get()) |snap| {
        if (snap.str(.app_name)) |v| return v;
    }
    return "Netscape";
}

pub fn getAppCodeName(_: *const Navigator) []const u8 {
    if (fingerprint.get()) |snap| {
        if (snap.str(.app_code_name)) |v| return v;
    }
    return "Mozilla";
}

pub fn getAppVersion(_: *const Navigator) []const u8 {
    if (fingerprint.get()) |snap| {
        if (snap.str(.app_version)) |v| return v;
    }
    return "1.0";
}

pub fn getLanguage(_: *const Navigator) []const u8 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.str(.language)) |s| break :blk s;
        }
        break :blk "en-US";
    };
    return sdk_trace.tapStr("navigator.language", v);
}

pub fn getOnLine(_: *const Navigator) bool {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.boolVal(.on_line)) |b| break :blk b;
        }
        break :blk true;
    };
    return sdk_trace.tapBool("navigator.onLine", v);
}

pub fn getCookieEnabled(_: *const Navigator) bool {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.boolVal(.cookie_enabled)) |b| break :blk b;
        }
        break :blk true;
    };
    return sdk_trace.tapBool("navigator.cookieEnabled", v);
}

pub fn getHardwareConcurrency(_: *const Navigator) u32 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.u32Val(.hardware_concurrency)) |n| break :blk n;
        }
        break :blk 4;
    };
    return sdk_trace.tapU32("navigator.hardwareConcurrency", v);
}

pub fn getDeviceMemory(_: *const Navigator) f64 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.f64Val(.device_memory)) |n| break :blk n;
        }
        break :blk 8.0;
    };
    return sdk_trace.tapF64("navigator.deviceMemory", v);
}

pub fn getMaxTouchPoints(_: *const Navigator) u32 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.u32Val(.max_touch_points)) |n| break :blk n;
        }
        break :blk 0;
    };
    return sdk_trace.tapU32("navigator.maxTouchPoints", v);
}

pub fn getVendor(_: *const Navigator) []const u8 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.str(.vendor)) |s| break :blk s;
        }
        break :blk "";
    };
    return sdk_trace.tapStr("navigator.vendor", v);
}

pub fn getProduct(_: *const Navigator) []const u8 {
    if (fingerprint.get()) |snap| {
        if (snap.str(.product)) |v| return v;
    }
    return "Gecko";
}

pub fn getWebdriver(_: *const Navigator) bool {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.boolVal(.webdriver)) |b| break :blk b;
        }
        break :blk false;
    };
    return sdk_trace.tapBool("navigator.webdriver", v);
}

// Default to false: per https://w3c.github.io/gpc/#javascript-property the
// signal reflects an explicit user preference, and none is configured here.
// Firefox defaults to false; Chrome doesn't expose the property. Returning
// true made GPC-compliant consent managers treat every page load as "reject
// tracking" and skip their consent UI entirely.
pub fn getGlobalPrivacyControl(_: *const Navigator) bool {
    if (fingerprint.get()) |snap| {
        if (snap.boolVal(.global_privacy_control)) |v| return v;
    }
    return false;
}

pub fn getPlatform(_: *const Navigator) []const u8 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.str(.platform)) |s| break :blk s;
        }
        break :blk switch (builtin.os.tag) {
            .macos => "MacIntel",
            .windows => "Win32",
            .linux => "Linux x86_64",
            .freebsd => "FreeBSD",
            else => "Unknown",
        };
    };
    return sdk_trace.tapStr("navigator.platform", v);
}

/// Returns whether Java is enabled (always false)
pub fn javaEnabled(_: *const Navigator) bool {
    return false;
}

/// Noop, signal that the data was successfully queued
pub fn sendBeacon(_: *const Navigator, url: js.Value, data: ?js.Value) bool {
    _ = url;
    _ = data;
    return true;
}

pub fn getPlugins(self: *Navigator) *PluginArray {
    sdk_trace.tapCall("navigator.plugins", "", "");
    return &self._plugins;
}

pub fn getMimeTypes(self: *Navigator) *MimeTypeArray {
    sdk_trace.tapCall("navigator.mimeTypes", "", "");
    return &self._mime_types;
}

pub fn getPdfViewerEnabled(_: *const Navigator) bool {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.boolVal(.pdf_viewer_enabled)) |b| break :blk b;
        }
        break :blk true;
    };
    return sdk_trace.tapBool("navigator.pdfViewerEnabled", v);
}

pub fn getVendorSub(_: *const Navigator) []const u8 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.str(.vendor_sub)) |s| break :blk s;
        }
        break :blk "";
    };
    return sdk_trace.tapStr("navigator.vendorSub", v);
}

pub fn getProductSub(_: *const Navigator) []const u8 {
    const v = blk: {
        if (fingerprint.get()) |snap| {
            if (snap.str(.product_sub)) |s| break :blk s;
        }
        break :blk "";
    };
    return sdk_trace.tapStr("navigator.productSub", v);
}

pub fn getPermissions(self: *Navigator) *Permissions {
    return &self._permissions;
}

pub fn getGeolocation(self: *Navigator, exec: *Execution) !*Geolocation {
    if (self._geolocation) |g| {
        return g;
    }
    const g = try exec._factory.create(Geolocation{});
    self._geolocation = g;
    return g;
}

pub fn getStorage(self: *Navigator) *StorageManager {
    return &self._storage;
}

pub fn getWebkitStorage(self: *Navigator) *chrome_env.WebkitStorageQuota {
    return &self._webkit_storage;
}

pub fn getUserAgentData(self: *Navigator) *NavigatorUAData {
    sdk_trace.tapCall("navigator.userAgentData", "", "");
    return &self._ua_data;
}

pub fn canShare(_: *const Navigator, _: ?js.Value) bool {
    return true;
}

pub fn share(_: *const Navigator, _: ?js.Value, exec: *Execution) js.Promise {
    return exec.js.local.?.rejectPromise(.{ .generic_error = "NotAllowedError" });
}

pub fn setAppBadge(_: *const Navigator, _: ?u32, exec: *Execution) !js.Promise {
    return exec.js.local.?.resolvePromise({});
}

pub fn clearAppBadge(_: *const Navigator, exec: *Execution) !js.Promise {
    return exec.js.local.?.resolvePromise({});
}

pub fn getModelContext(_: *const Navigator, frame: *Frame) *ModelContext {
    return &frame.window._model_context;
}

pub fn registerProtocolHandler(_: *const Navigator, scheme: []const u8, url: [:0]const u8, frame: *const Frame) !void {
    try validateProtocolHandlerScheme(scheme);
    try validateProtocolHandlerURL(url, frame);
}
pub fn unregisterProtocolHandler(_: *const Navigator, scheme: []const u8, url: [:0]const u8, frame: *const Frame) !void {
    try validateProtocolHandlerScheme(scheme);
    try validateProtocolHandlerURL(url, frame);
}

fn validateProtocolHandlerScheme(scheme: []const u8) !void {
    const allowed = std.StaticStringMap(void).initComptime(.{
        .{ "bitcoin", {} },
        .{ "cabal", {} },
        .{ "dat", {} },
        .{ "did", {} },
        .{ "dweb", {} },
        .{ "ethereum", .{} },
        .{ "ftp", {} },
        .{ "ftps", {} },
        .{ "geo", {} },
        .{ "im", {} },
        .{ "ipfs", {} },
        .{ "ipns", .{} },
        .{ "irc", {} },
        .{ "ircs", {} },
        .{ "hyper", {} },
        .{ "magnet", {} },
        .{ "mailto", {} },
        .{ "matrix", {} },
        .{ "mms", {} },
        .{ "news", {} },
        .{ "nntp", {} },
        .{ "openpgp4fpr", {} },
        .{ "sftp", {} },
        .{ "sip", {} },
        .{ "sms", {} },
        .{ "smsto", {} },
        .{ "ssb", {} },
        .{ "ssh", {} },
        .{ "tel", {} },
        .{ "urn", {} },
        .{ "webcal", {} },
        .{ "wtai", {} },
        .{ "xmpp", {} },
    });
    if (allowed.has(scheme)) {
        return;
    }

    if (scheme.len < 5 or !std.mem.startsWith(u8, scheme, "web+")) {
        return error.SecurityError;
    }
    for (scheme[4..]) |b| {
        if (std.ascii.isLower(b) == false) {
            return error.SecurityError;
        }
    }
}

fn validateProtocolHandlerURL(url: [:0]const u8, frame: *const Frame) !void {
    if (std.mem.indexOf(u8, url, "%s") == null) {
        return error.SyntaxError;
    }
    if (frame.isSameOrigin(url) == false) {
        return error.SyntaxError;
    }
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(Navigator);

    pub const Meta = struct {
        pub const name = "Navigator";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };

    pub const serviceWorker = bridge.accessor(Navigator.getServiceWorker, null, .{ .null_as_undefined = true });
    pub const userAgent = bridge.accessor(Navigator.getUserAgent, null, .{});
    pub const appName = bridge.accessor(Navigator.getAppName, null, .{});
    pub const appCodeName = bridge.accessor(Navigator.getAppCodeName, null, .{});
    pub const appVersion = bridge.accessor(Navigator.getAppVersion, null, .{});
    pub const platform = bridge.accessor(Navigator.getPlatform, null, .{});
    pub const language = bridge.accessor(Navigator.getLanguage, null, .{});
    pub const languages = bridge.accessor(Navigator.getLanguagesCached, null, .{});
    pub const connection = bridge.accessor(Navigator.getConnection, null, .{});
    pub const getBattery = bridge.function(Navigator.getBattery, .{});
    pub const mediaDevices = bridge.accessor(Navigator.getMediaDevices, null, .{});
    pub const gpu = bridge.accessor(Navigator.getGpu, null, .{});
    pub const userActivation = bridge.accessor(Navigator.getUserActivation, null, .{});
    pub const clipboard = bridge.accessor(Navigator.getClipboard, null, .{});
    pub const credentials = bridge.accessor(Navigator.getCredentials, null, .{});
    pub const locks = bridge.accessor(Navigator.getLocks, null, .{});
    pub const keyboard = bridge.accessor(Navigator.getKeyboard, null, .{});
    pub const bluetooth = bridge.accessor(Navigator.getBluetooth, null, .{});
    pub const usb = bridge.accessor(Navigator.getUsb, null, .{});
    pub const hid = bridge.accessor(Navigator.getHid, null, .{});
    pub const serial = bridge.accessor(Navigator.getSerial, null, .{});
    pub const xr = bridge.accessor(Navigator.getXr, null, .{});
    pub const wakeLock = bridge.accessor(Navigator.getWakeLock, null, .{});
    pub const presentation = bridge.accessor(Navigator.getPresentation, null, .{});
    pub const mediaCapabilities = bridge.accessor(Navigator.getMediaCapabilities, null, .{});
    pub const devicePosture = bridge.accessor(Navigator.getDevicePosture, null, .{});
    pub const ink = bridge.accessor(Navigator.getInk, null, .{});
    pub const login = bridge.accessor(Navigator.getLogin, null, .{});
    pub const managed = bridge.accessor(Navigator.getManaged, null, .{});
    pub const mediaSession = bridge.accessor(Navigator.getMediaSession, null, .{});
    pub const scheduling = bridge.accessor(Navigator.getScheduling, null, .{});
    pub const virtualKeyboard = bridge.accessor(Navigator.getVirtualKeyboard, null, .{});
    pub const windowControlsOverlay = bridge.accessor(Navigator.getWindowControlsOverlay, null, .{});
    pub const requestMIDIAccess = bridge.function(Navigator.requestMIDIAccess, .{});
    pub const getGamepads = bridge.function(Navigator.getGamepads, .{});
    pub const vibrate = bridge.function(Navigator.vibrate, .{});
    pub const onLine = bridge.accessor(Navigator.getOnLine, null, .{});
    pub const cookieEnabled = bridge.accessor(Navigator.getCookieEnabled, null, .{});
    pub const hardwareConcurrency = bridge.accessor(Navigator.getHardwareConcurrency, null, .{});
    pub const deviceMemory = bridge.accessor(Navigator.getDeviceMemory, null, .{});
    pub const maxTouchPoints = bridge.accessor(Navigator.getMaxTouchPoints, null, .{});
    pub const vendor = bridge.accessor(Navigator.getVendor, null, .{});
    pub const product = bridge.accessor(Navigator.getProduct, null, .{});
    pub const webdriver = bridge.accessor(Navigator.getWebdriver, null, .{});
    pub const doNotTrack = bridge.accessor(Navigator.getDoNotTrack, null, .{});
    pub const globalPrivacyControl = bridge.accessor(Navigator.getGlobalPrivacyControl, null, .{});

    pub const javaEnabled = bridge.function(Navigator.javaEnabled, .{});
    pub const sendBeacon = bridge.function(Navigator.sendBeacon, .{});
    pub const permissions = bridge.accessor(Navigator.getPermissions, null, .{});
    pub const storage = bridge.accessor(Navigator.getStorage, null, .{});
    pub const userAgentData = bridge.accessor(Navigator.getUserAgentData, null, .{});
    pub const plugins = bridge.accessor(Navigator.getPlugins, null, .{});
    pub const mimeTypes = bridge.accessor(Navigator.getMimeTypes, null, .{});
    pub const pdfViewerEnabled = bridge.accessor(Navigator.getPdfViewerEnabled, null, .{});
    pub const vendorSub = bridge.accessor(Navigator.getVendorSub, null, .{});
    pub const productSub = bridge.accessor(Navigator.getProductSub, null, .{});
    pub const geolocation = bridge.accessor(Navigator.getGeolocation, null, .{});
    pub const modelContext = bridge.accessor(Navigator.getModelContext, null, .{});
    pub const registerProtocolHandler = bridge.function(Navigator.registerProtocolHandler, .{});
    pub const unregisterProtocolHandler = bridge.function(Navigator.unregisterProtocolHandler, .{});
    pub const canShare = bridge.function(Navigator.canShare, .{});
    pub const share = bridge.function(Navigator.share, .{});
    pub const setAppBadge = bridge.function(Navigator.setAppBadge, .{});
    pub const clearAppBadge = bridge.function(Navigator.clearAppBadge, .{});
    pub const webkitTemporaryStorage = bridge.accessor(Navigator.getWebkitStorage, null, .{});
    pub const webkitPersistentStorage = bridge.accessor(Navigator.getWebkitStorage, null, .{});
};

const MediaDeviceInfo = struct {
    _kind: []const u8,
    _id: [64]u8 = [_]u8{0} ** 64,
    _id_len: u8 = 0,
    _group: [64]u8 = [_]u8{0} ** 64,
    _group_len: u8 = 0,

    pub fn getDeviceId(self: *const MediaDeviceInfo) []const u8 {
        if (self._id_len == 0) return "";
        return self._id[0..self._id_len];
    }
    pub fn getKind(self: *const MediaDeviceInfo) []const u8 {
        return self._kind;
    }
    pub fn getLabel(_: *const MediaDeviceInfo) []const u8 {
        return "";
    }
    pub fn getGroupId(self: *const MediaDeviceInfo) []const u8 {
        if (self._group_len == 0) return "";
        return self._group[0..self._group_len];
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(MediaDeviceInfo);
        pub const Meta = struct {
            pub const name = "MediaDeviceInfo";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const deviceId = bridge.accessor(MediaDeviceInfo.getDeviceId, null, .{});
        pub const kind = bridge.accessor(MediaDeviceInfo.getKind, null, .{});
        pub const label = bridge.accessor(MediaDeviceInfo.getLabel, null, .{});
        pub const groupId = bridge.accessor(MediaDeviceInfo.getGroupId, null, .{});
    };
};

const GPUDevice = struct {
    _pad: u64 = 0,

    pub const JsApi = struct {
        pub const bridge = js.Bridge(GPUDevice);
        pub const Meta = struct {
            pub const name = "GPUDevice";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
    };
};

const GPUAdapterInfo = struct {
    vendor: []const u8 = "",
    architecture: []const u8 = "",
    device: []const u8 = "",
    description: []const u8 = "",
    subgroupMinSize: u32 = 32,
    subgroupMaxSize: u32 = 128,
    isFallbackAdapter: bool = false,
};

const GPUSupportedLimits = struct {
    maxTextureDimension1D: u32 = 16384,
    maxTextureDimension2D: u32 = 16384,
    maxTextureDimension3D: u32 = 2048,
    maxTextureArrayLayers: u32 = 2048,
    maxBindGroups: u32 = 4,
    maxBindGroupsPlusVertexBuffers: u32 = 24,
    maxBindingsPerBindGroup: u32 = 1000,
    maxDynamicUniformBuffersPerPipelineLayout: u32 = 8,
    maxDynamicStorageBuffersPerPipelineLayout: u32 = 4,
    maxSampledTexturesPerShaderStage: u32 = 16,
    maxSamplersPerShaderStage: u32 = 16,
    maxStorageBuffersPerShaderStage: u32 = 8,
    maxStorageTexturesPerShaderStage: u32 = 8,
    maxUniformBuffersPerShaderStage: u32 = 12,
    maxUniformBufferBindingSize: u32 = 65536,
    maxStorageBufferBindingSize: u32 = 2147483644,
    minUniformBufferOffsetAlignment: u32 = 256,
    minStorageBufferOffsetAlignment: u32 = 256,
    maxVertexBuffers: u32 = 8,
    maxBufferSize: u32 = 2147483648,
    maxVertexAttributes: u32 = 30,
    maxVertexBufferArrayStride: u32 = 2048,
    maxInterStageShaderVariables: u32 = 16,
    maxColorAttachments: u32 = 8,
    maxColorAttachmentBytesPerSample: u32 = 128,
    maxComputeWorkgroupStorageSize: u32 = 32768,
    maxComputeInvocationsPerWorkgroup: u32 = 1024,
    maxComputeWorkgroupSizeX: u32 = 1024,
    maxComputeWorkgroupSizeY: u32 = 1024,
    maxComputeWorkgroupSizeZ: u32 = 64,
    maxComputeWorkgroupsPerDimension: u32 = 65535,
};

const gpu_features = [_][]const u8{
    "core-features-and-limits",
    "depth-clip-control",
    "depth32float-stencil8",
    "texture-compression-bc",
    "texture-compression-bc-sliced-3d",
    "timestamp-query",
    "indirect-first-instance",
    "shader-f16",
    "rg11b10ufloat-renderable",
    "bgra8unorm-storage",
    "float32-filterable",
    "float32-blendable",
    "clip-distances",
    "dual-source-blending",
    "subgroups",
    "texture-formats-tier1",
    "primitive-index",
};

const wgsl_features = [_][]const u8{
    "packed_4x8_integer_dot_product",
    "subgroup_uniformity",
    "immediate_address_space",
    "linear_indexing",
    "subgroup_id",
    "readonly_and_readwrite_storage_textures",
    "unrestricted_pointer_parameters",
    "buffer_view",
    "pointer_composite_access",
    "texture_and_sampler_let",
    "texture_formats_tier1",
    "uniform_buffer_standard_layout",
};

const FeatureIter = struct {
    items: []const []const u8,
    index: u32 = 0,

    const Result = struct {
        done: bool,
        value: ?[]const u8,
    };

    pub fn init(items: []const []const u8, exec: *Execution) !*FeatureIter {
        return exec._factory.create(FeatureIter{ .items = items });
    }

    pub fn next(self: *FeatureIter) Result {
        if (self.index >= self.items.len) return .{ .done = true, .value = null };
        const value = self.items[self.index];
        self.index += 1;
        return .{ .done = false, .value = value };
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(FeatureIter);
        pub const Meta = struct {
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const next = bridge.function(FeatureIter.next, .{ .null_as_undefined = true });
        pub const symbol_iterator = bridge.iterator(FeatureIter, .{});
    };
};

fn featureHas(items: []const []const u8, name: []const u8) bool {
    for (items) |item| {
        if (std.mem.eql(u8, item, name)) return true;
    }
    return false;
}

fn featureForEach(items: []const []const u8, set: anytype, cb_: js.Function, js_this_: ?js.Object) !void {
    const cb = if (js_this_) |js_this| try cb_.withThis(js_this) else cb_;
    for (items) |name| {
        var caught: js.TryCatch.Caught = .{};
        cb.tryCall(void, .{ name, name, set }, &caught) catch {};
    }
}

const GPUSupportedFeatures = struct {
    _pad: u64 = 0,

    pub fn has(_: *const GPUSupportedFeatures, name: []const u8) bool {
        sdk_trace.tapCall("gpu.feature", "", name);
        return featureHas(&gpu_features, name);
    }

    pub fn getSize(_: *const GPUSupportedFeatures) u32 {
        return gpu_features.len;
    }

    pub fn values(_: *const GPUSupportedFeatures, exec: *Execution) !*FeatureIter {
        return FeatureIter.init(&gpu_features, exec);
    }

    pub fn forEach(self: *GPUSupportedFeatures, cb_: js.Function, js_this_: ?js.Object) !void {
        try featureForEach(&gpu_features, self, cb_, js_this_);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(GPUSupportedFeatures);
        pub const Meta = struct {
            pub const name = "GPUSupportedFeatures";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const has = bridge.function(GPUSupportedFeatures.has, .{});
        pub const size = bridge.accessor(GPUSupportedFeatures.getSize, null, .{});
        pub const values = bridge.function(GPUSupportedFeatures.values, .{});
        pub const keys = bridge.function(GPUSupportedFeatures.values, .{});
        pub const forEach = bridge.function(GPUSupportedFeatures.forEach, .{});
        pub const symbol_iterator = bridge.iterator(GPUSupportedFeatures.values, .{});
    };
};

const WGSLLanguageFeatures = struct {
    _pad: u64 = 0,

    pub fn has(_: *const WGSLLanguageFeatures, name: []const u8) bool {
        return featureHas(&wgsl_features, name);
    }

    pub fn getSize(_: *const WGSLLanguageFeatures) u32 {
        return wgsl_features.len;
    }

    pub fn values(_: *const WGSLLanguageFeatures, exec: *Execution) !*FeatureIter {
        return FeatureIter.init(&wgsl_features, exec);
    }

    pub fn forEach(self: *WGSLLanguageFeatures, cb_: js.Function, js_this_: ?js.Object) !void {
        try featureForEach(&wgsl_features, self, cb_, js_this_);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(WGSLLanguageFeatures);
        pub const Meta = struct {
            pub const name = "WGSLLanguageFeatures";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const has = bridge.function(WGSLLanguageFeatures.has, .{});
        pub const size = bridge.accessor(WGSLLanguageFeatures.getSize, null, .{});
        pub const values = bridge.function(WGSLLanguageFeatures.values, .{});
        pub const keys = bridge.function(WGSLLanguageFeatures.values, .{});
        pub const forEach = bridge.function(WGSLLanguageFeatures.forEach, .{});
        pub const symbol_iterator = bridge.iterator(WGSLLanguageFeatures.values, .{});
    };
};

const GPUAdapter = struct {
    _pad: u64 = 0,
    _features: GPUSupportedFeatures = .{},

    pub fn getFeatures(self: *GPUAdapter) *GPUSupportedFeatures {
        return &self._features;
    }

    pub fn getInfo(_: *GPUAdapter) GPUAdapterInfo {
        return gpuAdapterInfo();
    }

    pub fn getLimits(_: *GPUAdapter) GPUSupportedLimits {
        return .{};
    }

    pub fn getIsFallback(_: *GPUAdapter) bool {
        return gpuAdapterInfo().isFallbackAdapter;
    }

    pub fn requestDevice(_: *GPUAdapter, exec: *Execution) !js.Promise {
        const device = try exec._factory.create(GPUDevice{});
        return exec.js.local.?.resolvePromise(device);
    }

    pub fn requestAdapterInfo(_: *GPUAdapter, exec: *Execution) !js.Promise {
        return exec.js.local.?.resolvePromise(gpuAdapterInfo());
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(GPUAdapter);
        pub const Meta = struct {
            pub const name = "GPUAdapter";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const features = bridge.accessor(GPUAdapter.getFeatures, null, .{});
        pub const info = bridge.accessor(GPUAdapter.getInfo, null, .{});
        pub const limits = bridge.accessor(GPUAdapter.getLimits, null, .{});
        pub const isFallbackAdapter = bridge.accessor(GPUAdapter.getIsFallback, null, .{});
        pub const requestDevice = bridge.function(GPUAdapter.requestDevice, .{});
        pub const requestAdapterInfo = bridge.function(GPUAdapter.requestAdapterInfo, .{});
    };
};

pub const GPU = struct {
    _pad: u64 = 0,
    _wgsl: WGSLLanguageFeatures = .{},

    pub fn getPreferredCanvasFormat(_: *const GPU) []const u8 {
        return "bgra8unorm";
    }

    pub fn getWgsl(self: *GPU) *WGSLLanguageFeatures {
        return &self._wgsl;
    }

    pub fn requestAdapter(_: *GPU, exec: *Execution) !js.Promise {
        const info = gpuAdapterInfo();
        var buf: [48]u8 = undefined;
        const detail = std.fmt.bufPrint(&buf, "{s}|{s}", .{ info.vendor, info.description }) catch info.vendor;
        sdk_trace.tapCall("gpu.adapter", "", detail);
        const adapter = try exec._factory.create(GPUAdapter{});
        return exec.js.local.?.resolvePromise(adapter);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(GPU);
        pub const Meta = struct {
            pub const name = "GPU";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const requestAdapter = bridge.function(GPU.requestAdapter, .{});
        pub const getPreferredCanvasFormat = bridge.function(GPU.getPreferredCanvasFormat, .{});
        pub const wgslLanguageFeatures = bridge.accessor(GPU.getWgsl, null, .{});
    };
};

fn gpuAdapterInfo() GPUAdapterInfo {
    const renderer = gpuRenderer();
    const description = gpuDescription(renderer);
    const fallback = std.mem.indexOf(u8, renderer, "SwiftShader") != null or
        std.mem.indexOf(u8, renderer, "llvmpipe") != null or
        std.mem.indexOf(u8, renderer, "Basic Render") != null;
    const vendor = gpuVendor(description, renderer);
    const subgroup_min: u32 = if (std.mem.eql(u8, vendor, "nvidia") or std.mem.eql(u8, vendor, "amd")) 32 else 8;
    const subgroup_max: u32 = if (std.mem.eql(u8, vendor, "intel")) 32 else 128;
    return .{
        .vendor = vendor,
        .architecture = if (fallback) "swiftshader" else "",
        .device = "",
        .description = description,
        .subgroupMinSize = if (fallback) 4 else subgroup_min,
        .subgroupMaxSize = subgroup_max,
        .isFallbackAdapter = fallback,
    };
}

fn gpuRenderer() []const u8 {
    const snap = fingerprint.get() orelse return "";
    return snap.str(.webgl_renderer) orelse "";
}

fn gpuDescription(renderer: []const u8) []const u8 {
    const open = std.mem.indexOfScalar(u8, renderer, '(') orelse return renderer;
    const rest = renderer[open + 1 ..];
    const comma = std.mem.indexOf(u8, rest, ", ") orelse return renderer;
    const device = rest[comma + 2 ..];
    const end = std.mem.indexOf(u8, device, " (") orelse device.len;
    if (end == 0) return renderer;
    return device[0..end];
}

fn gpuVendor(description: []const u8, renderer: []const u8) []const u8 {
    const blob = if (description.len > 0) description else renderer;
    if (std.mem.indexOf(u8, blob, "NVIDIA") != null) return "nvidia";
    if (std.mem.indexOf(u8, blob, "AMD") != null or std.mem.indexOf(u8, blob, "Radeon") != null) return "amd";
    if (std.mem.indexOf(u8, blob, "Intel") != null) return "intel";
    if (std.mem.indexOf(u8, blob, "Apple") != null) return "apple";
    if (std.mem.indexOf(u8, blob, "SwiftShader") != null) return "google";
    return "";
}

test "gpu description comes from the angle renderer" {
    const renderer = "ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 (0x00002786) Direct3D11 vs_5_0 ps_5_0, D3D11)";
    try std.testing.expectEqualStrings("NVIDIA GeForce RTX 4070", gpuDescription(renderer));
    try std.testing.expectEqualStrings("nvidia", gpuVendor(gpuDescription(renderer), renderer));
    try std.testing.expect(featureHas(&gpu_features, "texture-compression-bc"));
    try std.testing.expect(!featureHas(&gpu_features, "texture-compression-astc"));
    try std.testing.expect(featureHas(&wgsl_features, "texture_and_sampler_let"));
    try std.testing.expectEqual(@as(usize, 12), wgsl_features.len);
}

fn macAudioOnly() bool {
    const snap = fingerprint.get() orelse return false;
    if (snap.str(.platform)) |platform| {
        if (std.mem.eql(u8, platform, "MacIntel")) return true;
    }
    if (snap.str(.webgl_renderer)) |renderer| {
        if (std.mem.indexOf(u8, renderer, "Apple") != null) return true;
    }
    return false;
}

const MediaDevices = struct {
    _pad: bool = false,
    _devices: [2]?*MediaDeviceInfo = .{ null, null },

    /// Before permission, Chrome lists the hardware kinds with empty
    /// deviceId and groupId. The Windows desktop has a camera and speakers.
    /// This Mac's Chrome 158 lists only `audiooutput`.
    pub fn enumerateDevices(self: *MediaDevices, exec: *Execution) !js.Promise {
        if (self._devices[0] == null) {
            if (macAudioOnly()) {
                self._devices[0] = try exec._factory.create(MediaDeviceInfo{ ._kind = "audiooutput" });
            } else {
                self._devices[0] = try exec._factory.create(MediaDeviceInfo{ ._kind = "videoinput" });
                self._devices[1] = try exec._factory.create(MediaDeviceInfo{ ._kind = "audiooutput" });
            }
        }
        if (self._devices[1] == null) {
            var one = [_]*MediaDeviceInfo{self._devices[0].?};
            const devices: []const *MediaDeviceInfo = &one;
            return exec.js.local.?.resolvePromise(devices);
        }
        var list: [2]*MediaDeviceInfo = .{ self._devices[0].?, self._devices[1].? };
        const devices: []const *MediaDeviceInfo = &list;
        return exec.js.local.?.resolvePromise(devices);
    }

    pub fn getUserMedia(_: *MediaDevices, _: ?js.Value, exec: *Execution) js.Promise {
        return exec.js.local.?.rejectPromise(.{ .generic_error = "Permission denied" });
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(MediaDevices);
        pub const Meta = struct {
            pub const name = "MediaDevices";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const enumerateDevices = bridge.function(MediaDevices.enumerateDevices, .{});
        pub const getUserMedia = bridge.function(MediaDevices.getUserMedia, .{});
    };
};

fn connectionRtt() u32 {
    if (fingerprint.get()) |snap| {
        if (snap.u32Val(.connection_rtt)) |v| return v;
    }
    return 100;
}

fn connectionDownlink() f64 {
    if (fingerprint.get()) |snap| {
        if (snap.f64Val(.connection_downlink)) |v| return v;
    }
    return 1.5;
}

fn connectionEffectiveType() []const u8 {
    const rtt = connectionRtt();
    const down = connectionDownlink();
    if (rtt >= 2000 or down <= 0.05) return "slow-2g";
    if (rtt >= 1400 or down <= 0.07) return "2g";
    if (rtt >= 270 or down <= 0.7) return "3g";
    return "4g";
}

pub const NetworkInformation = struct {
    pub const Proto = EventTarget;

    _proto: *EventTarget,
    _onchange: ?js.Function.Global = null,

    pub fn init(exec: *Execution) !*NetworkInformation {
        return exec._factory.eventTarget(NetworkInformation{
            ._proto = undefined,
        });
    }

    pub fn asEventTarget(self: *NetworkInformation) *EventTarget {
        return self._proto;
    }

    /// Chrome coarsens `rtt` to 25ms and `downlink` to 25kbps steps.
    /// `effectiveType` follows the same cut this Chrome uses: rtt 300 and
    /// downlink 1.3 are `3g`; rtt 100 and downlink 1.5 stay `4g`.
    pub fn getEffectiveType(_: *const NetworkInformation) []const u8 {
        return sdk_trace.tapStr("navigator.connection.effectiveType", connectionEffectiveType());
    }
    pub fn getDownlink(_: *const NetworkInformation) f64 {
        return sdk_trace.tapF64("navigator.connection.downlink", connectionDownlink());
    }
    pub fn getRtt(_: *const NetworkInformation) u32 {
        const v = connectionRtt();
        _ = sdk_trace.tapF64("navigator.connection.rtt", @floatFromInt(v));
        return v;
    }
    pub fn getSaveData(_: *const NetworkInformation) bool {
        return false;
    }
    /// Desktop Chrome leaves `connection.type` unset. `"wifi"` on every machine was a fixed mark.
    pub fn getType(_: *const NetworkInformation) ?[]const u8 {
        return null;
    }

    pub fn getOnChange(self: *const NetworkInformation) ?js.Function.Global {
        return self._onchange;
    }

    pub fn setOnChange(self: *NetworkInformation, cb: ?js.Function.Global) void {
        self._onchange = cb;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(NetworkInformation);
        pub const Meta = struct {
            pub const name = "NetworkInformation";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const effectiveType = bridge.accessor(NetworkInformation.getEffectiveType, null, .{});
        pub const downlink = bridge.accessor(NetworkInformation.getDownlink, null, .{});
        pub const rtt = bridge.accessor(NetworkInformation.getRtt, null, .{});
        pub const saveData = bridge.accessor(NetworkInformation.getSaveData, null, .{});
        pub const @"type" = bridge.accessor(NetworkInformation.getType, null, .{ .null_as_undefined = true });
        pub const onchange = bridge.accessor(NetworkInformation.getOnChange, NetworkInformation.setOnChange, .{});
    };
};

pub const BatteryManager = struct {
    pub const Proto = EventTarget;

    _proto: *EventTarget,
    _onchargingchange: ?js.Function.Global = null,
    _onchargingtimechange: ?js.Function.Global = null,
    _ondischargingtimechange: ?js.Function.Global = null,
    _onlevelchange: ?js.Function.Global = null,

    pub fn init(exec: *Execution) !*BatteryManager {
        return exec._factory.eventTarget(BatteryManager{
            ._proto = undefined,
        });
    }

    pub fn asEventTarget(self: *BatteryManager) *EventTarget {
        return self._proto;
    }

    pub fn getCharging(_: *const BatteryManager) bool {
        return true;
    }
    pub fn getChargingTime(_: *const BatteryManager) f64 {
        return 0;
    }
    pub fn getDischargingTime(_: *const BatteryManager) f64 {
        return std.math.inf(f64);
    }
    pub fn getLevel(_: *const BatteryManager) f64 {
        return 1;
    }

    pub fn getOnChargingChange(self: *const BatteryManager) ?js.Function.Global {
        return self._onchargingchange;
    }
    pub fn setOnChargingChange(self: *BatteryManager, cb: ?js.Function.Global) void {
        self._onchargingchange = cb;
    }
    pub fn getOnChargingTimeChange(self: *const BatteryManager) ?js.Function.Global {
        return self._onchargingtimechange;
    }
    pub fn setOnChargingTimeChange(self: *BatteryManager, cb: ?js.Function.Global) void {
        self._onchargingtimechange = cb;
    }
    pub fn getOnDischargingTimeChange(self: *const BatteryManager) ?js.Function.Global {
        return self._ondischargingtimechange;
    }
    pub fn setOnDischargingTimeChange(self: *BatteryManager, cb: ?js.Function.Global) void {
        self._ondischargingtimechange = cb;
    }
    pub fn getOnLevelChange(self: *const BatteryManager) ?js.Function.Global {
        return self._onlevelchange;
    }
    pub fn setOnLevelChange(self: *BatteryManager, cb: ?js.Function.Global) void {
        self._onlevelchange = cb;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(BatteryManager);
        pub const Meta = struct {
            pub const name = "BatteryManager";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const charging = bridge.accessor(BatteryManager.getCharging, null, .{});
        pub const chargingTime = bridge.accessor(BatteryManager.getChargingTime, null, .{});
        pub const dischargingTime = bridge.accessor(BatteryManager.getDischargingTime, null, .{});
        pub const level = bridge.accessor(BatteryManager.getLevel, null, .{});
        pub const onchargingchange = bridge.accessor(BatteryManager.getOnChargingChange, BatteryManager.setOnChargingChange, .{});
        pub const onchargingtimechange = bridge.accessor(BatteryManager.getOnChargingTimeChange, BatteryManager.setOnChargingTimeChange, .{});
        pub const ondischargingtimechange = bridge.accessor(BatteryManager.getOnDischargingTimeChange, BatteryManager.setOnDischargingTimeChange, .{});
        pub const onlevelchange = bridge.accessor(BatteryManager.getOnLevelChange, BatteryManager.setOnLevelChange, .{});
    };
};

const testing = @import("../../testing.zig");
test "WebApi: Navigator" {
    try testing.htmlRunner("navigator", .{});
}

test "WebApi: Navigator fingerprint" {
    try fingerprint.loadJson(
        \\{"preset":"chrome-win","hardwareConcurrency":16,"language":"zh-CN","languages":["zh-CN","zh","en"],"timezone":"Asia/Shanghai","locale":"zh-CN","screen":{"width":1366,"height":768,"availWidth":1366,"availHeight":728},"viewport":{"width":1366,"height":728},"outerWidth":1366,"outerHeight":768,"connectionRtt":50,"connectionDownlink":10}
    );
    defer fingerprint.resetProcess();
    try fingerprint.apply(&testing.test_browser);
    try testing.htmlRunner("fingerprint/profile.html", .{});
}
