// Copyright (C) 2023-2026  Lightpanda (Selecy SAS)
//
// Minimal Web Audio surface for fingerprint collectors (Geetest, etc.).
// Rendering is seeded from the active fingerprint so the hash is stable
// per profile instead of an all-zero bot signal.

const std = @import("std");
const js = @import("../js/js.zig");
const fingerprint = @import("../fingerprint.zig");
const measured = @import("../measured_chrome.zig");
const media_wav = @import("../media_wav.zig");
const Execution = js.Execution;

pub fn registerTypes() []const type {
    return &.{
        OfflineAudioContext,
        AudioContext,
        AudioNode,
        OscillatorNode,
        DynamicsCompressorNode,
        AnalyserNode,
        GainNode,
        AudioParam,
        AudioBuffer,
        AudioDestinationNode,
    };
}

fn seed() u64 {
    if (fingerprint.get()) |snap| {
        if (snap.raw.canvas_seed != 0) return snap.raw.canvas_seed;
    }
    return 0x9e3779b97f4a7c15;
}

fn fillByteSpectrum(buf: []u8) void {
    var s = seed() ^ 0x51ed;
    for (buf, 0..) |*sample, i| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        const decay = 220.0 * std.math.exp(-@as(f64, @floatFromInt(i)) / 90.0);
        const n = @as(f64, @floatFromInt(@as(u8, @truncate(s)))) / 255.0 * 8.0;
        const v = decay + n;
        sample.* = if (v < 0) 0 else if (v > 255) 255 else @intFromFloat(v);
    }
}

fn fillFloatSpectrum(buf: []f32) void {
    var s = seed() ^ 0xa11e;
    for (buf, 0..) |*sample, i| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        const decay = -30.0 - @as(f64, @floatFromInt(i)) * 0.08;
        const n = (@as(f64, @floatFromInt(@as(u16, @truncate(s)))) / 65535.0 - 0.5) * 2.0;
        sample.* = @floatCast(decay + n);
    }
}

/// Band-limited basic waveform. A 10 kHz triangle only has room for its first
/// harmonic under the Nyquist limit, which is a sine of amplitude 8/π².
fn waveform(kind: []const u8, phase: f64, freq: f64, sample_rate: f64) f32 {
    const nyquist = sample_rate * 0.5;
    if (std.mem.eql(u8, kind, "sine")) {
        return @floatCast(@sin(std.math.tau * phase));
    }
    if (std.mem.eql(u8, kind, "square")) {
        var sum: f64 = 0;
        var n: f64 = 1;
        while (n * freq < nyquist and n < 128) : (n += 2) {
            sum += @sin(std.math.tau * n * phase) / n;
        }
        return @floatCast(sum * 4.0 / std.math.pi);
    }
    if (std.mem.eql(u8, kind, "sawtooth")) {
        var sum: f64 = 0;
        var n: f64 = 1;
        var sign: f64 = 1;
        while (n * freq < nyquist and n < 128) : (n += 1) {
            sum += sign * @sin(std.math.tau * n * phase) / n;
            sign = -sign;
        }
        return @floatCast(sum * 2.0 / std.math.pi);
    }
    var sum: f64 = 0;
    var n: f64 = 1;
    var sign: f64 = 1;
    while (n * freq < nyquist and n < 128) : (n += 2) {
        sum += sign * @sin(std.math.tau * n * phase) / (n * n);
        sign = -sign;
    }
    return @floatCast(sum * 8.0 / (std.math.pi * std.math.pi));
}

