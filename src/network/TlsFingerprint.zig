// Copyright (C) 2023-2026  Lightpanda (Selecy SAS)
//
// Chrome-shaped TLS ClientHello knobs applied through the existing
// curl + BoringSSL stack. This is not a second HTTP client.

const std = @import("std");

const libcurl = @import("../sys/libcurl.zig");
const crypto = @import("../sys/libcrypto.zig");

/// Chrome 140 cipher suite string (curl-impersonate / wreq family).
pub const cipher_list: [:0]const u8 = "TLS_AES_128_GCM_SHA256:TLS_AES_256_GCM_SHA384:TLS_CHACHA20_POLY1305_SHA256:ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-GCM-SHA256:ECDHE-ECDSA-AES256-GCM-SHA384:ECDHE-RSA-AES256-GCM-SHA384:ECDHE-ECDSA-CHACHA20-POLY1305:ECDHE-RSA-CHACHA20-POLY1305:ECDHE-RSA-AES128-SHA:ECDHE-RSA-AES256-SHA:AES128-GCM-SHA256:AES256-GCM-SHA384:AES128-SHA:AES256-SHA";

pub const tls13_ciphers: [:0]const u8 = "TLS_AES_128_GCM_SHA256:TLS_AES_256_GCM_SHA384:TLS_CHACHA20_POLY1305_SHA256";

/// Chrome 153 leads with the hybrid X25519MLKEM768 share. The postal edge
/// treats a Chrome 153 user agent without that share as a mismatched client.
pub const groups: [:0]const u8 = "X25519MLKEM768:X25519:P-256:P-384";

/// Chrome 153 signature algorithms. ML-DSA (0x0904, 0x0905, 0x0906) is
/// advertised only; certificate verification stays on the ECDSA/RSA entries.
/// Order is the JA4 list, whose third segment is cb7bf5808d99.
pub const sigalgs: [:0]const u8 = "mldsa44:mldsa65:mldsa87:ecdsa_secp256r1_sha256:rsa_pss_rsae_sha256:rsa_pkcs1_sha256:ecdsa_secp384r1_sha384:rsa_pss_rsae_sha384:rsa_pkcs1_sha384:rsa_pss_rsae_sha512:rsa_pkcs1_sha512";

/// Same list without ML-DSA, used when this BoringSSL build has not learned
/// the three codepoints yet. A rejected list would leave curl's defaults.
pub const sigalgs_classical: [:0]const u8 = "ecdsa_secp256r1_sha256:rsa_pss_rsae_sha256:rsa_pkcs1_sha256:ecdsa_secp384r1_sha384:rsa_pss_rsae_sha384:rsa_pkcs1_sha384:rsa_pss_rsae_sha512:rsa_pkcs1_sha512";

/// Wire values for `sigalgs`. BoringSSL only keeps a code point that is in
/// its signature table. ML-DSA is listed there so it can be advertised;
/// verification still rejects it because the key type matches nothing.
pub const sigalg_ids = [_]u16{
    0x0904, // mldsa44
    0x0905, // mldsa65
    0x0906, // mldsa87
    0x0403, // ecdsa_secp256r1_sha256
    0x0804, // rsa_pss_rsae_sha256
    0x0401, // rsa_pkcs1_sha256
    0x0503, // ecdsa_secp384r1_sha384
    0x0805, // rsa_pss_rsae_sha384
    0x0501, // rsa_pkcs1_sha384
    0x0806, // rsa_pss_rsae_sha512
    0x0601, // rsa_pkcs1_sha512
};

