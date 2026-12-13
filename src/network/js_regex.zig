// JS-flavored regex for URL hooks. Search is unanchored unless the pattern
// starts with `^`. No lookaround, backrefs, or Unicode classes.

const std = @import("std");

const Allocator = std.mem.Allocator;

pub const Error = error{ InvalidRegex, OutOfMemory };

const max_repeat: u32 = 256;
const max_steps: u32 = 200_000;

const Class = struct {
    bits: [4]u64 = .{ 0, 0, 0, 0 },
    negate: bool = false,

    fn add(self: *Class, c: u8) void {
        const i = c >> 6;
        const m = @as(u64, 1) << @as(u6, @truncate(c & 63));
        self.bits[i] |= m;
    }

    fn addRange(self: *Class, a: u8, b: u8) void {
        var c = a;
        while (c <= b) : (c += 1) {
            self.add(c);
            if (c == 255) break;
        }
    }

    fn addWord(self: *Class) void {
        self.addRange('0', '9');
        self.addRange('A', 'Z');
        self.addRange('a', 'z');
        self.add('_');
    }

    fn addSpace(self: *Class) void {
        self.add(' ');
        self.add('\t');
        self.add('\n');
        self.add('\r');
        self.add('\x0b');
        self.add('\x0c');
    }

    fn contains(self: Class, c: u8) bool {
        const i = c >> 6;
        const m = @as(u64, 1) << @as(u6, @truncate(c & 63));
        return self.bits[i] & m != 0;
    }

    fn has(self: Class, c: u8, ignore_case: bool) bool {
        var hit = self.contains(c);
        if (!hit and ignore_case) {
            const other = swapCase(c);
            if (other != c) hit = self.contains(other);
        }
        return if (self.negate) !hit else hit;
    }
};

const Node = struct {
    kind: enum { lit, any, class, concat, alt, repeat, start, end },
    ch: u8 = 0,
    class: Class = .{},
    min: u32 = 0,
    max: u32 = 0,
    lazy: bool = false,
    kids: []*Node = &.{},
};

