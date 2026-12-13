// Request hooks for embed / agent / SDK: listen, rewrite, fulfill, pause, abort.
// First matching rule wins. Default resource filter is xhr+fetch so document
// navigations are not rewritten unless the rule says so.

const std = @import("std");

const Client = @import("HttpClient.zig");
const http = @import("http.zig");
const js_regex = @import("js_regex.zig");

const Transfer = Client.Transfer;
const Allocator = std.mem.Allocator;

pub const Action = enum { listen, modify, fulfill, pause, abort };
pub const MatchKind = enum { glob, regex, exact };

pub const max_hits: usize = 64;
pub const max_hit_body: usize = 8192;

pub const Disposition = enum { proceed, parked, resolved };

pub const Header = struct {
    name: []u8,
    value: []u8,
};

pub const Hit = struct {
    id: u32,
    rule_id: u32,
    action: Action,
    method: []u8,
    url: []u8,
    resource: []u8,
    headers: []Header = &.{},
    body: ?[]u8 = null,
};

pub const Rule = struct {
    id: u32,
    url: []u8,
    resource: []u8,
    match: MatchKind = .glob,
    ignore_case: bool = false,
    method: ?http.Method = null,
    action: Action,
    set_url: ?[]u8 = null,
    set_method: ?http.Method = null,
    set_headers: []Header = &.{},
    add_headers: []Header = &.{},
    set_body: ?[]u8 = null,
    status: u16 = 200,
    response_headers: []Header = &.{},
    response_body: ?[]u8 = null,
};