/// Trust anchor IDs from this machine's Chrome 155 ClientHello. Same 28 IDs
/// as Chrome 153; that build sent them in a different order. The edge reads
/// the order. Length-prefixed relative OIDs. The extension payload is this
/// list plus a uint16 length (186 bytes).
pub const trust_anchors = [_]u8{
    0x05, 0x82, 0xdf, 0x13, 0x02, 0x01, // 44947.2.1
    0x05, 0x82, 0xdf, 0x13, 0x02, 0x06, // 44947.2.6
    0x05, 0x82, 0xdf, 0x13, 0x02, 0x0d, // 44947.2.13
    0x05, 0x82, 0xdf, 0x13, 0x02, 0x0e, // 44947.2.14
    0x05, 0x82, 0xdf, 0x13, 0x02, 0x0f, // 44947.2.15
    0x05, 0x82, 0xdf, 0x13, 0x02, 0x12, // 44947.2.18
    0x05, 0x82, 0xdf, 0x13, 0x02, 0x13, // 44947.2.19
    0x05, 0x82, 0xdf, 0x13, 0x02, 0x14, // 44947.2.20
    0x08, 0x83, 0x9a, 0x64, 0x8c, 0x9b, 0x2d, 0x01, 0x07, // 52580.200109.1.7
    0x08, 0x83, 0x9a, 0x64, 0x8c, 0x9b, 0x2d, 0x01, 0x08, // 52580.200109.1.8
    0x08, 0x83, 0x9a, 0x64, 0x8c, 0x9b, 0x2d, 0x01, 0x09, // 52580.200109.1.9
    0x08, 0x83, 0x9a, 0x64, 0x8c, 0x9b, 0x2d, 0x01, 0x0a, // 52580.200109.1.10
    0x08, 0x83, 0x9a, 0x64, 0x8c, 0x9b, 0x2d, 0x01, 0x0b, // 52580.200109.1.11
    0x08, 0x83, 0x9a, 0x64, 0x8c, 0x9b, 0x2d, 0x01, 0x0c, // 52580.200109.1.12
    0x08, 0x83, 0x9a, 0x64, 0x8c, 0x9b, 0x2d, 0x01, 0x0d, // 52580.200109.1.13
    0x08, 0x83, 0x9a, 0x64, 0x8c, 0x9b, 0x2d, 0x01, 0x12, // 52580.200109.1.18
    0x08, 0x83, 0x9a, 0x64, 0x8c, 0x9b, 0x2d, 0x01, 0x13, // 52580.200109.1.19
    0x04, 0xd6, 0x79, 0x09, 0x01, // 11129.9.1
    0x04, 0xd6, 0x79, 0x09, 0x04, // 11129.9.4
    0x04, 0xd6, 0x79, 0x09, 0x05, // 11129.9.5
    0x04, 0xd6, 0x79, 0x09, 0x06, // 11129.9.6
    0x04, 0xd6, 0x79, 0x09, 0x07, // 11129.9.7
    0x04, 0xd6, 0x79, 0x09, 0x08, // 11129.9.8
    0x04, 0xd6, 0x79, 0x09, 0x0a, // 11129.9.10
    0x04, 0xd6, 0x79, 0x09, 0x0b, // 11129.9.11
    0x04, 0xd6, 0x79, 0x09, 0x0c, // 11129.9.12
    0x04, 0xd6, 0x79, 0x09, 0x0d, // 11129.9.13
    0x04, 0xd6, 0x79, 0x09, 0x0f, // 11129.9.15
};

/// Wire ALPN: h2, then http/1.1.
pub const alpn_protos = [_]u8{ 2, 'h', '2', 8, 'h', 't', 't', 'p', '/', '1', '.', '1' };

// Chrome 123+ sends zstd. curl decodes it when HAVE_ZSTD is set (build.zig
// links the decompress-only libzstd). Leaving it off is a client mismatch.
pub const accept_encoding: [:0]const u8 = "gzip, deflate, br, zstd";

pub fn applyCurl(easy: *libcurl.Curl) void {
    libcurl.curl_easy_setopt(easy, .ssl_cipher_list, cipher_list.ptr) catch {};
    libcurl.curl_easy_setopt(easy, .tls13_ciphers, tls13_ciphers.ptr) catch {};
    libcurl.curl_easy_setopt(easy, .ssl_ec_curves, groups.ptr) catch {
        std.debug.print("TLS curves rejected; ClientHello will not lead with X25519MLKEM768\n", .{});
    };
    libcurl.curl_easy_setopt(easy, .accept_encoding, accept_encoding.ptr) catch {};
}

extern "c" fn lp_http2_use_chrome_settings(on: c_int) void;
extern "c" fn lp_http2_chrome_connection_window() u32;
extern "c" fn lp_http2_chrome_settings_copy(ids: [*]i32, vals: [*]u32, cap: usize) usize;
extern "c" fn lp_http2_reorder_chrome_names(names: [*][*:0]const u8, n: usize) void;