const Parser = struct {
    allocator: Allocator,
    src: []const u8,
    i: usize = 0,

    fn peek(self: *const Parser) ?u8 {
        if (self.i >= self.src.len) return null;
        return self.src[self.i];
    }

    fn next(self: *Parser) ?u8 {
        const c = self.peek() orelse return null;
        self.i += 1;
        return c;
    }

    fn create(self: *Parser, node: Node) !*Node {
        const p = try self.allocator.create(Node);
        p.* = node;
        return p;
    }

    fn parseAlt(self: *Parser) Error!*Node {
        const first = try self.parseConcat();
        if (self.peek() != '|') return first;
        var kids: std.ArrayList(*Node) = .empty;
        try kids.append(self.allocator, first);
        while (self.peek() == '|') {
            self.i += 1;
            try kids.append(self.allocator, try self.parseConcat());
        }
        return self.create(.{ .kind = .alt, .kids = try kids.toOwnedSlice(self.allocator) });
    }

    fn parseConcat(self: *Parser) Error!*Node {
        var kids: std.ArrayList(*Node) = .empty;
        while (self.peek()) |c| {
            if (c == '|' or c == ')') break;
            try kids.append(self.allocator, try self.parseRepeat());
        }
        if (kids.items.len == 0) return self.create(.{ .kind = .concat });
        if (kids.items.len == 1) return kids.items[0];
        return self.create(.{ .kind = .concat, .kids = try kids.toOwnedSlice(self.allocator) });
    }

    fn parseRepeat(self: *Parser) Error!*Node {
        const atom = try self.parseAtom();
        const q = self.peek() orelse return atom;
        var min: u32 = 0;
        var max: u32 = 0;
        switch (q) {
            '*' => {
                min = 0;
                max = max_repeat;
                self.i += 1;
            },
            '+' => {
                min = 1;
                max = max_repeat;
                self.i += 1;
            },
            '?' => {
                min = 0;
                max = 1;
                self.i += 1;
            },
            '{' => try self.parseBrace(&min, &max),
            else => return atom,
        }
        var lazy = false;
        if (self.peek() == '?') {
            self.i += 1;
            lazy = true;
        }
        const inner = try self.allocator.alloc(*Node, 1);
        inner[0] = atom;
        return self.create(.{
            .kind = .repeat,
            .min = min,
            .max = max,
            .lazy = lazy,
            .kids = inner,
        });
    }

    fn parseBrace(self: *Parser, min: *u32, max: *u32) Error!void {
        self.i += 1;
        const start = self.i;
        while (self.peek()) |c| {
            if (c < '0' or c > '9') break;
            self.i += 1;
        }
        if (self.i == start) return error.InvalidRegex;
        min.* = std.fmt.parseInt(u32, self.src[start..self.i], 10) catch return error.InvalidRegex;
        if (self.peek() == ',') {
            self.i += 1;
            const start2 = self.i;
            while (self.peek()) |c| {
                if (c < '0' or c > '9') break;
                self.i += 1;
            }
            if (self.i == start2) {
                max.* = max_repeat;
            } else {
                max.* = std.fmt.parseInt(u32, self.src[start2..self.i], 10) catch return error.InvalidRegex;
            }
        } else {
            max.* = min.*;
        }
        if (self.next() != '}') return error.InvalidRegex;
        if (max.* < min.*) return error.InvalidRegex;
        if (max.* > max_repeat) max.* = max_repeat;
    }

    fn parseAtom(self: *Parser) Error!*Node {
        const c = self.next() orelse return error.InvalidRegex;
        switch (c) {
            '.' => return self.create(.{ .kind = .any }),
            '^' => return self.create(.{ .kind = .start }),
            '$' => return self.create(.{ .kind = .end }),
            '(' => {
                const inner = try self.parseAlt();
                if (self.next() != ')') return error.InvalidRegex;
                return inner;
            },
            '[' => return self.parseClass(),
            '\\' => return self.parseEscape(),
            '*', '+', '?', '{', '|', ')' => return error.InvalidRegex,
            else => return self.create(.{ .kind = .lit, .ch = c }),
        }
    }

    fn parseEscape(self: *Parser) Error!*Node {
        const c = self.next() orelse return error.InvalidRegex;
        var class = Class{};
        switch (c) {
            'd' => class.addRange('0', '9'),
            'D' => {
                class.addRange('0', '9');
                class.negate = true;
            },
            'w' => class.addWord(),
            'W' => {
                class.addWord();
                class.negate = true;
            },
            's' => class.addSpace(),
            'S' => {
                class.addSpace();
                class.negate = true;
            },
            'n' => return self.create(.{ .kind = .lit, .ch = '\n' }),
            't' => return self.create(.{ .kind = .lit, .ch = '\t' }),
            'r' => return self.create(.{ .kind = .lit, .ch = '\r' }),
            else => return self.create(.{ .kind = .lit, .ch = c }),
        }
        return self.create(.{ .kind = .class, .class = class });
    }

    fn parseClass(self: *Parser) Error!*Node {
        var class = Class{};
        if (self.peek() == '^') {
            self.i += 1;
            class.negate = true;
        }
        var first = true;
        var pending_range = false;
        var prev: ?u8 = null;
        while (self.peek()) |c| {
            if (c == ']' and !first) {
                self.i += 1;
                break;
            }
            first = false;
            self.i += 1;
            if (c == '\\') {
                const e = self.next() orelse return error.InvalidRegex;
                if (classEscape(&class, e)) {
                    if (prev) |a| class.add(a);
                    prev = null;
                    pending_range = false;
                    continue;
                }
                const ch = simpleEscape(e);
                if (pending_range) {
                    if (prev) |a| {
                        if (a > ch) return error.InvalidRegex;
                        class.addRange(a, ch);
                    }
                    prev = null;
                    pending_range = false;
                    continue;
                }
                if (prev) |a| class.add(a);
                prev = ch;
                continue;
            }
            if (pending_range) {
                if (prev) |a| {
                    if (a > c) return error.InvalidRegex;
                    class.addRange(a, c);
                }
                prev = null;
                pending_range = false;
                continue;
            }
            if (c == '-' and prev != null) {
                pending_range = true;
                continue;
            }
            if (prev) |a| class.add(a);
            prev = c;
        } else return error.InvalidRegex;

        if (pending_range) {
            if (prev) |a| class.add(a);
            class.add('-');
        } else if (prev) |a| class.add(a);
        return self.create(.{ .kind = .class, .class = class });
    }
};