pub const State = struct {
    allocator: Allocator = undefined,
    rules: std.ArrayList(Rule) = .empty,
    paused: std.ArrayList(u32) = .empty,
    hits: std.ArrayList(Hit) = .empty,
    next_id: u32 = 1,
    ready: bool = false,

    pub fn init(allocator: Allocator) State {
        return .{ .allocator = allocator, .ready = true };
    }

    pub fn ensure(self: *State, allocator: Allocator) void {
        if (!self.ready) self.* = .init(allocator);
    }

    pub fn deinit(self: *State) void {
        if (!self.ready) return;
        self.clear();
        self.paused.deinit(self.allocator);
        self.hits.deinit(self.allocator);
        self.rules.deinit(self.allocator);
        self.ready = false;
    }

    pub fn active(self: *const State) bool {
        return self.ready and self.rules.items.len > 0;
    }

    pub fn clear(self: *State) void {
        if (!self.ready) return;
        for (self.rules.items) |rule| freeRule(self.allocator, rule);
        self.rules.clearRetainingCapacity();
        self.paused.clearRetainingCapacity();
        self.clearHits();
    }

    fn clearHits(self: *State) void {
        for (self.hits.items) |hit| freeHit(self.allocator, hit);
        self.hits.clearRetainingCapacity();
    }

    pub fn addJson(self: *State, json: []const u8) !u32 {
        if (!self.ready) return error.InvalidParams;
        const parsed = std.json.parseFromSlice(RuleJson, self.allocator, json, .{
            .ignore_unknown_fields = true,
        }) catch return error.InvalidParams;
        defer parsed.deinit();
        return self.addParsed(parsed.value);
    }

    pub fn addParsed(self: *State, src: RuleJson) !u32 {
        if (!self.ready) return error.InvalidParams;
        if (src.url.len == 0) return error.InvalidParams;
        const action = parseAction(src.action) orelse return error.InvalidParams;
        const parsed_url = try parseUrlMatch(src.url, src.match, src.flags);
        if (parsed_url.kind == .regex) {
            js_regex.validate(self.allocator, parsed_url.pattern) catch |err| switch (err) {
                error.OutOfMemory => return error.OutOfMemory,
                error.InvalidRegex => return error.InvalidParams,
            };
        }
        var rule: Rule = .{
            .id = self.next_id,
            .url = try self.allocator.dupe(u8, parsed_url.pattern),
            .resource = try self.allocator.dupe(u8, if (src.resource.len == 0) defaultResource(action) else src.resource),
            .match = parsed_url.kind,
            .ignore_case = parsed_url.ignore_case,
            .method = if (src.method) |m| parseMethod(m) orelse return error.InvalidParams else null,
            .action = action,
            .status = src.status,
        };
        errdefer freeRule(self.allocator, rule);

        if (src.setUrl) |u| rule.set_url = try self.allocator.dupe(u8, u);
        if (src.setMethod) |m| rule.set_method = parseMethod(m) orelse return error.InvalidParams;
        if (src.setBody) |b| rule.set_body = try self.allocator.dupe(u8, b);
        if (src.body) |b| rule.response_body = try self.allocator.dupe(u8, b);
        if (src.setHeaders) |v| rule.set_headers = try dupeHeaders(self.allocator, v);
        if (src.addHeaders) |v| rule.add_headers = try dupeHeaders(self.allocator, v);
        if (src.headers) |v| rule.response_headers = try dupeHeaders(self.allocator, v);

        try self.rules.append(self.allocator, rule);
        self.next_id += 1;
        return rule.id;
    }

    pub fn apply(self: *State, transfer: *Transfer) !Disposition {
        if (!self.active()) return .proceed;
        if (transfer.req.internal) return .proceed;
        const rule = self.firstMatch(transfer) orelse return .proceed;
        self.recordHit(transfer, rule);
        return self.applyRule(transfer, rule);
    }

    pub fn writeRules(self: *const State, w: *std.Io.Writer) !void {
        try w.writeByte('[');
        if (self.ready) {
            for (self.rules.items, 0..) |rule, i| {
                if (i > 0) try w.writeByte(',');
                try writeRule(w, rule);
            }
        }
        try w.writeByte(']');
    }

    pub fn writePending(self: *State, client: *Client, w: *std.Io.Writer) !void {
        try w.writeByte('[');
        var first = true;
        if (self.ready) {
            var i: usize = 0;
            while (i < self.paused.items.len) {
                const id = self.paused.items[i];
                const transfer = client.findTransfer(id) orelse {
                    _ = self.paused.orderedRemove(i);
                    continue;
                };
                if (!first) try w.writeByte(',');
                first = false;
                try writeTransfer(w, transfer);
                i += 1;
            }
        }
        try w.writeByte(']');
    }

    pub fn writeHits(self: *const State, w: *std.Io.Writer) !void {
        try w.writeByte('[');
        if (self.ready) {
            for (self.hits.items, 0..) |hit, i| {
                if (i > 0) try w.writeByte(',');
                try writeHit(w, hit);
            }
        }
        try w.writeByte(']');
    }

    pub fn writeOne(self: *State, client: *Client, id: u32, w: *std.Io.Writer) !void {
        if (!self.ready) return error.RequestNotFound;
        if (client.findTransfer(id)) |transfer| {
            try writeTransfer(w, transfer);
            return;
        }
        for (self.hits.items) |hit| {
            if (hit.id == id) {
                try writeHit(w, hit);
                return;
            }
        }
        return error.RequestNotFound;
    }

    pub fn continueId(self: *State, client: *Client, id: u32, json: []const u8) !void {
        const transfer = try self.takePaused(client, id);
        if (json.len > 0) try applyJsonPatch(transfer, json);
        try client.continueIntercepted(transfer);
    }

    pub fn fulfillId(self: *State, client: *Client, id: u32, json: []const u8) !void {
        const transfer = try self.takePaused(client, id);
        const parsed = std.json.parseFromSlice(FulfillJson, transfer.arena.allocator(), json, .{
            .ignore_unknown_fields = true,
        }) catch return error.InvalidParams;
        defer parsed.deinit();
        const arena = transfer.arena.allocator();
        var owned: []Header = &.{};
        if (parsed.value.headers) |h| owned = try dupeHeaders(arena, h);
        const headers = try toHttp(arena, owned);
        try client.fulfillIntercepted(transfer, parsed.value.status, headers, parsed.value.body);
    }

    pub fn failId(self: *State, client: *Client, id: u32) !void {
        const transfer = try self.takePaused(client, id);
        transfer.abortParked(error.TransferCanceled);
    }

    fn takePaused(self: *State, client: *Client, id: u32) !*Transfer {
        if (!self.ready) return error.RequestNotFound;
        var i: usize = 0;
        while (i < self.paused.items.len) : (i += 1) {
            if (self.paused.items[i] == id) {
                _ = self.paused.orderedRemove(i);
                return client.findTransfer(id) orelse error.RequestNotFound;
            }
        }
        return error.RequestNotFound;
    }

    fn firstMatch(self: *const State, transfer: *const Transfer) ?*const Rule {
        return self.firstMatchExcept(transfer, 0);
    }

    fn firstMatchExcept(self: *const State, transfer: *const Transfer, skip_id: u32) ?*const Rule {
        for (self.rules.items) |*rule| {
            if (skip_id != 0 and rule.id == skip_id) continue;
            if (self.ruleMatches(rule, transfer)) return rule;
        }
        return null;
    }

    fn ruleMatches(self: *const State, rule: *const Rule, transfer: *const Transfer) bool {
        if (rule.method) |m| {
            if (m != transfer.req.method) return false;
        }
        if (!matchResource(rule.resource, transfer.req.resource_type)) return false;
        return urlMatches(self.allocator, rule, transfer.req.url);
    }

    fn applyRule(self: *State, transfer: *Transfer, rule: *const Rule) !Disposition {
        return self.applyRuleDepth(transfer, rule, 0);
    }

    fn applyRuleDepth(self: *State, transfer: *Transfer, rule: *const Rule, depth: u8) !Disposition {
        switch (rule.action) {
            .listen => return .proceed,
            .modify => {
                try applyPatch(transfer, .{
                    .set_url = rule.set_url,
                    .set_method = rule.set_method,
                    .set_headers = rule.set_headers,
                    .add_headers = rule.add_headers,
                    .set_body = rule.set_body,
                });
                if (depth < 8) {
                    if (self.firstMatchExcept(transfer, rule.id)) |next| {
                        self.recordHit(transfer, next);
                        return self.applyRuleDepth(transfer, next, depth + 1);
                    }
                }
                return .proceed;
            },
            .fulfill => {
                try fulfillRule(transfer, rule);
                return .resolved;
            },
            .pause => {
                try self.paused.append(self.allocator, transfer.id);
                return .parked;
            },
            .abort => {
                transfer.failAsync(error.TransferCanceled);
                return .resolved;
            },
        }
    }

    fn recordHit(self: *State, transfer: *const Transfer, rule: *const Rule) void {
        if (self.hits.items.len >= max_hits) {
            const old = self.hits.orderedRemove(0);
            freeHit(self.allocator, old);
        }
        const method = self.allocator.dupe(u8, @tagName(transfer.req.method)) catch return;
        const url = self.allocator.dupe(u8, transfer.req.url) catch {
            self.allocator.free(method);
            return;
        };
        const resource = self.allocator.dupe(u8, @tagName(transfer.req.resource_type)) catch {
            self.allocator.free(method);
            self.allocator.free(url);
            return;
        };
        var headers: []Header = &.{};
        if (dupeReqHeaders(self.allocator, transfer.req_headers.items)) |h| {
            headers = h;
        } else |_| {}
        var body: ?[]u8 = null;
        if (transfer.req.body) |src| {
            const keep = src[0..@min(src.len, max_hit_body)];
            body = self.allocator.dupe(u8, keep) catch null;
        }
        self.hits.append(self.allocator, .{
            .id = transfer.id,
            .rule_id = rule.id,
            .action = rule.action,
            .method = method,
            .url = url,
            .resource = resource,
            .headers = headers,
            .body = body,
        }) catch {
            freeHit(self.allocator, .{
                .id = transfer.id,
                .rule_id = rule.id,
                .action = rule.action,
                .method = method,
                .url = url,
                .resource = resource,
                .headers = headers,
                .body = body,
            });
        };
    }
};

