// Interface objects the Turnstile document looks up on window. Chrome has
// them as non-constructable functions. Missing names show up as undefined.

const std = @import("std");
const js = @import("../js/js.zig");

pub fn registerTypes() []const type {
    return &.{
        HTMLFrameElement,
        MediaSource,
        RTCRtpReceiver,
        PerformanceEventTiming,
        MediaStream,
        MediaStreamTrack,
        ClipboardItem,
        RTCEncodedAudioFrame,
        WebkitSpeechGrammar,
        WebkitSpeechGrammarList,
        WebkitSpeechRecognition,
        Accelerometer,
        Gyroscope,
        BarcodeDetector,
        SecurityPolicyViolationEvent,
        SVGFEConvolveMatrixElement,
        CSSFontPaletteValuesRule,
        ElementInternals,
        Gamepad,
        RTCStatsReport,
        RemotePlayback,
        SVGAnimationElement,
    };
}

pub const HTMLFrameElement = struct {
    _pad: bool = false,
    pub const JsApi = struct {
        pub const bridge = js.Bridge(HTMLFrameElement);
        pub const Meta = struct {
            pub const name = "HTMLFrameElement";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
    };
};

pub const PerformanceEventTiming = struct {
    _pad: bool = false,
    pub const JsApi = struct {
        pub const bridge = js.Bridge(PerformanceEventTiming);
        pub const Meta = struct {
            pub const name = "PerformanceEventTiming";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
    };
};

pub const MediaSource = struct {
    _pad: bool = false,

    pub fn isTypeSupported(mime: []const u8) bool {
        const prefixes = [_][]const u8{
            "video/mp4",
            "video/webm",
            "audio/mp4",
            "audio/webm",
            "audio/mpeg",
            "audio/aac",
        };
        for (prefixes) |prefix| {
            if (std.mem.startsWith(u8, mime, prefix)) return true;
        }
        return false;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(MediaSource);
        pub const Meta = struct {
            pub const name = "MediaSource";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const isTypeSupported = bridge.function(MediaSource.isTypeSupported, .{ .static = true });
    };
};

const RtpCodec = struct {
    pub const js_as_object = true;
    mimeType: []const u8,
    clockRate: u32,
    channels: u16 = 0,
};

const RtpHeader = struct {
    pub const js_as_object = true;
    uri: []const u8,
};

const RtpCapabilities = struct {
    pub const js_as_object = true;
    codecs: []const RtpCodec,
    headerExtensions: []const RtpHeader,
};

const audio_codecs = [_]RtpCodec{
    .{ .mimeType = "audio/opus", .clockRate = 48000, .channels = 2 },
    .{ .mimeType = "audio/G722", .clockRate = 8000, .channels = 1 },
    .{ .mimeType = "audio/PCMU", .clockRate = 8000, .channels = 1 },
    .{ .mimeType = "audio/PCMA", .clockRate = 8000, .channels = 1 },
};

const video_codecs = [_]RtpCodec{
    .{ .mimeType = "video/VP8", .clockRate = 90000 },
    .{ .mimeType = "video/VP9", .clockRate = 90000 },
    .{ .mimeType = "video/H264", .clockRate = 90000 },
    .{ .mimeType = "video/AV1", .clockRate = 90000 },
};

const audio_headers = [_]RtpHeader{
    .{ .uri = "urn:ietf:params:rtp-hdrext:ssrc-audio-level" },
    .{ .uri = "http://www.webrtc.org/experiments/rtp-hdrext/abs-send-time" },
};

const video_headers = [_]RtpHeader{
    .{ .uri = "http://www.webrtc.org/experiments/rtp-hdrext/abs-send-time" },
    .{ .uri = "urn:ietf:params:rtp-hdrext:toffset" },
};

pub const RTCRtpReceiver = struct {
    _pad: bool = false,

    pub fn getCapabilities(kind: []const u8) ?RtpCapabilities {
        if (std.mem.eql(u8, kind, "audio")) {
            return .{ .codecs = &audio_codecs, .headerExtensions = &audio_headers };
        }
        if (std.mem.eql(u8, kind, "video")) {
            return .{ .codecs = &video_codecs, .headerExtensions = &video_headers };
        }
        return null;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(RTCRtpReceiver);
        pub const Meta = struct {
            pub const name = "RTCRtpReceiver";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const getCapabilities = bridge.function(RTCRtpReceiver.getCapabilities, .{ .static = true });
    };
};

fn emptyInterface(comptime T: type, comptime iface: []const u8) type {
    return struct {
        pub const bridge = js.Bridge(T);
        pub const Meta = struct {
            pub const name = iface;
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
    };
}

/// Chrome 155 exposes these on `window`. Aliyun's traceless script treats a
/// missing name as a different browser. They are presence checks: constructing
/// them is not part of the probe.
pub const MediaStream = struct {
    _pad: bool = false,
    pub const JsApi = struct {
        pub const bridge = js.Bridge(MediaStream);
        pub const Meta = struct {
            pub const name = "MediaStream";
            pub const constructor_alias = "webkitMediaStream";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
    };
};

pub const MediaStreamTrack = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(MediaStreamTrack, "MediaStreamTrack");
};

pub const ClipboardItem = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(ClipboardItem, "ClipboardItem");
};

pub const RTCEncodedAudioFrame = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(RTCEncodedAudioFrame, "RTCEncodedAudioFrame");
};

pub const WebkitSpeechGrammar = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(WebkitSpeechGrammar, "webkitSpeechGrammar");
};

pub const WebkitSpeechGrammarList = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(WebkitSpeechGrammarList, "webkitSpeechGrammarList");
};

pub const WebkitSpeechRecognition = struct {
    _pad: bool = false,
    pub const JsApi = struct {
        pub const bridge = js.Bridge(WebkitSpeechRecognition);
        pub const Meta = struct {
            pub const name = "webkitSpeechRecognition";
            pub const constructor_alias = "SpeechRecognition";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
    };
};

pub const Accelerometer = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(Accelerometer, "Accelerometer");
};

pub const Gyroscope = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(Gyroscope, "Gyroscope");
};

pub const BarcodeDetector = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(BarcodeDetector, "BarcodeDetector");
};

pub const SecurityPolicyViolationEvent = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(SecurityPolicyViolationEvent, "SecurityPolicyViolationEvent");
};

pub const SVGFEConvolveMatrixElement = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(SVGFEConvolveMatrixElement, "SVGFEConvolveMatrixElement");
};

pub const CSSFontPaletteValuesRule = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(CSSFontPaletteValuesRule, "CSSFontPaletteValuesRule");
};

pub const ElementInternals = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(ElementInternals, "ElementInternals");
};

pub const Gamepad = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(Gamepad, "Gamepad");
};

pub const RTCStatsReport = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(RTCStatsReport, "RTCStatsReport");
};

pub const RemotePlayback = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(RemotePlayback, "RemotePlayback");
};

pub const SVGAnimationElement = struct {
    _pad: bool = false,
    pub const JsApi = emptyInterface(SVGAnimationElement, "SVGAnimationElement");
};

