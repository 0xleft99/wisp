// Trusted Types. Chrome exposes the factory even when a page has no policy
// yet. Turnstile's bootstrap only rebinds its HTML/script helpers when
// `trustedTypes.createPolicy` exists; the policies themselves return strings.

const std = @import("std");
const js = @import("../js/js.zig");

const Execution = js.Execution;

pub fn registerTypes() []const type {
    return &.{ TrustedTypePolicyFactory, TrustedTypePolicy, TrustedHTML, TrustedScript, TrustedScriptURL };
}

pub const TrustedTypePolicyFactory = struct {
    _default: ?*TrustedTypePolicy = null,

    pub fn createPolicy(self: *TrustedTypePolicyFactory, name: []const u8, rules: ?js.Value, exec: *Execution) !*TrustedTypePolicy {
        if (name.len == 0) return error.TypeError;
        if (std.mem.eql(u8, name, "default") and self._default != null) return error.TypeError;
        const policy = try exec._factory.create(TrustedTypePolicy{
            ._name = try exec.dupeString(name),
            ._rules = if (rules) |r| if (r.isObject()) try r.persist() else null else null,
        });
        if (std.mem.eql(u8, name, "default")) self._default = policy;
        return policy;
    }

    pub fn getDefaultPolicy(self: *const TrustedTypePolicyFactory) ?*TrustedTypePolicy {
        return self._default;
    }

    pub fn emptyHTML(_: *const TrustedTypePolicyFactory) []const u8 {
        return "";
    }

    pub fn emptyScript(_: *const TrustedTypePolicyFactory) []const u8 {
        return "";
    }

    pub fn getAttributeType(_: *const TrustedTypePolicyFactory, tag: []const u8, attr: []const u8, _: ?[]const u8) ?[]const u8 {
        return sinkType(tag, attr);
    }

    pub fn getPropertyType(_: *const TrustedTypePolicyFactory, tag: []const u8, prop: []const u8, _: ?[]const u8) ?[]const u8 {
        if (std.ascii.eqlIgnoreCase(prop, "innerHTML") or std.ascii.eqlIgnoreCase(prop, "outerHTML")) return "TrustedHTML";
        if (std.ascii.eqlIgnoreCase(tag, "script")) {
            if (std.ascii.eqlIgnoreCase(prop, "src")) return "TrustedScriptURL";
            if (std.ascii.eqlIgnoreCase(prop, "text") or std.ascii.eqlIgnoreCase(prop, "innerText") or std.ascii.eqlIgnoreCase(prop, "textContent")) return "TrustedScript";
        }
        return sinkType(tag, prop);
    }

    pub fn isHTML(_: *const TrustedTypePolicyFactory, _: js.Value) bool {
        return false;
    }
    pub fn isScript(_: *const TrustedTypePolicyFactory, _: js.Value) bool {
        return false;
    }
    pub fn isScriptURL(_: *const TrustedTypePolicyFactory, _: js.Value) bool {
        return false;
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(TrustedTypePolicyFactory);
        pub const Meta = struct {
            pub const name = "TrustedTypePolicyFactory";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const createPolicy = bridge.function(TrustedTypePolicyFactory.createPolicy, .{});
        pub const defaultPolicy = bridge.accessor(TrustedTypePolicyFactory.getDefaultPolicy, null, .{});
        pub const emptyHTML = bridge.accessor(TrustedTypePolicyFactory.emptyHTML, null, .{});
        pub const emptyScript = bridge.accessor(TrustedTypePolicyFactory.emptyScript, null, .{});
        pub const getAttributeType = bridge.function(TrustedTypePolicyFactory.getAttributeType, .{});
        pub const getPropertyType = bridge.function(TrustedTypePolicyFactory.getPropertyType, .{});
        pub const isHTML = bridge.function(TrustedTypePolicyFactory.isHTML, .{});
        pub const isScript = bridge.function(TrustedTypePolicyFactory.isScript, .{});
        pub const isScriptURL = bridge.function(TrustedTypePolicyFactory.isScriptURL, .{});
    };
};

fn sinkType(tag: []const u8, name: []const u8) ?[]const u8 {
    if (!std.ascii.eqlIgnoreCase(name, "src")) return null;
    if (std.ascii.eqlIgnoreCase(tag, "script") or std.ascii.eqlIgnoreCase(tag, "iframe") or std.ascii.eqlIgnoreCase(tag, "embed")) {
        return "TrustedScriptURL";
    }
    return null;
}

pub const TrustedTypePolicy = struct {
    _name: []const u8,
    _rules: ?js.Value.Global = null,

    pub fn getName(self: *const TrustedTypePolicy) []const u8 {
        return self._name;
    }

    pub fn createHTML(self: *const TrustedTypePolicy, input: js.Value, exec: *Execution) ![]const u8 {
        return self.apply("createHTML", input, exec);
    }
    pub fn createScript(self: *const TrustedTypePolicy, input: js.Value, exec: *Execution) ![]const u8 {
        return self.apply("createScript", input, exec);
    }
    pub fn createScriptURL(self: *const TrustedTypePolicy, input: js.Value, exec: *Execution) ![]const u8 {
        return self.apply("createScriptURL", input, exec);
    }

    fn apply(self: *const TrustedTypePolicy, method: []const u8, input: js.Value, exec: *Execution) ![]const u8 {
        const raw = input.toStringSlice() catch "";
        const rules_g = self._rules orelse return raw;
        const local = exec.js.local orelse return raw;
        const rules = rules_g.local(local);
        if (!rules.isObject()) return raw;
        const fun = (try rules.toObject().getFunction(method)) orelse return raw;
        return fun.callRethrow([]const u8, .{raw});
    }

    pub const JsApi = struct {
        pub const bridge = js.Bridge(TrustedTypePolicy);
        pub const Meta = struct {
            pub const name = "TrustedTypePolicy";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
        };
        pub const name = bridge.accessor(TrustedTypePolicy.getName, null, .{});
        pub const createHTML = bridge.function(TrustedTypePolicy.createHTML, .{});
        pub const createScript = bridge.function(TrustedTypePolicy.createScript, .{});
        pub const createScriptURL = bridge.function(TrustedTypePolicy.createScriptURL, .{});
    };
};

pub const TrustedHTML = struct {
    _pad: bool = false,
    pub const JsApi = struct {
        pub const bridge = js.Bridge(TrustedHTML);
        pub const Meta = struct {
            pub const name = "TrustedHTML";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
    };
};

pub const TrustedScript = struct {
    _pad: bool = false,
    pub const JsApi = struct {
        pub const bridge = js.Bridge(TrustedScript);
        pub const Meta = struct {
            pub const name = "TrustedScript";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
    };
};

pub const TrustedScriptURL = struct {
    _pad: bool = false,
    pub const JsApi = struct {
        pub const bridge = js.Bridge(TrustedScriptURL);
        pub const Meta = struct {
            pub const name = "TrustedScriptURL";
            pub const prototype_chain = bridge.prototypeChain();
            pub var class_id: bridge.ClassId = undefined;
            pub const empty_with_no_proto = true;
        };
    };
};
