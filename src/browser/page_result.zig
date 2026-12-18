//! Classify the main document separately from the success of browser execution.
//! Only a visible document is content. This does not validate an application's schema.
const std = @import("std");
const Frame = @import("Frame.zig");
const markdown = @import("markdown.zig");

pub const Result = enum {
    content,
    empty,
    challenge,
    access_denied,
    rate_limited,
    http_error,
    network_error,
    render_error,
};

fn response(status: u16, headers: []const Frame.HttpHeader) ?Result {
    for (headers) |h| {
        if (std.ascii.eqlIgnoreCase(h.name, "cf-mitigated") and
            std.ascii.eqlIgnoreCase(std.mem.trim(u8, h.value, &std.ascii.whitespace), "challenge")) return .challenge;
    }
    return switch (status) {
        401, 403 => .access_denied,
        429 => .rate_limited,
        204, 205 => .empty,
        0, 200...203, 206...299 => null,
        else => .http_error,
    };
}

pub fn classify(frame: ?*Frame, failure: ?anyerror) Result {
    const main = frame orelse return if (failure == null) .empty else .network_error;
    const meta = main.httpMetadata();
    if (response(meta.status orelse 0, meta.headers)) |result| return result;
    if (main._last_navigate_error != null) return .network_error;
    if (failure != null) return if (meta.status == null) .network_error else .render_error;
    if (meta.status == null and (std.mem.startsWith(u8, meta.url, "http:") or std.mem.startsWith(u8, meta.url, "https:"))) return .network_error;

    // Inspect the render tree, not the serialized HTML or an arbitrary selector.
    // A page with just a title, styles or hidden scripts is still empty.
    var buffer: [1024]u8 = undefined;
    var writer = std.Io.Writer.fixed(&buffer);
    markdown.dump(main.window._document.asNode(), .{ .max_bytes = 768, .strip = .{ .invisible = true } }, &writer, main) catch return .render_error;
    if (std.mem.trim(u8, writer.buffered(), &std.ascii.whitespace).len > 0) return .content;
    return if (main._page.js_error_count != 0) .render_error else .empty;
}

test "PageResult: response policy takes priority over body" {
    const headers = [_]Frame.HttpHeader{.{ .name = "Cf-Mitigated", .value = " challenge " }};
    try std.testing.expectEqual(Result.challenge, response(200, &headers).?);
    try std.testing.expectEqual(Result.challenge, response(403, &headers).?);
    try std.testing.expectEqual(Result.access_denied, response(403, &.{}).?);
    try std.testing.expectEqual(Result.rate_limited, response(429, &.{}).?);
    try std.testing.expectEqual(Result.empty, response(204, &.{}).?);
    try std.testing.expectEqual(Result.http_error, response(503, &.{}).?);
    try std.testing.expectEqual(Result.network_error, classify(null, error.CouldntConnect));
    try std.testing.expect(response(200, &.{}) == null);
}