pub const RuleJson = struct {
    url: []const u8,
    resource: []const u8 = "",
    method: ?[]const u8 = null,
    action: []const u8 = "listen",
    match: []const u8 = "",
    flags: []const u8 = "",
    setUrl: ?[]const u8 = null,
    setMethod: ?[]const u8 = null,
    setHeaders: ?std.json.Value = null,
    addHeaders: ?std.json.Value = null,
    setBody: ?[]const u8 = null,
    status: u16 = 200,
    headers: ?std.json.Value = null,
    body: ?[]const u8 = null,
};

const PatchJson = struct {
    setUrl: ?[]const u8 = null,
    setMethod: ?[]const u8 = null,
    setHeaders: ?std.json.Value = null,
    addHeaders: ?std.json.Value = null,
    setBody: ?[]const u8 = null,
};

const FulfillJson = struct {
    status: u16 = 200,
    headers: ?std.json.Value = null,
    body: ?[]const u8 = null,
};

const Patch = struct {
    set_url: ?[]const u8 = null,
    set_method: ?http.Method = null,
    set_headers: []const Header = &.{},
    add_headers: []const Header = &.{},
    set_body: ?[]const u8 = null,
};

fn applyJsonPatch(transfer: *Transfer, json: []const u8) !void {
    const parsed = std.json.parseFromSlice(PatchJson, transfer.arena.allocator(), json, .{
        .ignore_unknown_fields = true,
    }) catch return error.InvalidParams;
    defer parsed.deinit();
    const v = parsed.value;
    var set_headers: []Header = &.{};
    var add_headers: []Header = &.{};
    if (v.setHeaders) |h| set_headers = try dupeHeaders(transfer.arena.allocator(), h);
    if (v.addHeaders) |h| add_headers = try dupeHeaders(transfer.arena.allocator(), h);
    try applyPatch(transfer, .{
        .set_url = v.setUrl,
        .set_method = if (v.setMethod) |m| parseMethod(m) orelse return error.InvalidParams else null,
        .set_headers = set_headers,
        .add_headers = add_headers,
        .set_body = v.setBody,
    });
}