/// Switch curl's H2 SETTINGS / WINDOW_UPDATE / HEADERS pseudo order to the
/// Chrome 119+ Akamai shape
/// (`1:65536;2:0;4:6291456;6:262144|15663105|0|m,a,s,p`). Safe to call often.
pub fn applyHttp2(chrome_like: bool) void {
    lp_http2_use_chrome_settings(if (chrome_like) 1 else 0);
}

/// curl sets this on the context. BoringSSL then omits the empty
/// session_ticket extension. Chrome still sends that extension.
const ssl_op_no_ticket: u32 = 0x00004000;

fn echGreaseOnHandshakeStart(ssl: ?*const crypto.SSL, typ: c_int, _: c_int) callconv(.c) void {
    // BoringSSL fires this before it builds the ClientHello. Chrome sends
    // ECH grease and ALPS for h2 (new codepoint, SETTINGS plus empty ACCEPT_CH).
    if (typ != 0x10) return;
    const raw = ssl orelse return;
    const mut: *crypto.SSL = @constCast(raw);
    _ = crypto.SSL_clear_options(mut, ssl_op_no_ticket);
    crypto.SSL_set_enable_ech_grease(mut, 1);
    crypto.SSL_set_alps_use_new_codepoint(mut, 1);
    const proto = "h2";
    const settings = [_]u8{
        0x00, 0x00, 0x18, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x60, 0x00, 0x00,
        0x00, 0x06, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x89, 0x00, 0x00, 0x00, 0x00, 0x00,
    };
    _ = crypto.SSL_add_application_settings(mut, proto, proto.len, &settings, settings.len);
}

extern "c" fn malloc(size: usize) ?*anyopaque;
extern "c" fn free(ptr: ?*anyopaque) void;
extern "c" fn BrotliDecoderDecompress(encoded_size: usize, encoded: [*]const u8, decoded_size: *usize, decoded: [*]u8) c_int;
extern "c" fn CRYPTO_BUFFER_new(data: [*]const u8, len: usize, pool: ?*anyopaque) ?*anyopaque;

/// Chrome advertises brotli certificate compression. A null decompressor
/// would offer the extension and then fail the handshake if the server uses it.
fn chromeCertDecompress(_: ?*crypto.SSL, out: *?*anyopaque, uncompressed_len: usize, in_ptr: [*]const u8, in_len: usize) callconv(.c) c_int {
    if (uncompressed_len == 0 or uncompressed_len > 1024 * 1024) return 0;
    const raw = malloc(uncompressed_len) orelse return 0;
    var decoded_len = uncompressed_len;
    const rc = BrotliDecoderDecompress(in_len, in_ptr, &decoded_len, @ptrCast(raw));
    if (rc != 1 or decoded_len != uncompressed_len) {
        free(raw);
        return 0;
    }
    const buffer = CRYPTO_BUFFER_new(@ptrCast(raw), uncompressed_len, null);
    free(raw);
    if (buffer == null) return 0;
    out.* = buffer;
    return 1;
}