const blink_pre_delay: f32 = 0.006;
const blink_max_pre_delay: u32 = 1024;
const blink_pre_delay_mask: u32 = blink_max_pre_delay - 1;
const blink_sat_release: f32 = 0.0025;
const blink_pi_over_two: f32 = std.math.pi / 2.0;
const blink_zone1: f32 = 0.09;
const blink_zone2: f32 = 0.16;
const blink_zone3: f32 = 0.42;
const blink_zone4: f32 = 0.98;
const blink_a: f32 = 0.9999999999999998 * blink_zone1 + 1.8432219684323923e-16 * blink_zone2 - 1.9373394351676423e-16 * blink_zone3 + 8.824516011816245e-18 * blink_zone4;
const blink_b: f32 = -1.5788320352845888 * blink_zone1 + 2.3305837032074286 * blink_zone2 - 0.9141194204840429 * blink_zone3 + 0.1623677525612032 * blink_zone4;
const blink_c: f32 = 0.5334142869106424 * blink_zone1 - 1.272736789213631 * blink_zone2 + 0.9258856042207512 * blink_zone3 - 0.18656310191776226 * blink_zone4;
const blink_d: f32 = 0.08783463138207234 * blink_zone1 - 0.1694162967925622 * blink_zone2 + 0.08588057951595272 * blink_zone3 - 0.00429891410546283 * blink_zone4;
const blink_e: f32 = -0.042416883008123074 * blink_zone1 + 0.1115693827987602 * blink_zone2 - 0.09764676325265872 * blink_zone3 + 0.028494263462021576 * blink_zone4;

fn dbToLinear(db: f32) f32 {
    return std.math.pow(f32, 10, db / 20);
}

fn linearToDb(x: f32) f32 {
    return 20 * @log10(x);
}