fn applyPatch(transfer: *Transfer, patch: Patch) !void {
    const arena = transfer.arena.allocator();
    if (patch.set_url) |url| {
        transfer.req.url = try arena.dupeZ(u8, url);
    }
    if (patch.set_method) |method| {
        transfer.req.method = method;
    }
    for (patch.set_headers) |hdr| {
        try transfer.setHeader(hdr.name, hdr.value, .{ .source = .cdp });
    }
    for (patch.add_headers) |hdr| {
        try transfer.appendHeader(hdr.name, hdr.value, .{ .source = .cdp });
    }
    if (patch.set_body) |body| {
        transfer.req.body = try arena.dupe(u8, body);
    }
}

fn fulfillRule(transfer: *Transfer, rule: *const Rule) !void {
    const arena = transfer.arena.allocator();
    const headers = try toHttp(arena, rule.response_headers);
    try transfer.fulfillNow(rule.status, headers, rule.response_body);
}

fn toHttp(arena: Allocator, src: []const Header) ![]http.Header {
    const out = try arena.alloc(http.Header, src.len);
    for (src, out) |h, *d| {
        d.* = .{ .name = h.name, .value = h.value };
    }
    return out;
}

fn dupeHeaders(allocator: Allocator, value: std.json.Value) ![]Header {
    switch (value) {
        .null => return &.{},
        .object => |obj| {
            const out = try allocator.alloc(Header, obj.count());
            errdefer allocator.free(out);
            var i: usize = 0;
            var it = obj.iterator();
            while (it.next()) |e| {
                const v = switch (e.value_ptr.*) {
                    .string => |s| s,
                    else => return error.InvalidParams,
                };
                out[i] = .{
                    .name = try allocator.dupe(u8, e.key_ptr.*),
                    .value = try allocator.dupe(u8, v),
                };
                i += 1;
            }
            return out;
        },
        else => return error.InvalidParams,
    }
}