fn classEscape(class: *Class, c: u8) bool {
    switch (c) {
        'd' => class.addRange('0', '9'),
        'D' => {
            class.addRange('0', '9');
            class.negate = true;
        },
        'w' => class.addWord(),
        'W' => {
            class.addWord();
            class.negate = true;
        },
        's' => class.addSpace(),
        'S' => {
            class.addSpace();
            class.negate = true;
        },
        else => return false,
    }
    return true;
}

fn simpleEscape(c: u8) u8 {
    return switch (c) {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        else => c,
    };
}

fn swapCase(c: u8) u8 {
    if (c >= 'A' and c <= 'Z') return c + 32;
    if (c >= 'a' and c <= 'z') return c - 32;
    return c;
}

fn eq(a: u8, b: u8, ignore_case: bool) bool {
    if (a == b) return true;
    if (!ignore_case) return false;
    return std.ascii.toLower(a) == std.ascii.toLower(b);
}

const Ctx = struct {
    text: []const u8,
    ignore_case: bool,
    steps: u32 = 0,

    fn bump(self: *Ctx) bool {
        self.steps += 1;
        return self.steps < max_steps;
    }
};

fn parseRoot(allocator: Allocator, pattern: []const u8) Error!*Node {
    var p = Parser{ .allocator = allocator, .src = pattern };
    const root = try p.parseAlt();
    if (p.i != p.src.len) return error.InvalidRegex;
    return root;
}

pub fn validate(allocator: Allocator, pattern: []const u8) Error!void {
    var arena = std.heap.ArenaAllocator.init(allocator);
    defer arena.deinit();
    _ = try parseRoot(arena.allocator(), pattern);
}

pub fn search(allocator: Allocator, pattern: []const u8, text: []const u8, ignore_case: bool) Error!bool {
    var arena = std.heap.ArenaAllocator.init(allocator);
    defer arena.deinit();
    const root = try parseRoot(arena.allocator(), pattern);
    var ctx = Ctx{ .text = text, .ignore_case = ignore_case };
    var pos: usize = 0;
    while (pos <= text.len) : (pos += 1) {
        ctx.steps = 0;
        if (matchNode(root, &ctx, pos) != null) return true;
        if (root.kind == .start) break;
        if (root.kind == .concat and root.kids.len > 0 and root.kids[0].kind == .start) break;
    }
    return false;
}

fn matchNode(n: *const Node, ctx: *Ctx, pos: usize) ?usize {
    if (!ctx.bump()) return null;
    switch (n.kind) {
        .lit => {
            if (pos >= ctx.text.len) return null;
            if (!eq(ctx.text[pos], n.ch, ctx.ignore_case)) return null;
            return pos + 1;
        },
        .any => {
            if (pos >= ctx.text.len) return null;
            return pos + 1;
        },
        .class => {
            if (pos >= ctx.text.len) return null;
            if (!n.class.has(ctx.text[pos], ctx.ignore_case)) return null;
            return pos + 1;
        },
        .start => return if (pos == 0) pos else null,
        .end => return if (pos == ctx.text.len) pos else null,
        .concat => return matchSeq(n.kids, 0, ctx, pos),
        .alt => {
            for (n.kids) |k| {
                if (matchNode(k, ctx, pos)) |p| return p;
            }
            return null;
        },
        .repeat => return matchRepeatThen(n, &.{}, 0, ctx, pos),
    }
}

