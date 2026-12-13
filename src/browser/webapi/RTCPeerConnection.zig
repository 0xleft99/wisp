// Copyright (C) 2023-2026  Lightpanda (Selecy SAS)
//
// Minimal RTCPeerConnection. Collectors get one stable private host address
// from the fingerprint seed. This machine's address is not exposed.

const std = @import("std");

const js = @import("../js/js.zig");
const fingerprint = @import("../fingerprint.zig");
const Execution = js.Execution;

pub fn registerTypes() []const type {
    return &.{ RTCPeerConnection, RTCSessionDescription, RTCIceCandidate, RTCPeerConnectionIceEvent };
}

const RTCSessionDescription = struct {
    _type: []const u8,
    _sdp: []const u8,

    pub fn getType(self: *const RTCSessionDescription) []const u8 {
        return self._type;
    }
    pub fn getSdp(self: *const RTCSessionDescription) []const u8 {
        return self._sdp;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(RTCSessionDescription);
        pub const Meta = struct {
            pub const name = "RTCSessionDescription";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const @"type" = bridge.accessor(RTCSessionDescription.getType, null, .{});
        pub const sdp = bridge.accessor(RTCSessionDescription.getSdp, null, .{});
    };
};

const RTCPeerConnection = @This();

_local: ?*RTCSessionDescription = null,
_remote: ?*RTCSessionDescription = null,
_on_ice: ?js.Function.Global = null,
_gathering: []const u8 = "new",
_ip: [16]u8 = undefined,
_sdp: [768]u8 = undefined,
_sdp_len: usize = 0,
_cand: [192]u8 = undefined,
_cand_len: usize = 0,
_data_channel: bool = false,

pub fn init(_: ?js.Value, exec: *Execution) !*RTCPeerConnection {
    return exec._factory.create(RTCPeerConnection{});
}

/// qimei `fp.js` still calls the legacy `createOffer(success, failure)`.
/// The bundled collector uses the promise form and then reads `onicecandidate`.
/// Both paths need a host address that is not `0.0.0.0`: that address is ignored,
/// and a missing candidate leaves `getLocalIP` pending so the uskey is never sent.
pub fn createOffer(self: *RTCPeerConnection, success: ?js.Function, _: ?js.Function, exec: *Execution) !js.Promise {
    @import("../sdk_trace.zig").tapCall("RTCPeerConnection.createOffer", "", "");
    self.fillHost();
    const desc = try self.offer(exec);
    if (success) |cb| {
        _ = cb.call(void, .{desc}) catch {};
    }
    return exec.js.local.?.resolvePromise(desc);
}

pub fn createAnswer(self: *RTCPeerConnection, exec: *Execution) !js.Promise {
    self.fillHost();
    const desc = try exec._factory.create(RTCSessionDescription{ ._type = "answer", ._sdp = self._sdp[0..self._sdp_len] });
    self._local = desc;
    return exec.js.local.?.resolvePromise(desc);
}

pub fn setLocalDescription(self: *RTCPeerConnection, desc: ?*RTCSessionDescription, exec: *Execution) !js.Promise {
    if (desc) |d| self._local = d;
    self.fillHost();
    self.emitCandidate(exec);
    self._gathering = "complete";
    return exec.js.local.?.resolvePromise({});
}

pub fn setRemoteDescription(self: *RTCPeerConnection, desc: ?*RTCSessionDescription, exec: *Execution) !js.Promise {
    if (desc) |d| self._remote = d;
    return exec.js.local.?.resolvePromise({});
}

pub fn addIceCandidate(_: *RTCPeerConnection, exec: *Execution) !js.Promise {
    return exec.js.local.?.resolvePromise({});
}

pub fn getStats(_: *RTCPeerConnection, exec: *Execution) !js.Promise {
    return exec.js.local.?.resolvePromise(exec.js.local.?.newArray(0));
}

pub fn createDataChannel(self: *RTCPeerConnection, _: js.Value) void {
    self._data_channel = true;
}
pub fn close(_: *RTCPeerConnection) void {}

pub fn getLocalDescription(self: *const RTCPeerConnection) ?*RTCSessionDescription {
    return self._local;
}
pub fn getRemoteDescription(self: *const RTCPeerConnection) ?*RTCSessionDescription {
    return self._remote;
}
pub fn getIceConnectionState(_: *const RTCPeerConnection) []const u8 {
    return "new";
}
pub fn getConnectionState(_: *const RTCPeerConnection) []const u8 {
    return "new";
}
pub fn getSignalingState(_: *const RTCPeerConnection) []const u8 {
    return "stable";
}
pub fn getIceGatheringState(self: *const RTCPeerConnection) []const u8 {
    return self._gathering;
}

pub fn getOnIceCandidate(self: *const RTCPeerConnection) ?js.Function.Global {
    return self._on_ice;
}

pub fn setOnIceCandidate(self: *RTCPeerConnection, cb_: ?js.Function) !void {
    if (self._on_ice) |old| old.release();
    self._on_ice = if (cb_) |cb| try cb.persist() else null;
}

fn offer(self: *RTCPeerConnection, exec: *Execution) !*RTCSessionDescription {
    const desc = try exec._factory.create(RTCSessionDescription{ ._type = "offer", ._sdp = self._sdp[0..self._sdp_len] });
    self._local = desc;
    return desc;
}

fn splitmix(x: u64) u64 {
    var z = x +% 0x9E3779B97F4A7C15;
    z = (z ^ (z >> 30)) *% 0xBF58476D1CE4E5B9;
    z = (z ^ (z >> 27)) *% 0x94D049BB133111EB;
    return z ^ (z >> 31);
}

fn machineSeed() u64 {
    var seed: u64 = 0xA11CE;
    if (fingerprint.get()) |snap| {
        if (snap.raw.canvas_seed != 0) seed ^= snap.raw.canvas_seed;
    }
    return seed;
}

const token_chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

fn writeToken(buf: []u8, seed: *u64) void {
    for (buf) |*b| {
        seed.* = splitmix(seed.*);
        b.* = token_chars[@as(usize, @truncate(seed.*)) % token_chars.len];
    }
}

/// Chrome-shaped offer. Session id, ICE credentials, DTLS fingerprint and the
/// host candidate all follow this machine's seed. The old stub (`o=- 0 2`,
/// port 9, no ufrag) was identical on every GPU and was already uploaded.
fn fillHost(self: *RTCPeerConnection) void {
    var seed = machineSeed();
    const c: u32 = 1 + @as(u32, @truncate(seed % 20));
    const d: u32 = 2 + @as(u32, @truncate((seed >> 8) % 200));
    const ip = std.fmt.bufPrint(&self._ip, "{d}.{d}.{d}.{d}", .{ 192, 168, c, d }) catch return;
    const port: u32 = 10000 + @as(u32, @truncate((seed >> 16) % 40000));
    const session = seed | 0x1000000000000000;
    var ufrag: [4]u8 = undefined;
    var pwd: [24]u8 = undefined;
    writeToken(&ufrag, &seed);
    writeToken(&pwd, &seed);
    var fp_hex: [95]u8 = undefined;
    const hex = "0123456789abcdef";
    var i: usize = 0;
    var b: usize = 0;
    while (b < 32) : (b += 1) {
        seed = splitmix(seed);
        const byte: u8 = @truncate(seed);
        if (b != 0) {
            fp_hex[i] = ':';
            i += 1;
        }
        fp_hex[i] = hex[byte >> 4];
        fp_hex[i + 1] = hex[byte & 0xf];
        i += 2;
    }
    // Chrome 153 createOffer with no transceiver is six lines plus a trailing
    // newline, and it has no BUNDLE line and no ICE credentials. The session
    // id follows this profile's seed. Credentials appear only after a data channel.
    const sdp = if (!self._data_channel)
        std.fmt.bufPrint(
            &self._sdp,
            "v=0\r\no=- {d} 2 IN IP4 127.0.0.1\r\ns=-\r\nt=0 0\r\na=extmap-allow-mixed\r\na=msid-semantic: WMS\r\n",
            .{session},
        ) catch return
    else
        std.fmt.bufPrint(
            &self._sdp,
            "v=0\r\no=- {d} 2 IN IP4 127.0.0.1\r\ns=-\r\nt=0 0\r\na=group:BUNDLE 0\r\na=extmap-allow-mixed\r\na=msid-semantic: WMS\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\nc=IN IP4 0.0.0.0\r\na=ice-ufrag:{s}\r\na=ice-pwd:{s}\r\na=ice-options:trickle\r\na=fingerprint:sha-256 {s}\r\na=setup:actpass\r\na=mid:0\r\na=sctp-port:5000\r\na=max-message-size:262144\r\n",
            .{ session, ufrag, pwd, fp_hex[0..i] },
        ) catch return;
    self._sdp_len = sdp.len;
    const cand = std.fmt.bufPrint(
        &self._cand,
        "candidate:{d} 1 udp 2122260223 {s} {d} typ host generation 0 ufrag {s} network-id 1",
        .{ @as(u32, @truncate(seed >> 4)), ip, port, ufrag },
    ) catch return;
    self._cand_len = cand.len;
}

fn emitCandidate(self: *RTCPeerConnection, exec: *Execution) void {
    const ice = self._on_ice orelse return;
    const local = exec.js.local orelse return;
    if (self._cand_len == 0) return;
    const cand = exec._factory.create(RTCIceCandidate{ ._sdp = self._cand[0..self._cand_len] }) catch return;
    const ev = exec._factory.create(RTCPeerConnectionIceEvent{ .candidate = cand }) catch return;
    _ = ice.local(local).call(void, .{ev}) catch {};
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(RTCPeerConnection);
    pub const Meta = struct {
        pub const name = "RTCPeerConnection";
        pub const constructor_alias = "webkitRTCPeerConnection";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };
    pub const constructor = bridge.constructor(RTCPeerConnection.init, .{});
    pub const createOffer = bridge.function(RTCPeerConnection.createOffer, .{});
    pub const createAnswer = bridge.function(RTCPeerConnection.createAnswer, .{});
    pub const setLocalDescription = bridge.function(RTCPeerConnection.setLocalDescription, .{});
    pub const setRemoteDescription = bridge.function(RTCPeerConnection.setRemoteDescription, .{});
    pub const addIceCandidate = bridge.function(RTCPeerConnection.addIceCandidate, .{});
    pub const getStats = bridge.function(RTCPeerConnection.getStats, .{});
    pub const createDataChannel = bridge.function(RTCPeerConnection.createDataChannel, .{});
    pub const close = bridge.function(RTCPeerConnection.close, .{});
    pub const localDescription = bridge.accessor(RTCPeerConnection.getLocalDescription, null, .{ .null_as_undefined = true });
    pub const remoteDescription = bridge.accessor(RTCPeerConnection.getRemoteDescription, null, .{ .null_as_undefined = true });
    pub const iceConnectionState = bridge.accessor(RTCPeerConnection.getIceConnectionState, null, .{});
    pub const connectionState = bridge.accessor(RTCPeerConnection.getConnectionState, null, .{});
    pub const signalingState = bridge.accessor(RTCPeerConnection.getSignalingState, null, .{});
    pub const iceGatheringState = bridge.accessor(RTCPeerConnection.getIceGatheringState, null, .{});
    pub const onicecandidate = bridge.accessor(RTCPeerConnection.getOnIceCandidate, RTCPeerConnection.setOnIceCandidate, .{ .null_as_undefined = true });
};

const RTCIceCandidate = struct {
    _sdp: []const u8,

    pub fn getCandidate(self: *const RTCIceCandidate) []const u8 {
        return self._sdp;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(RTCIceCandidate);
        pub const Meta = struct {
            pub const name = "RTCIceCandidate";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const candidate = bridge.accessor(RTCIceCandidate.getCandidate, null, .{});
    };
};

const RTCPeerConnectionIceEvent = struct {
    candidate: ?*RTCIceCandidate,

    pub fn getCandidate(self: *const RTCPeerConnectionIceEvent) ?*RTCIceCandidate {
        return self.candidate;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(RTCPeerConnectionIceEvent);
        pub const Meta = struct {
            pub const name = "RTCPeerConnectionIceEvent";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const candidate = bridge.accessor(RTCPeerConnectionIceEvent.getCandidate, null, .{ .null_as_undefined = true });
    };
};