const BlinkCompressor = struct {
    ratio: f32 = -1,
    slope: f32 = -1,
    linear_threshold: f32 = -1,
    db_threshold: f32 = -1,
    db_knee: f32 = -1,
    knee_threshold: f32 = -1,
    db_knee_threshold: f32 = -1,
    db_yknee_threshold: f32 = -1,
    knee: f32 = -1,
    detector: f32 = 0,
    gain: f32 = 1,
    db_max_attack: f32 = -1,
    delay: [blink_max_pre_delay]f32 = .{0} ** blink_max_pre_delay,
    read_i: u32 = 0,
    write_i: u32 = 0,
    last_pre: u32 = 0,

    fn kneeCurve(self: *const BlinkCompressor, x: f32, k: f32) f32 {
        if (x < self.linear_threshold) return x;
        return self.linear_threshold + (1 - @exp(-k * (x - self.linear_threshold))) / k;
    }

    fn saturate(self: *const BlinkCompressor, x: f32, k: f32) f32 {
        if (x < self.knee_threshold) return self.kneeCurve(x, k);
        const db_x = linearToDb(x);
        const db_y = self.db_yknee_threshold + self.slope * (db_x - self.db_knee_threshold);
        return dbToLinear(db_y);
    }

    fn kAtSlope(self: *const BlinkCompressor, desired: f32) f32 {
        const db_x = self.db_threshold + self.db_knee;
        const x = dbToLinear(db_x);
        var x2: f32 = 1;
        var db_x2: f32 = 0;
        if (!(x < self.linear_threshold)) {
            x2 = x * 1.001;
            db_x2 = linearToDb(x2);
        }
        var min_k: f32 = 0.1;
        var max_k: f32 = 10000;
        var k: f32 = 5;
        var i: u8 = 0;
        while (i < 15) : (i += 1) {
            var slope: f32 = 1;
            if (!(x < self.linear_threshold)) {
                const db_y = linearToDb(self.kneeCurve(x, k));
                const db_y2 = linearToDb(self.kneeCurve(x2, k));
                slope = (db_y2 - db_y) / (db_x2 - db_x);
            }
            if (slope < desired) {
                max_k = k;
            } else {
                min_k = k;
            }
            k = @sqrt(min_k * max_k);
        }
        return k;
    }

    fn updateCurve(self: *BlinkCompressor, db_threshold: f32, db_knee: f32, ratio: f32) f32 {
        if (db_threshold != self.db_threshold or db_knee != self.db_knee or ratio != self.ratio) {
            self.db_threshold = db_threshold;
            self.linear_threshold = dbToLinear(db_threshold);
            self.db_knee = db_knee;
            self.ratio = ratio;
            self.slope = 1 / @max(ratio, 1);
            const k = self.kAtSlope(self.slope);
            self.db_knee_threshold = db_threshold + db_knee;
            self.knee_threshold = dbToLinear(self.db_knee_threshold);
            self.db_yknee_threshold = linearToDb(self.kneeCurve(self.knee_threshold, k));
            self.knee = k;
        }
        return self.knee;
    }

    fn setPreDelay(self: *BlinkCompressor, sample_rate: f32) void {
        var frames: u32 = @intFromFloat(blink_pre_delay * sample_rate);
        if (frames > blink_max_pre_delay - 1) frames = blink_max_pre_delay - 1;
        if (self.last_pre != frames) {
            self.last_pre = frames;
            @memset(&self.delay, 0);
            self.read_i = 0;
            self.write_i = frames;
        }
    }

    fn process(self: *BlinkCompressor, buf: []f32, kind: []const u8, freq: f64, sample_rate: f64, db_threshold: f32, db_knee: f32, ratio: f32, attack: f32, release: f32) void {
        const sr: f32 = @floatCast(sample_rate);
        const k = self.updateCurve(db_threshold, db_knee, ratio);
        const linear_post = std.math.pow(f32, 1 / self.saturate(1, k), 0.6);
        const attack_frames = @max(@as(f32, 0.001), attack) * sr;
        const release_frames = sr * release;
        const sat_release_frames = blink_sat_release * sr;
        const a = release_frames * blink_a;
        const b = release_frames * blink_b;
        const c = release_frames * blink_c;
        const d = release_frames * blink_d;
        const e = release_frames * blink_e;
        self.setPreDelay(sr);
        var frame: usize = 0;
        var phase: f64 = 0;
        const inc = freq / sample_rate;
        while (frame < buf.len) {
            const desired = self.detector;
            const clamped = @max(@as(f32, -1), @min(@as(f32, 1), desired));
            const scaled_desired = std.math.asin(clamped) / blink_pi_over_two;
            const is_releasing = scaled_desired > self.gain;
            var db_diff: f32 = if (scaled_desired == 0)
                (if (is_releasing) @as(f32, -1) else 1)
            else
                linearToDb(self.gain / scaled_desired);
            var envelope: f32 = 0;
            if (is_releasing) {
                self.db_max_attack = -1;
                if (!std.math.isFinite(db_diff)) db_diff = -1;
                var x = @min(@as(f32, 0), @max(@as(f32, -12), db_diff));
                x = 0.25 * (x + 12);
                const x2 = x * x;
                const calc = a + b * x + c * x2 + d * x2 * x + e * x2 * x2;
                const safe = if (calc == 0) @as(f32, 1) else calc;
                envelope = dbToLinear(5 / safe);
            } else {
                if (!std.math.isFinite(db_diff)) db_diff = 1;
                if (self.db_max_attack == -1 or self.db_max_attack < db_diff) self.db_max_attack = db_diff;
                const eff = @max(@as(f32, 0.5), self.db_max_attack);
                const x = 0.25 / eff;
                envelope = 1 - std.math.pow(f32, x, 1 / attack_frames);
            }
            const loop = @min(@as(usize, 32), buf.len - frame);
            var step: usize = 0;
            while (step < loop) : (step += 1) {
                const und = waveform(kind, phase, freq, sample_rate);
                phase += inc;
                if (phase >= 1) phase -= @floor(phase);
                self.delay[self.write_i] = und;
                const abs_in = @abs(und);
                const shaped = self.saturate(abs_in, k);
                const attenuation: f32 = if (abs_in <= 0.0001) 1 else shaped / abs_in;
                const db_att = @max(@as(f32, 2), -linearToDb(@max(attenuation, 1e-20)));
                const sat_rate = dbToLinear(db_att / sat_release_frames) - 1;
                const rate: f32 = if (attenuation > self.detector) sat_rate else 1;
                self.detector += (attenuation - self.detector) * rate;
                self.detector = @min(@as(f32, 1), self.detector);
                if (envelope < 1) {
                    self.gain += (scaled_desired - self.gain) * envelope;
                } else {
                    self.gain *= envelope;
                    self.gain = @min(@as(f32, 1), self.gain);
                }
                const post = @sin(blink_pi_over_two * self.gain);
                buf[frame] = self.delay[self.read_i] * (linear_post * post);
                frame += 1;
                self.read_i = (self.read_i + 1) & blink_pre_delay_mask;
                self.write_i = (self.write_i + 1) & blink_pre_delay_mask;
            }
        }
    }
};