const ParsedUrl = struct {
    pattern: []const u8,
    kind: MatchKind,
    ignore_case: bool,
};

fn parseUrlMatch(url: []const u8, match_field: []const u8, flags_field: []const u8) !ParsedUrl {
    var kind = parseMatchKind(match_field) orelse return error.InvalidParams;
    var pattern = url;
    var ignore_case = flagsHasI(flags_field);
    if (splitRegexLiteral(url)) |lit| {
        const auto = kind == .glob and match_field.len == 0 and (lit.flags.len > 0 or looksLikeRegex(lit.pattern));
        if (kind == .regex or auto) {
            kind = .regex;
            pattern = lit.pattern;
            if (flagsHasI(lit.flags)) ignore_case = true;
        }
    }
    return .{ .pattern = pattern, .kind = kind, .ignore_case = ignore_case };
}

fn parseMatchKind(s: []const u8) ?MatchKind {
    if (s.len == 0 or std.ascii.eqlIgnoreCase(s, "glob") or std.ascii.eqlIgnoreCase(s, "wildcard")) return .glob;
    if (std.ascii.eqlIgnoreCase(s, "regex") or std.ascii.eqlIgnoreCase(s, "re") or std.ascii.eqlIgnoreCase(s, "regexp")) return .regex;
    if (std.ascii.eqlIgnoreCase(s, "exact") or std.ascii.eqlIgnoreCase(s, "full") or std.ascii.eqlIgnoreCase(s, "literal")) return .exact;
    return null;
}

fn flagsHasI(flags: []const u8) bool {
    return std.mem.indexOfScalar(u8, flags, 'i') != null or std.mem.indexOfScalar(u8, flags, 'I') != null;
}

const RegexLiteral = struct { pattern: []const u8, flags: []const u8 };

fn splitRegexLiteral(url: []const u8) ?RegexLiteral {
    if (url.len < 2 or url[0] != '/') return null;
    var i = url.len;
    while (i > 1) {
        i -= 1;
        if (url[i] != '/') continue;
        const flags = url[i + 1 ..];
        for (flags) |c| {
            switch (c) {
                'i', 'I', 'g', 'G', 'm', 'M', 's', 'S' => {},
                else => return null,
            }
        }
        return .{ .pattern = url[1..i], .flags = flags };
    }
    return null;
}

fn looksLikeRegex(pat: []const u8) bool {
    var i: usize = 0;
    while (i < pat.len) {
        if (pat[i] == '\\' and i + 1 < pat.len) {
            switch (pat[i + 1]) {
                'd', 'D', 'w', 'W', 's', 'S' => return true,
                else => {
                    i += 2;
                    continue;
                },
            }
        }
        switch (pat[i]) {
            '(', '[', '|' => return true,
            else => {},
        }
        i += 1;
    }
    return false;
}

fn urlMatches(allocator: Allocator, rule: *const Rule, url: []const u8) bool {
    return switch (rule.match) {
        .exact => std.mem.eql(u8, rule.url, url),
        .glob => wildcardMatch(rule.url, url),
        .regex => js_regex.search(allocator, rule.url, url, rule.ignore_case) catch false,
    };
}