pub fn applySslCtx(ssl_ctx: *crypto.SSL_CTX) void {
    _ = crypto.SSL_CTX_set_cipher_list(ssl_ctx, cipher_list);
    if (crypto.SSL_CTX_set1_groups_list(ssl_ctx, groups) != 1) {
        std.debug.print("TLS groups rejected; ClientHello will not lead with X25519MLKEM768\n", .{});
    }
    crypto.SSL_CTX_enable_ocsp_stapling(ssl_ctx);
    crypto.SSL_CTX_enable_signed_cert_timestamps(ssl_ctx);
    // 2 = brotli (RFC 8879). Chrome's ClientHello lists this algorithm.
    _ = crypto.SSL_CTX_add_cert_compression_alg(ssl_ctx, 2, null, chromeCertDecompress);
    _ = crypto.SSL_CTX_set_alpn_protos(ssl_ctx, &alpn_protos, @intCast(alpn_protos.len));
    crypto.SSL_CTX_set_grease_enabled(ssl_ctx, 1);
    // BoringSSL's extension shuffle is not Chrome's. The postal edge then
    // sometimes skips the short challenge page. LP_TLS_STABLE keeps one
    // order. GREASE stays on: without it the edge only sends the full page,
    // and that page's cookie is rejected.
    const permute: c_int = if (std.c.getenv("LP_TLS_STABLE") != null) 0 else 1;
    crypto.SSL_CTX_set_permute_extensions(ssl_ctx, permute);
    const verify_ok = crypto.SSL_CTX_set_verify_algorithm_prefs(ssl_ctx, &sigalg_ids, sigalg_ids.len);
    const sign_ok = crypto.SSL_CTX_set_signing_algorithm_prefs(ssl_ctx, &sigalg_ids, sigalg_ids.len);
    if (verify_ok != 1 or sign_ok != 1) {
        std.debug.print("TLS sigalg codepoints rejected; ClientHello will not match Chrome 153\n", .{});
        _ = crypto.SSL_CTX_set1_sigalgs_list(ssl_ctx, sigalgs_classical);
    }
    // Chrome 153's JA4 is t13d1517h2. Extension 0xca34 carries the trust
    // anchor IDs above, not an empty list.
    _ = crypto.SSL_CTX_set1_requested_trust_anchors(ssl_ctx, @ptrCast(&trust_anchors), trust_anchors.len);
    // The curl callback runs after SSL_CTX_set_options(SSL_OP_NO_TICKET).
    _ = crypto.SSL_CTX_clear_options(ssl_ctx, ssl_op_no_ticket);
    crypto.SSL_CTX_set_info_callback(ssl_ctx, echGreaseOnHandshakeStart);
    if (std.c.getenv("LP_TLS_DEBUG") != null) {
        crypto.SSL_CTX_set_msg_callback(ssl_ctx, noteClientHelloExtensions);
    }
}

fn noteSigalgs(payload: []const u8) void {
    const once = struct {
        var done: bool = false;
    };
    if (once.done or payload.len < 4) return;
    once.done = true;
    const list_len = (@as(usize, payload[0]) << 8) | payload[1];
    const end = @min(payload.len, 2 + list_len);
    var p: usize = 2;
    var line: [96]u8 = undefined;
    var used: usize = 0;
    var n: usize = 0;
    while (p + 2 <= end and n < 12) : (n += 1) {
        const alg = (@as(u16, payload[p]) << 8) | payload[p + 1];
        p += 2;
        if (n > 0 and used < line.len) {
            line[used] = ',';
            used += 1;
        }
        const piece = std.fmt.bufPrint(line[used..], "{x:0>4}", .{alg}) catch break;
        used += piece.len;
    }
    std.debug.print("EMS_TLS_SIG {s}\n", .{line[0..used]});
}

fn noteClientHelloExtensions(
    write_p: c_int,
    _: c_int,
    content_type: c_int,
    buf_ptr: ?*const anyopaque,
    len: usize,
    _: ?*crypto.SSL,
    _: ?*anyopaque,
) callconv(.c) void {
    if (write_p == 0 or content_type != 22) return;
    const raw: [*]const u8 = @ptrCast(buf_ptr orelse return);
    if (len < 4 or raw[0] != 1) return;
    const msg_len = (@as(usize, raw[1]) << 16) | (@as(usize, raw[2]) << 8) | raw[3];
    if (msg_len + 4 > len) return;
    const body = raw[4 .. 4 + msg_len];
    // version(2) random(32) session_id
    if (body.len < 35) return;
    var at: usize = 34;
    const sid_len = body[at];
    at += 1 + sid_len;
    if (at + 2 > body.len) return;
    const cipher_len = (@as(usize, body[at]) << 8) | body[at + 1];
    at += 2 + cipher_len;
    if (at + 1 > body.len) return;
    const comp_len = body[at];
    at += 1 + comp_len;
    if (at + 2 > body.len) return;
    const ext_len = (@as(usize, body[at]) << 8) | body[at + 1];
    at += 2;
    const ext_end = @min(body.len, at + ext_len);
    var line: [240]u8 = undefined;
    var used: usize = 0;
    var n: usize = 0;
    while (at + 4 <= ext_end) {
        const kind = (@as(u16, body[at]) << 8) | body[at + 1];
        const size = (@as(usize, body[at + 2]) << 8) | body[at + 3];
        at += 4;
        if (at + size > ext_end) break;
        if (kind == 0x000d) noteSigalgs(body[at .. at + size]);
        at += size;
        if (n > 0 and used + 1 < line.len) {
            line[used] = ',';
            used += 1;
        }
        const piece = std.fmt.bufPrint(line[used..], "{x:0>4}", .{kind}) catch break;
        used += piece.len;
        n += 1;
        if (n >= 28) break;
    }
    std.debug.print("EMS_TLS_EXT n={d} {s}\n", .{ n, line[0..used] });
}

