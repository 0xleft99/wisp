// Chrome CompressionStream / DecompressionStream.
// Yuanbao compresses a report inside a worker. A name-only constructor throws
// "Illegal Constructor"; a missing name throws "CompressionStream is not defined".

const std = @import("std");
const js = @import("../../js/js.zig");
const TransformStream = @import("TransformStream.zig");
const ReadableStream = @import("ReadableStream.zig");
const WritableStream = @import("WritableStream.zig");

const flate = std.compress.flate;
const Allocator = std.mem.Allocator;
const Execution = js.Execution;

const Mode = enum { compress, decompress };

const State = struct {
    mode: Mode,
    container: flate.Container,
    pending: std.ArrayList(u8),
    arena: Allocator,
    transform: *TransformStream,

    fn create(format: []const u8, mode: Mode, exec: *const Execution) !*State {
        const container = parseFormat(format) orelse return error.TypeError;
        const state = try exec._factory.create(State{
            .mode = mode,
            .container = container,
            .pending = .empty,
            .arena = exec.arena,
            .transform = undefined,
        });
        const transform = try TransformStream.initWithZigTransform(&onWrite, exec);
        state.transform = transform;
        transform._controller._user = state;
        transform._controller._zig_flush_fn = &onFlush;
        return state;
    }
};

fn parseFormat(format: []const u8) ?flate.Container {
    if (std.mem.eql(u8, format, "gzip")) return .gzip;
    // The streams spec's "deflate" is the zlib wrapper, not raw deflate.
    if (std.mem.eql(u8, format, "deflate")) return .zlib;
    if (std.mem.eql(u8, format, "deflate-raw")) return .raw;
    return null;
}

fn chunkBytes(chunk: js.Value) ![]const u8 {
    if (chunk.isTypedArray() or chunk.isArrayBufferView() or chunk.isArrayBuffer() or chunk.isString() != null) {
        return chunk.toStringSmart();
    }
    return error.TypeError;
}

fn onWrite(controller: *TransformStream.DefaultController, chunk: js.Value) !void {
    const state: *State = @ptrCast(@alignCast(controller._user orelse return error.TypeError));
    const bytes = try chunkBytes(chunk);
    try state.pending.appendSlice(state.arena, bytes);
}

fn onFlush(controller: *TransformStream.DefaultController) !void {
    const state: *State = @ptrCast(@alignCast(controller._user orelse return error.TypeError));
    const out = switch (state.mode) {
        .compress => try deflate(state.arena, state.container, state.pending.items),
        .decompress => try inflate(state.arena, state.container, state.pending.items),
    };
    state.pending.clearRetainingCapacity();
    try controller.enqueue(.{ .uint8array = .{ .values = out } });
}

fn deflate(allocator: Allocator, container: flate.Container, input: []const u8) ![]u8 {
    // The flate writer emits the container header directly into its output
    // buffer. A zero-capacity allocating writer violates its init contract.
    var out = try std.Io.Writer.Allocating.initCapacity(allocator, 4096);
    defer out.deinit();
    const window = try allocator.alloc(u8, flate.max_window_len);
    defer allocator.free(window);
    {
        var compressed = try flate.Compress.init(&out.writer, window, container, .default);
        try compressed.writer.writeAll(input);
        try compressed.finish();
    }
    return allocator.dupe(u8, out.written());
}

fn inflate(allocator: Allocator, container: flate.Container, input: []const u8) ![]u8 {
    if (input.len == 0) return allocator.dupe(u8, &.{});
    var reader: std.Io.Reader = .fixed(input);
    const window = try allocator.alloc(u8, flate.max_window_len);
    defer allocator.free(window);
    var decompressed: flate.Decompress = .init(&reader, container, window);
    var out: std.Io.Writer.Allocating = .init(allocator);
    defer out.deinit();
    _ = decompressed.reader.streamRemaining(&out.writer) catch return error.TypeError;
    if (decompressed.err != null) return error.TypeError;
    return allocator.dupe(u8, out.written());
}

pub const CompressionStream = struct {
    _state: *State,

    pub fn init(format: []const u8, exec: *const Execution) !CompressionStream {
        if (std.c.getenv("LP_EMS_DEBUG") != null) std.debug.print("EMS_CS new compress {s}\n", .{format});
        return .{ ._state = try State.create(format, .compress, exec) };
    }

    pub fn getReadable(self: *const CompressionStream) *ReadableStream {
        return self._state.transform.getReadable();
    }

    pub fn getWritable(self: *const CompressionStream) *WritableStream {
        return self._state.transform.getWritable();
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(CompressionStream);
        pub const Meta = struct {
            pub const name = "CompressionStream";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const constructor = bridge.constructor(CompressionStream.init, .{});
        pub const readable = bridge.accessor(CompressionStream.getReadable, null, .{});
        pub const writable = bridge.accessor(CompressionStream.getWritable, null, .{});
    };
};

pub const DecompressionStream = struct {
    _state: *State,

    pub fn init(format: []const u8, exec: *const Execution) !DecompressionStream {
        return .{ ._state = try State.create(format, .decompress, exec) };
    }

    pub fn getReadable(self: *const DecompressionStream) *ReadableStream {
        return self._state.transform.getReadable();
    }

    pub fn getWritable(self: *const DecompressionStream) *WritableStream {
        return self._state.transform.getWritable();
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(DecompressionStream);
        pub const Meta = struct {
            pub const name = "DecompressionStream";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const constructor = bridge.constructor(DecompressionStream.init, .{});
        pub const readable = bridge.accessor(DecompressionStream.getReadable, null, .{});
        pub const writable = bridge.accessor(DecompressionStream.getWritable, null, .{});
    };
};

pub fn registerTypes() []const type {
    return &.{ CompressionStream, DecompressionStream };
}

test "gzip roundtrip" {
    const allocator = std.testing.allocator;
    const raw = "yuanbao";
    const gzipped = try deflate(allocator, .gzip, raw);
    defer allocator.free(gzipped);
    const plain = try inflate(allocator, .gzip, gzipped);
    defer allocator.free(plain);
    try std.testing.expectEqualStrings(raw, plain);
}