fn dupeReqHeaders(allocator: Allocator, src: anytype) ![]Header {
    if (src.len == 0) return &.{};
    const out = try allocator.alloc(Header, src.len);
    errdefer allocator.free(out);
    var n: usize = 0;
    errdefer {
        var i: usize = 0;
        while (i < n) : (i += 1) {
            allocator.free(out[i].name);
            allocator.free(out[i].value);
        }
    }
    for (src) |hdr| {
        out[n] = .{
            .name = try allocator.dupe(u8, hdr.name),
            .value = try allocator.dupe(u8, hdr.value),
        };
        n += 1;
    }
    return out;
}

fn freeHit(allocator: Allocator, hit: Hit) void {
    allocator.free(hit.method);
    allocator.free(hit.url);
    allocator.free(hit.resource);
    if (hit.body) |b| allocator.free(b);
    freeHeaders(allocator, hit.headers);
}

fn freeRule(allocator: Allocator, rule: Rule) void {
    allocator.free(rule.url);
    allocator.free(rule.resource);
    if (rule.set_url) |s| allocator.free(s);
    if (rule.set_body) |s| allocator.free(s);
    if (rule.response_body) |s| allocator.free(s);
    freeHeaders(allocator, rule.set_headers);
    freeHeaders(allocator, rule.add_headers);
    freeHeaders(allocator, rule.response_headers);
}

fn freeHeaders(allocator: Allocator, headers: []Header) void {
    if (headers.len == 0) return;
    for (headers) |h| {
        allocator.free(h.name);
        allocator.free(h.value);
    }
    allocator.free(headers);
}

fn parseAction(s: []const u8) ?Action {
    if (std.ascii.eqlIgnoreCase(s, "listen")) return .listen;
    if (std.ascii.eqlIgnoreCase(s, "modify")) return .modify;
    if (std.ascii.eqlIgnoreCase(s, "fulfill")) return .fulfill;
    if (std.ascii.eqlIgnoreCase(s, "pause")) return .pause;
    if (std.ascii.eqlIgnoreCase(s, "abort")) return .abort;
    return null;
}

fn parseMethod(s: []const u8) ?http.Method {
    if (s.len == 0 or s.len > 16) return null;
    var buf: [16]u8 = undefined;
    for (s, 0..) |c, i| buf[i] = std.ascii.toUpper(c);
    return std.meta.stringToEnum(http.Method, buf[0..s.len]);
}

fn defaultResource(action: Action) []const u8 {
    return if (action == .listen) "xhr,fetch,document,script,image" else "xhr,fetch";
}

fn matchResource(filter: []const u8, rt: Client.Request.ResourceType) bool {
    if (filter.len == 0 or std.mem.eql(u8, filter, "*")) return true;
    const name = @tagName(rt);
    var it = std.mem.splitScalar(u8, filter, ',');
    while (it.next()) |part| {
        const p = std.mem.trim(u8, part, " \t");
        if (p.len == 0) continue;
        if (std.mem.eql(u8, p, "*") or std.ascii.eqlIgnoreCase(p, name)) return true;
        if (std.ascii.eqlIgnoreCase(p, "media") and (rt == .image or rt == .fetch)) return true;
    }
    return false;
}

fn writeRule(w: *std.Io.Writer, rule: Rule) !void {
    try w.writeAll("{\"id\":");
    try w.print("{d}", .{rule.id});
    try w.writeAll(",\"url\":");
    try std.json.Stringify.value(rule.url, .{}, w);
    try w.writeAll(",\"resource\":");
    try std.json.Stringify.value(rule.resource, .{}, w);
    try w.writeAll(",\"action\":");
    try std.json.Stringify.value(@tagName(rule.action), .{}, w);
    try w.writeAll(",\"match\":");
    try std.json.Stringify.value(@tagName(rule.match), .{}, w);
    if (rule.ignore_case) try w.writeAll(",\"flags\":\"i\"");
    if (rule.method) |m| {
        try w.writeAll(",\"method\":");
        try std.json.Stringify.value(@tagName(m), .{}, w);
    }
    if (rule.action == .fulfill) {
        try w.writeAll(",\"status\":");
        try w.print("{d}", .{rule.status});
    }
    try w.writeByte('}');
}

