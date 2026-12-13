// Included into curl's http2.c / cf-h2-proxy.c so the initial SETTINGS,
// connection WINDOW_UPDATE, and HEADERS pseudo order can be rewritten
// without patching the curl tarball. Object-like macros rename both
// declarations and calls.
#define nghttp2_submit_settings lp_nghttp2_submit_settings
#define nghttp2_pack_settings_payload lp_nghttp2_pack_settings_payload
#define nghttp2_session_set_local_window_size lp_nghttp2_session_set_local_window_size
#define nghttp2_submit_request lp_nghttp2_submit_request