test "tls fingerprint constants" {
    try std.testing.expect(std.mem.startsWith(u8, cipher_list, "TLS_AES_128_GCM_SHA256"));
    try std.testing.expectEqual(@as(u8, 2), alpn_protos[0]);
    try std.testing.expectEqualSlices(u8, "h2", alpn_protos[1..3]);
    try std.testing.expect(std.mem.startsWith(u8, sigalgs, "mldsa44:mldsa65:mldsa87:"));
    try std.testing.expectEqual(@as(usize, 11), sigalg_ids.len);
    try std.testing.expectEqual(@as(u16, 0x0904), sigalg_ids[0]);
    try std.testing.expectEqual(@as(u16, 0x0601), sigalg_ids[sigalg_ids.len - 1]);
}

test "chrome trust anchors" {
    var i: usize = 0;
    var n: usize = 0;
    while (i < trust_anchors.len) {
        const len = trust_anchors[i];
        try std.testing.expect(len != 0);
        i += 1 + @as(usize, len);
        n += 1;
    }
    try std.testing.expectEqual(trust_anchors.len, i);
    try std.testing.expectEqual(@as(usize, 28), n);
}

test "http2 chrome settings" {
    applyHttp2(true);
    defer applyHttp2(false);
    try std.testing.expectEqual(@as(u32, 15728640), lp_http2_chrome_connection_window());

    var ids: [8]i32 = undefined;
    var vals: [8]u32 = undefined;
    const n = lp_http2_chrome_settings_copy(&ids, &vals, ids.len);
    try std.testing.expectEqual(@as(usize, 4), n);
    try std.testing.expectEqualSlices(i32, &.{ 1, 2, 4, 6 }, ids[0..4]);
    try std.testing.expectEqualSlices(u32, &.{ 65536, 0, 6291456, 262144 }, vals[0..4]);
}

test "http2 chrome pseudo header order" {
    var curl_order = [_][*:0]const u8{
        ":method",
        ":scheme",
        ":authority",
        ":path",
        "user-agent",
        "accept",
    };
    lp_http2_reorder_chrome_names(&curl_order, curl_order.len);
    try std.testing.expectEqualStrings(":method", std.mem.span(curl_order[0]));
    try std.testing.expectEqualStrings(":authority", std.mem.span(curl_order[1]));
    try std.testing.expectEqualStrings(":scheme", std.mem.span(curl_order[2]));
    try std.testing.expectEqualStrings(":path", std.mem.span(curl_order[3]));
    try std.testing.expectEqualStrings("user-agent", std.mem.span(curl_order[4]));
    try std.testing.expectEqualStrings("accept", std.mem.span(curl_order[5]));

    var already = [_][*:0]const u8{ ":method", ":authority", ":scheme", ":path" };
    lp_http2_reorder_chrome_names(&already, already.len);
    try std.testing.expectEqualStrings(":method", std.mem.span(already[0]));
    try std.testing.expectEqualStrings(":authority", std.mem.span(already[1]));
    try std.testing.expectEqualStrings(":scheme", std.mem.span(already[2]));
    try std.testing.expectEqualStrings(":path", std.mem.span(already[3]));

    var connect = [_][*:0]const u8{ ":method", ":authority", ":path", "host" };
    lp_http2_reorder_chrome_names(&connect, connect.len);
    try std.testing.expectEqualStrings(":method", std.mem.span(connect[0]));
    try std.testing.expectEqualStrings(":authority", std.mem.span(connect[1]));
    try std.testing.expectEqualStrings(":path", std.mem.span(connect[2]));
    try std.testing.expectEqualStrings("host", std.mem.span(connect[3]));
}