fn writeTransfer(w: *std.Io.Writer, transfer: *const Transfer) !void {
    try w.writeAll("{\"id\":");
    try w.print("{d}", .{transfer.id});
    try w.writeAll(",\"method\":");
    try std.json.Stringify.value(@tagName(transfer.req.method), .{}, w);
    try w.writeAll(",\"url\":");
    try std.json.Stringify.value(transfer.req.url, .{}, w);
    try w.writeAll(",\"type\":");
    try std.json.Stringify.value(@tagName(transfer.req.resource_type), .{}, w);
    try w.writeAll(",\"headers\":[");
    for (transfer.req_headers.items, 0..) |hdr, i| {
        if (i > 0) try w.writeByte(',');
        try w.writeByte('[');
        try std.json.Stringify.value(hdr.name, .{}, w);
        try w.writeByte(',');
        try std.json.Stringify.value(hdr.value, .{}, w);
        try w.writeByte(']');
    }
    try w.writeAll("],\"body\":");
    if (transfer.req.body) |body| {
        const cap = @min(body.len, 8192);
        try std.json.Stringify.value(body[0..cap], .{}, w);
        if (body.len > cap) try w.writeAll(",\"bodyTruncated\":true");
    } else {
        try w.writeAll("null");
    }
    try w.writeByte('}');
}

fn writeHit(w: *std.Io.Writer, hit: Hit) !void {
    try w.writeAll("{\"id\":");
    try w.print("{d}", .{hit.id});
    try w.writeAll(",\"ruleId\":");
    try w.print("{d}", .{hit.rule_id});
    try w.writeAll(",\"action\":");
    try std.json.Stringify.value(@tagName(hit.action), .{}, w);
    try w.writeAll(",\"method\":");
    try std.json.Stringify.value(hit.method, .{}, w);
    try w.writeAll(",\"url\":");
    try std.json.Stringify.value(hit.url, .{}, w);
    try w.writeAll(",\"type\":");
    try std.json.Stringify.value(hit.resource, .{}, w);
    try w.writeAll(",\"headers\":[");
    for (hit.headers, 0..) |hdr, i| {
        if (i > 0) try w.writeByte(',');
        try w.writeByte('[');
        try std.json.Stringify.value(hdr.name, .{}, w);
        try w.writeByte(',');
        try std.json.Stringify.value(hdr.value, .{}, w);
        try w.writeByte(']');
    }
    try w.writeAll("],\"body\":");
    if (hit.body) |body| {
        try std.json.Stringify.value(body, .{}, w);
    } else {
        try w.writeAll("null");
    }
    try w.writeByte('}');
}

// RequestPattern-style glob: '*' is any run, '?' one char, '\' escapes.
pub fn wildcardMatch(pattern: []const u8, value: []const u8) bool {
    var value_index: usize = 0;
    var pattern_index: usize = 0;
    var star_index: ?usize = null;
    var star_value_index: usize = 0;

    while (value_index < value.len) {
        if (pattern_index < pattern.len) {
            switch (pattern[pattern_index]) {
                '*' => {
                    pattern_index += 1;
                    star_index = pattern_index;
                    star_value_index = value_index;
                    continue;
                },
                '?' => {
                    pattern_index += 1;
                    value_index += 1;
                    continue;
                },
                else => |c| {
                    var literal = c;
                    var advance: usize = 1;
                    if (c == '\\' and pattern_index + 1 < pattern.len) {
                        literal = pattern[pattern_index + 1];
                        advance = 2;
                    }
                    if (literal == value[value_index]) {
                        pattern_index += advance;
                        value_index += 1;
                        continue;
                    }
                },
            }
        }

        const star = star_index orelse return false;
        pattern_index = star;
        star_value_index += 1;
        value_index = star_value_index;
    }

    while (pattern_index < pattern.len and pattern[pattern_index] == '*') {
        pattern_index += 1;
    }
    return pattern_index == pattern.len;
}