fn renderGraph(ctx: *const OfflineAudioContext, buf: []f32, sample_rate: f64) void {
    const freq = if (ctx._oscillator) |osc| osc._node._frequency._value else 440.0;
    const kind = if (ctx._oscillator) |osc| osc._node.getType() else "triangle";
    const threshold: f32 = @floatCast(if (ctx._compressor) |c| c._node._threshold._value else -24.0);
    const knee: f32 = @floatCast(if (ctx._compressor) |c| c._node._knee._value else 30.0);
    const ratio: f32 = @floatCast(if (ctx._compressor) |c| c._node._ratio._value else 12.0);
    const attack: f32 = @floatCast(if (ctx._compressor) |c| c._node._attack._value else 0.003);
    const release: f32 = @floatCast(if (ctx._compressor) |c| c._node._release._value else 0.25);
    const sr = if (sample_rate > 0) sample_rate else 44100;
    const hz = if (freq > 0) freq else 440;
    if (ctx._compressor == null) {
        var phase: f64 = 0;
        const inc = hz / sr;
        for (buf) |*sample| {
            sample.* = waveform(kind, phase, hz, sr);
            phase += inc;
            if (phase >= 1) phase -= @floor(phase);
        }
        return;
    }
    var comp = BlinkCompressor{};
    comp.process(buf, kind, hz, sr, threshold, knee, ratio, attack, release);
}