fn matchSeq(kids: []*Node, index: usize, ctx: *Ctx, pos: usize) ?usize {
    if (index >= kids.len) return pos;
    const n = kids[index];
    if (n.kind == .repeat) return matchRepeatThen(n, kids, index + 1, ctx, pos);
    if (n.kind == .alt) {
        for (n.kids) |k| {
            if (matchNode(k, ctx, pos)) |next| {
                if (matchSeq(kids, index + 1, ctx, next)) |end| return end;
            }
        }
        return null;
    }
    if (n.kind == .concat) {
        if (matchSeq(n.kids, 0, ctx, pos)) |next| {
            return matchSeq(kids, index + 1, ctx, next);
        }
        return null;
    }
    const next = matchNode(n, ctx, pos) orelse return null;
    return matchSeq(kids, index + 1, ctx, next);
}

fn matchRepeatThen(rep: *const Node, rest: []*Node, rest_i: usize, ctx: *Ctx, pos: usize) ?usize {
    const inner = rep.kids[0];
    var ends: [max_repeat + 1]usize = undefined;
    ends[0] = pos;
    var n: u32 = 0;
    var p = pos;
    while (n < rep.max) {
        if (!ctx.bump()) break;
        const next = matchNode(inner, ctx, p) orelse break;
        if (next == p) break;
        n += 1;
        ends[n] = next;
        p = next;
    }
    if (n < rep.min) return null;
    if (rep.lazy) {
        var k = rep.min;
        while (k <= n) : (k += 1) {
            if (matchSeq(rest, rest_i, ctx, ends[k])) |end| return end;
        }
    } else {
        var k = n + 1;
        while (k > rep.min) {
            k -= 1;
            if (matchSeq(rest, rest_i, ctx, ends[k])) |end| return end;
        }
    }
    return null;
}

fn expectSearch(pattern: []const u8, text: []const u8, ignore_case: bool, want: bool) !void {
    const got = try search(std.testing.allocator, pattern, text, ignore_case);
    try std.testing.expectEqual(want, got);
}

test "js_regex: literals and search" {
    try expectSearch("oid=", "https://api.example/x?oid=12&t=1", false, true);
    try expectSearch("oid=", "https://api.example/x?id=12", false, false);
    try expectSearch("^https://api", "https://api.example/x", false, true);
    try expectSearch("^https://api", "http://api.example/x", false, false);
    try expectSearch("example$", "https://api.example", false, true);
}

test "js_regex: digits and query" {
    const url = "https://api.bilibili.com/x/v2/reply/subject/description?oid=117205882637366&type=1";
    try expectSearch("oid=\\d+", url, false, true);
    try expectSearch("description\\?oid=\\d+", url, false, true);
    try expectSearch("oid=\\d{10,}", url, false, true);
    try expectSearch("oid=abc", url, false, false);
}

test "js_regex: groups alt class flags" {
    try expectSearch("(foo|bar)\\d+", "xxbar9", false, true);
    try expectSearch("[a-z]+\\.test", "https://Hook.TEST/x", true, true);
    try expectSearch("[a-z]+\\.test", "https://Hook.TEST/x", false, false);
    try expectSearch("a+b", "aaab", false, true);
    try expectSearch("a+b", "b", false, false);
}

test "js_regex: invalid" {
    try std.testing.expectError(error.InvalidRegex, validate(std.testing.allocator, "("));
    try std.testing.expectError(error.InvalidRegex, validate(std.testing.allocator, "[abc"));
    try std.testing.expectError(error.InvalidRegex, validate(std.testing.allocator, "*foo"));
}