test "net_hook: wildcardMatch" {
    try std.testing.expect(wildcardMatch("*", "https://hook.test/a"));
    try std.testing.expect(wildcardMatch("*hook.test*", "https://hook.test/api/check"));
    try std.testing.expect(wildcardMatch("https://hook.test/*", "https://hook.test/api"));
    try std.testing.expect(!wildcardMatch("https://hook.test/*", "https://other.test/api"));
    try std.testing.expect(wildcardMatch("*/xhr*", "http://127.0.0.1:9582/xhr/json"));
}

test "net_hook: addJson and writeRules" {
    var state = State.init(std.testing.allocator);
    defer state.deinit();

    const id = try state.addJson(
        \\{"url":"*hook.test*","action":"fulfill","status":201,"body":"{\"ok\":true}"}
    );
    try std.testing.expectEqual(@as(u32, 1), id);
    try std.testing.expect(state.active());

    var aw: std.Io.Writer.Allocating = .init(std.testing.allocator);
    defer aw.deinit();
    try state.writeRules(&aw.writer);
    try std.testing.expect(std.mem.indexOf(u8, aw.written(), "\"action\":\"fulfill\"") != null);
    try std.testing.expect(std.mem.indexOf(u8, aw.written(), "hook.test") != null);
}

test "net_hook: resource and method filters" {
    try std.testing.expect(matchResource("xhr,fetch", .xhr));
    try std.testing.expect(matchResource("xhr,fetch", .fetch));
    try std.testing.expect(!matchResource("xhr,fetch", .document));
    try std.testing.expect(matchResource("*", .document));
    try std.testing.expect(matchResource("document,script,media", .document));
    try std.testing.expect(matchResource("document,script,media", .script));
    try std.testing.expect(matchResource("media", .image));
    try std.testing.expect(matchResource("media", .fetch));
    try std.testing.expect(!matchResource("media", .xhr));
    try std.testing.expectEqual(http.Method.POST, parseMethod("post").?);
    try std.testing.expectEqual(Action.fulfill, parseAction("Fulfill").?);
}

test "net_hook: regex and exact match" {
    var state = State.init(std.testing.allocator);
    defer state.deinit();

    const re_id = try state.addJson(
        \\{"url":"description[?]oid=[0-9]+","match":"regex","action":"listen"}
    );
    try std.testing.expectEqual(@as(u32, 1), re_id);
    try std.testing.expectEqual(MatchKind.regex, state.rules.items[0].match);

    const slash_id = try state.addJson(
        \\{"url":"/hook[.]test/re/[0-9]+/i","action":"fulfill","body":"ok"}
    );
    try std.testing.expectEqual(@as(u32, 2), slash_id);
    try std.testing.expectEqual(MatchKind.regex, state.rules.items[1].match);
    try std.testing.expect(state.rules.items[1].ignore_case);

    const exact_id = try state.addJson(
        \\{"url":"https://hook.test/q?x=1","match":"exact","action":"listen"}
    );
    try std.testing.expectEqual(@as(u32, 3), exact_id);
    try std.testing.expect(urlMatches(std.testing.allocator, &state.rules.items[2], "https://hook.test/q?x=1"));
    try std.testing.expect(!urlMatches(std.testing.allocator, &state.rules.items[2], "https://hook.test/qXx=1"));
    try std.testing.expect(urlMatches(
        std.testing.allocator,
        &state.rules.items[0],
        "https://api.bilibili.com/x/v2/reply/subject/description?oid=117205882637366&type=1",
    ));
    try std.testing.expectError(error.InvalidParams, state.addJson(
        \\{"url":"(unclosed","match":"regex","action":"listen"}
    ));
}