const AudioParam = struct {
    _pad: bool = false,
    _value: f64 = 0,

    pub fn setValueAtTime(self: *AudioParam, value: f64, _: f64) *AudioParam {
        self._value = value;
        return self;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(AudioParam);
        pub const Meta = struct {
            pub const name = "AudioParam";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const value = bridge.accessor(getValue, setValue, .{});
        pub const setValueAtTime = bridge.function(AudioParam.setValueAtTime, .{});
        fn getValue(self: *const AudioParam) f64 {
            return self._value;
        }
        fn setValue(self: *AudioParam, next: f64) void {
            self._value = next;
        }
    };
};

const AudioNode = struct {
    _frequency: AudioParam = .{ ._value = 440 },
    _threshold: AudioParam = .{ ._value = -24 },
    _knee: AudioParam = .{ ._value = 30 },
    _ratio: AudioParam = .{ ._value = 12 },
    _attack: AudioParam = .{ ._value = 0.003 },
    _release: AudioParam = .{ ._value = 0.25 },
    // Copied out of the call arena. The JS string is gone before startRendering.
    _type_buf: [16]u8 = .{ 't', 'r', 'i', 'a', 'n', 'g', 'l', 'e', 0, 0, 0, 0, 0, 0, 0, 0 },
    _type_len: u8 = 8,

    pub fn connect(_: *AudioNode, _: js.Value) void {}
    pub fn start(_: *AudioNode, _: ?f64) void {}
    pub fn stop(_: *AudioNode, _: ?f64) void {}

    pub fn getFrequency(self: *AudioNode) *AudioParam {
        return &self._frequency;
    }
    pub fn getThreshold(self: *AudioNode) *AudioParam {
        return &self._threshold;
    }
    pub fn getKnee(self: *AudioNode) *AudioParam {
        return &self._knee;
    }
    pub fn getRatio(self: *AudioNode) *AudioParam {
        return &self._ratio;
    }
    pub fn getAttack(self: *AudioNode) *AudioParam {
        return &self._attack;
    }
    pub fn getRelease(self: *AudioNode) *AudioParam {
        return &self._release;
    }
    pub fn getType(self: *const AudioNode) []const u8 {
        return self._type_buf[0..self._type_len];
    }
    pub fn setType(self: *AudioNode, value: []const u8) void {
        const n = @min(value.len, self._type_buf.len);
        @memcpy(self._type_buf[0..n], value[0..n]);
        self._type_len = @intCast(n);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(AudioNode);
        pub const Meta = struct {
            pub const name = "AudioNode";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const connect = bridge.function(AudioNode.connect, .{});
        pub const start = bridge.function(AudioNode.start, .{});
        pub const stop = bridge.function(AudioNode.stop, .{});
        pub const frequency = bridge.accessor(AudioNode.getFrequency, null, .{});
        pub const threshold = bridge.accessor(AudioNode.getThreshold, null, .{});
        pub const knee = bridge.accessor(AudioNode.getKnee, null, .{});
        pub const ratio = bridge.accessor(AudioNode.getRatio, null, .{});
        pub const attack = bridge.accessor(AudioNode.getAttack, null, .{});
        pub const release = bridge.accessor(AudioNode.getRelease, null, .{});
        pub const @"type" = bridge.accessor(AudioNode.getType, AudioNode.setType, .{});
    };
};

const AudioDestinationNode = struct {
    _pad: bool = false,
    pub fn connect(_: *AudioDestinationNode, _: js.Value) void {}
    pub fn getMaxChannelCount(_: *const AudioDestinationNode) u32 {
        return 2;
    }
    pub const JsApi = struct {
        pub const bridge = js.Bridge(AudioDestinationNode);
        pub const Meta = struct {
            pub const name = "AudioDestinationNode";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const connect = bridge.function(AudioDestinationNode.connect, .{});
        pub const maxChannelCount = bridge.accessor(AudioDestinationNode.getMaxChannelCount, null, .{});
    };
};

const OscillatorNode = struct {
    // Zig orders fields by alignment, so a byte here would sit after
    // AudioNode and the oscillator address would still be `_frequency`.
    // The identity map keys by address; this word keeps them distinct so
    // `frequency.value` writes the real AudioParam.
    _pad: u64 = 0,
    _node: AudioNode = .{},

    comptime {
        if (@offsetOf(OscillatorNode, "_node") == 0) @compileError("oscillator address aliases its AudioParam");
    }

    pub fn connect(self: *OscillatorNode, dest: js.Value) void {
        self._node.connect(dest);
    }
    pub fn start(self: *OscillatorNode, when: ?f64) void {
        self._node.start(when);
    }
    pub fn stop(self: *OscillatorNode, when: ?f64) void {
        self._node.stop(when);
    }
    pub fn getFrequency(self: *OscillatorNode) *AudioParam {
        return self._node.getFrequency();
    }
    pub fn getType(self: *const OscillatorNode) []const u8 {
        return self._node.getType();
    }
    pub fn setType(self: *OscillatorNode, value: []const u8) void {
        self._node.setType(value);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(OscillatorNode);
        pub const Meta = struct {
            pub const name = "OscillatorNode";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const connect = bridge.function(OscillatorNode.connect, .{});
        pub const start = bridge.function(OscillatorNode.start, .{});
        pub const stop = bridge.function(OscillatorNode.stop, .{});
        pub const frequency = bridge.accessor(OscillatorNode.getFrequency, null, .{});
        pub const @"type" = bridge.accessor(OscillatorNode.getType, OscillatorNode.setType, .{});
    };
};

const DynamicsCompressorNode = struct {
    _node: AudioNode = .{},

    pub fn connect(self: *DynamicsCompressorNode, dest: js.Value) void {
        self._node.connect(dest);
    }
    pub fn getThreshold(self: *DynamicsCompressorNode) *AudioParam {
        return self._node.getThreshold();
    }
    pub fn getKnee(self: *DynamicsCompressorNode) *AudioParam {
        return self._node.getKnee();
    }
    pub fn getRatio(self: *DynamicsCompressorNode) *AudioParam {
        return self._node.getRatio();
    }
    pub fn getAttack(self: *DynamicsCompressorNode) *AudioParam {
        return self._node.getAttack();
    }
    pub fn getRelease(self: *DynamicsCompressorNode) *AudioParam {
        return self._node.getRelease();
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(DynamicsCompressorNode);
        pub const Meta = struct {
            pub const name = "DynamicsCompressorNode";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const connect = bridge.function(DynamicsCompressorNode.connect, .{});
        pub const threshold = bridge.accessor(DynamicsCompressorNode.getThreshold, null, .{});
        pub const knee = bridge.accessor(DynamicsCompressorNode.getKnee, null, .{});
        pub const ratio = bridge.accessor(DynamicsCompressorNode.getRatio, null, .{});
        pub const attack = bridge.accessor(DynamicsCompressorNode.getAttack, null, .{});
        pub const release = bridge.accessor(DynamicsCompressorNode.getRelease, null, .{});
    };
};

const AnalyserNode = struct {
    _pad: bool = false,

    pub fn connect(_: *AnalyserNode, _: js.Value) void {}
    pub fn getFftSize(_: *const AnalyserNode) u32 {
        return 2048;
    }
    pub fn getFrequencyBinCount(_: *const AnalyserNode) u32 {
        return 1024;
    }
    pub fn getMinDecibels(_: *const AnalyserNode) f64 {
        return -100;
    }
    pub fn getMaxDecibels(_: *const AnalyserNode) f64 {
        return -30;
    }
    pub fn getSmoothingTimeConstant(_: *const AnalyserNode) f64 {
        return 0.8;
    }
    pub fn getByteFrequencyData(_: *AnalyserNode, dest: []u8) void {
        fillByteSpectrum(dest);
    }
    pub fn getFloatFrequencyData(_: *AnalyserNode, dest: []f32) void {
        fillFloatSpectrum(dest);
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(AnalyserNode);
        pub const Meta = struct {
            pub const name = "AnalyserNode";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const connect = bridge.function(AnalyserNode.connect, .{});
        pub const fftSize = bridge.accessor(AnalyserNode.getFftSize, null, .{});
        pub const frequencyBinCount = bridge.accessor(AnalyserNode.getFrequencyBinCount, null, .{});
        pub const minDecibels = bridge.accessor(AnalyserNode.getMinDecibels, null, .{});
        pub const maxDecibels = bridge.accessor(AnalyserNode.getMaxDecibels, null, .{});
        pub const smoothingTimeConstant = bridge.accessor(AnalyserNode.getSmoothingTimeConstant, null, .{});
        pub const getByteFrequencyData = bridge.function(AnalyserNode.getByteFrequencyData, .{});
        pub const getFloatFrequencyData = bridge.function(AnalyserNode.getFloatFrequencyData, .{});
    };
};

const GainNode = struct {
    _gain: AudioParam = .{ ._value = 1 },

    pub fn connect(_: *GainNode, _: js.Value) void {}
    pub fn getGain(self: *GainNode) *AudioParam {
        return &self._gain;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(GainNode);
        pub const Meta = struct {
            pub const name = "GainNode";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
        pub const connect = bridge.function(GainNode.connect, .{});
        pub const gain = bridge.accessor(GainNode.getGain, null, .{});
    };
};

const AudioBuffer = struct {
    _length: u32,
    _sample_rate: f64,
    _channel: js.ArrayBufferRef(.float32).Global,

    pub fn getChannelData(self: *AudioBuffer, _: u32) js.ArrayBufferRef(.float32).Global {
        return self._channel;
    }

    pub fn getLength(self: *const AudioBuffer) u32 {
        return self._length;
    }

    pub fn getSampleRate(self: *const AudioBuffer) f64 {
        return self._sample_rate;
    }

    pub fn getNumberOfChannels(_: *const AudioBuffer) u32 {
        return 1;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(AudioBuffer);
        pub const Meta = struct {
            pub const name = "AudioBuffer";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const getChannelData = bridge.function(AudioBuffer.getChannelData, .{});
        pub const length = bridge.accessor(AudioBuffer.getLength, null, .{});
        pub const sampleRate = bridge.accessor(AudioBuffer.getSampleRate, null, .{});
        pub const numberOfChannels = bridge.accessor(AudioBuffer.getNumberOfChannels, null, .{});
    };
};

fn makeBuffer(ctx: *const OfflineAudioContext, length: u32, sample_rate: f64, exec: *Execution) !*AudioBuffer {
    const n: usize = if (length == 0) 1 else @min(length, 48_000);
    const local = exec.js.local.?;
    var data = local.createTypedArray(.float32, n);
    const samples = data.slice();
    const graph = measured.Graph{
        .length = @intCast(n),
        .sample_rate = sample_rate,
        .kind = if (ctx._oscillator) |osc| osc._node.getType() else "",
        .frequency = if (ctx._oscillator) |osc| osc._node._frequency._value else 0,
        .threshold = if (ctx._compressor) |c| c._node._threshold._value else 0,
        .knee = if (ctx._compressor) |c| c._node._knee._value else 0,
        .ratio = if (ctx._compressor) |c| c._node._ratio._value else 0,
        .attack = if (ctx._compressor) |c| c._node._attack._value else 0,
        .release = if (ctx._compressor) |c| c._node._release._value else 0,
        .has_oscillator = ctx._oscillator != null,
        .has_compressor = ctx._compressor != null,
    };
    const measured_hit = measured.fillAudio(samples, graph);
    if (!measured_hit) renderGraph(ctx, samples, sample_rate);
    var sum: f64 = 0;
    if (samples.len >= 5000) {
        for (samples[4500..5000]) |sample| sum += @abs(sample);
    }
    var audio_buf: [160]u8 = undefined;
    const kind_n = @min(graph.kind.len, 8);
    const audio_detail = std.fmt.bufPrint(&audio_buf, "hit={d} sum={d:.3} {s} {d:.0} n={d} thr={d:.0} k={d:.0} a={d:.3}", .{
        @intFromBool(measured_hit),
        sum,
        graph.kind[0..kind_n],
        graph.frequency,
        n,
        graph.threshold,
        graph.knee,
        graph.attack,
    }) catch "audio";
    @import("../sdk_trace.zig").tapCall("OfflineAudioContext.startRendering", "", audio_detail);
    const sr: u32 = if (sample_rate > 0 and sample_rate < 192_000) @intFromFloat(sample_rate) else 44100;
    if (media_wav.encodePcm16(exec.arena, data.slice(), sr)) |wav| {
        @import("../sdk_trace.zig").tapMedia(.{
            .kind = "audio",
            .source = "audio.startRendering",
            .mime = "audio/wav",
            .sample_rate = sr,
            .channels = 1,
            .samples = @intCast(n),
            .bytes = wav,
        });
    } else |_| {}
    return exec._factory.create(AudioBuffer{
        ._length = @intCast(n),
        ._sample_rate = sample_rate,
        ._channel = try data.persist(),
    });
}

const OfflineAudioContext = @This();

_length: u32 = 44100,
_sample_rate: f64 = 44100,
_destination: AudioDestinationNode = .{},
_compressor: ?*DynamicsCompressorNode = null,
_oscillator: ?*OscillatorNode = null,
_state: []const u8 = "suspended",

pub fn init(channels: u32, length: u32, sample_rate: f64, exec: *Execution) !*OfflineAudioContext {
    _ = channels;
    return exec._factory.create(OfflineAudioContext{
        ._length = if (length == 0) 44100 else length,
        ._sample_rate = if (sample_rate == 0) 44100 else sample_rate,
    });
}

pub fn createOscillator(self: *OfflineAudioContext, exec: *Execution) !*OscillatorNode {
    const node = try exec._factory.create(OscillatorNode{});
    self._oscillator = node;
    return node;
}

pub fn createDynamicsCompressor(self: *OfflineAudioContext, exec: *Execution) !*DynamicsCompressorNode {
    const node = try exec._factory.create(DynamicsCompressorNode{});
    self._compressor = node;
    return node;
}

pub fn createAnalyser(_: *OfflineAudioContext, exec: *Execution) !*AnalyserNode {
    return exec._factory.create(AnalyserNode{});
}

pub fn createGain(_: *OfflineAudioContext, exec: *Execution) !*GainNode {
    return exec._factory.create(GainNode{});
}

pub fn getDestination(self: *OfflineAudioContext) *AudioDestinationNode {
    return &self._destination;
}

pub fn getSampleRate(self: *const OfflineAudioContext) f64 {
    return self._sample_rate;
}

pub fn getCurrentTime(_: *const OfflineAudioContext) f64 {
    return 0;
}

pub fn startRendering(self: *OfflineAudioContext, exec: *Execution) !js.Promise {
    self._state = "closed";
    const buf = try makeBuffer(self, self._length, self._sample_rate, exec);
    return exec.js.local.?.resolvePromise(buf);
}

pub fn getState(self: *const OfflineAudioContext) []const u8 {
    return self._state;
}

pub const JsApi = struct {
    pub const bridge = js.Bridge(OfflineAudioContext);
    pub const Meta = struct {
        pub const name = "OfflineAudioContext";
        pub const constructor_alias = "webkitOfflineAudioContext";
        pub const prototype_chain = bridge.prototypeChain();
        pub var class_id: bridge.ClassId = undefined;
    };
    pub const constructor = bridge.constructor(OfflineAudioContext.init, .{});
    pub const createOscillator = bridge.function(OfflineAudioContext.createOscillator, .{});
    pub const createDynamicsCompressor = bridge.function(OfflineAudioContext.createDynamicsCompressor, .{});
    pub const createAnalyser = bridge.function(OfflineAudioContext.createAnalyser, .{});
    pub const createGain = bridge.function(OfflineAudioContext.createGain, .{});
    pub const destination = bridge.accessor(OfflineAudioContext.getDestination, null, .{});
    pub const sampleRate = bridge.accessor(OfflineAudioContext.getSampleRate, null, .{});
    pub const currentTime = bridge.accessor(OfflineAudioContext.getCurrentTime, null, .{});
    pub const state = bridge.accessor(OfflineAudioContext.getState, null, .{});
    pub const startRendering = bridge.function(OfflineAudioContext.startRendering, .{});
};

pub const AudioContext = struct {
    _inner: OfflineAudioContext = .{},

    pub fn init(exec: *Execution) !*AudioContext {
        return exec._factory.create(AudioContext{});
    }

    pub fn createOscillator(self: *AudioContext, exec: *Execution) !*OscillatorNode {
        return self._inner.createOscillator(exec);
    }

    pub fn createDynamicsCompressor(self: *AudioContext, exec: *Execution) !*DynamicsCompressorNode {
        return self._inner.createDynamicsCompressor(exec);
    }

    pub fn createAnalyser(self: *AudioContext, exec: *Execution) !*AnalyserNode {
        return self._inner.createAnalyser(exec);
    }

    pub fn createGain(self: *AudioContext, exec: *Execution) !*GainNode {
        return self._inner.createGain(exec);
    }

    pub fn getState(self: *const AudioContext) []const u8 {
        return self._inner.getState();
    }

    pub fn getDestination(self: *AudioContext) *AudioDestinationNode {
        return self._inner.getDestination();
    }

    pub fn getSampleRate(self: *const AudioContext) f64 {
        return self._inner.getSampleRate();
    }

    pub fn getCurrentTime(self: *const AudioContext) f64 {
        return self._inner.getCurrentTime();
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(AudioContext);
        pub const Meta = struct {
            pub const name = "AudioContext";
            // Chrome 153 has `AudioContext` only. The prefixed name is absent.
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const constructor = bridge.constructor(AudioContext.init, .{});
        pub const createOscillator = bridge.function(AudioContext.createOscillator, .{});
        pub const createDynamicsCompressor = bridge.function(AudioContext.createDynamicsCompressor, .{});
        pub const createAnalyser = bridge.function(AudioContext.createAnalyser, .{});
        pub const createGain = bridge.function(AudioContext.createGain, .{});
        pub const destination = bridge.accessor(AudioContext.getDestination, null, .{});
        pub const sampleRate = bridge.accessor(AudioContext.getSampleRate, null, .{});
        pub const currentTime = bridge.accessor(AudioContext.getCurrentTime, null, .{});
        pub const state = bridge.accessor(AudioContext.getState, null, .{});
    };
};
