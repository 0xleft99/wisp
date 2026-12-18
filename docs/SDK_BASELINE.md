# Frozen SDK migration index — ebf652542

Names only, not an implementation checklist. The retired SDK is not a fallback.
Direct Rust call sites, not transitive callers. Line numbers refer to the frozen tree.

## 85 FFI declarations

| Symbol | lib.rs | lightpanda.h | embed.zig | SDK caller (src/) |
| --- | ---: | ---: | ---: | --- |
| `lp_add_inject_script` | 165 | 37 | 988 | lib.rs:1502 add_inject_script |
| `lp_buf_free` | 372 | 118 | 2524 | lib.rs:3251 take_bytes |
| `lp_capture` | 349 | 107 | 2503 | lib.rs:2386 capture |
| `lp_check` | 230 | 63 | 1375 | lib.rs:1709 set_checked |
| `lp_clear_cookies` | 178 | 45 | 1102 | lib.rs:1548 clear_cookies |
| `lp_clear_extra_headers` | 175 | 42 | 1067 | lib.rs:1533 clear_extra_headers |
| `lp_clear_fingerprint` | 164 | 36 | 996 | lib.rs:1497 clear_fingerprint |
| `lp_clear_requests` | 290 | 87 | 1864 | lib.rs:2266 clear_requests |
| `lp_clear_storage` | 182 | 48 | 1129 | lib.rs:1604 clear_storage |
| `lp_clear_streams` | 348 | 106 | 2496 | lib.rs:3097 clear_streams |
| `lp_click` | 205 | 56 | 1267 | lib.rs:1647 click |
| `lp_close_page` | 282 | 78 | 1663 | lib.rs:2191 close_page |
| `lp_cookies` | 176 | 43 | 1073 | lib.rs:1539 cookies |
| `lp_download` | 324 | 100 | 2060 | lib.rs:2346 download_with |
| `lp_downloads` | 346 | 104 | 2457 | lib.rs:3011 downloads |
| `lp_drag` | 244 | 66 | 1428 | lib.rs:1771 drag |
| `lp_eval` | 270 | 70 | 1607 | lib.rs:2074 eval |
| `lp_eval_json` | 271 | 71 | 1611 | lib.rs:2081 eval_json |
| `lp_fetch` | 316 | 99 | 2037 | lib.rs:2321 fetch_bytes_with |
| `lp_fill` | 206 | 57 | 1286 | lib.rs:1652 fill |
| `lp_frame_selector` | 286 | 82 | 1733 | lib.rs:2245 frame_selector |
| `lp_frames` | 284 | 80 | 1697 | lib.rs:2235 frames |
| `lp_gc` | 268 | — | 1530 | lib.rs:2004 gc |
| `lp_goto` | 185 | 52 | 1195 | lib.rs:1610 open |
| `lp_goto_ex` | 186 | 53 | 1199 | lib.rs:1615 open_with |
| `lp_heap_stats` | 269 | — | 1536 | lib.rs:2068 heap_stats |
| `lp_hook_add` | 359 | 109 | 1892 | lib.rs:2400 add_hook |
| `lp_hook_clear` | 365 | 110 | 1905 | lib.rs:2411 clear_hooks |
| `lp_hook_continue` | 369 | 114 | 1950 | lib.rs:2433 continue_request |
| `lp_hook_fail` | 371 | 116 | 1966 | lib.rs:2442 fail_request |
| `lp_hook_fulfill` | 370 | 115 | 1958 | lib.rs:2438 fulfill_request |
| `lp_hook_hits` | 368 | 113 | 1937 | lib.rs:2424 hook_hits |
| `lp_hook_pending` | 367 | 112 | 1924 | lib.rs:2417 pending_requests |
| `lp_hooks` | 366 | 111 | 1911 | lib.rs:2406 hooks |
| `lp_hover` | 220 | 59 | 1314 | lib.rs:1679 hover |
| `lp_html` | 277 | 72 | 1615 | lib.rs:2087 html |
| `lp_http` | 332 | 101 | 2251 | http.rs:129 send |
| `lp_image_bytes` | 297 | 95 | 1974 | lib.rs:2281 image_bytes |
| `lp_images` | 296 | 94 | 1870 | lib.rs:2272 images |
| `lp_last_error` | 160 | 32 | 953 | lib.rs:3256 last_error |
| `lp_media_bytes` | 304 | 97 | 2029 | lib.rs:2298 media_bytes |
| `lp_media_file` | 310 | 98 | 2033 | lib.rs:2307 media_file |
| `lp_medias` | 303 | 96 | 1994 | lib.rs:2289 medias |
| `lp_mouse_event` | 251 | 67 | 1494 | lib.rs:1894 mouse_move, lib.rs:1899 mouse_down, lib.rs:1904 mouse_up |
| `lp_mouse_selector` | 252 | 68 | 1504 | lib.rs:1909 mouse_move_on, lib.rs:1915 mouse_down_on, lib.rs:1921 mouse_up_on |
| `lp_nav` | 339 | 102 | 2415 | lib.rs:2867 last_nav |
| `lp_new_page` | 279 | 75 | 1639 | lib.rs:2165 new_page |
| `lp_new_session` | 166 | 39 | 1012 | lib.rs:1508 new_session |
| `lp_observe_requests` | 287 | 84 | 1752 | lib.rs:2249 observe_requests |
| `lp_page_count` | 280 | 76 | 1650 | lib.rs:2169 page_count |
| `lp_pages` | 283 | 79 | 1673 | lib.rs:2229 pages |
| `lp_press` | 213 | 58 | 1453 | lib.rs:1663 press, lib.rs:1668 press_on |
| `lp_pump` | 260 | 69 | 1561 | lib.rs:1928 pump |
| `lp_request` | 289 | 86 | 1777 | lib.rs:2261 request |
| `lp_requests` | 288 | 85 | 1764 | lib.rs:2254 requests |
| `lp_runtime_free` | 159 | 31 | 925 | lib.rs:3158 drop |
| `lp_runtime_new` | 158 | 30 | 882 | lib.rs:1416 new |
| `lp_scroll` | 221 | 60 | 1327 | lib.rs:1688 scroll |
| `lp_scroll_into_view` | 222 | 61 | 1346 | lib.rs:1692 scroll_into_view |
| `lp_select` | 223 | 62 | 1359 | lib.rs:1697 select |
| `lp_session` | 183 | 49 | 1135 | lib.rs:1575 session_json |
| `lp_set_cookies` | 177 | 44 | 1086 | lib.rs:2614 set_cookies |
| `lp_set_dialog` | 238 | 65 | 1411 | lib.rs:1758 set_dialog |
| `lp_set_download` | 340 | 103 | 2429 | lib.rs:3006 set_download_dir |
| `lp_set_extra_header` | 168 | 41 | 1056 | lib.rs:1522 set_extra_header |
| `lp_set_files` | 231 | 64 | 1391 | lib.rs:1742 set_files |
| `lp_set_fingerprint` | 163 | 35 | 973 | lib.rs:1493 set_fingerprint_json |
| `lp_set_frame` | 285 | 81 | 1720 | lib.rs:2241 set_frame |
| `lp_set_load_resources` | 261 | — | 1519 | lib.rs:1991 set_resources |
| `lp_set_page` | 281 | 77 | 1655 | lib.rs:2173 set_page |
| `lp_set_proxy` | 167 | 40 | 1029 | lib.rs:1517 set_proxy |
| `lp_set_session` | 184 | 50 | 1148 | lib.rs:1580 restore_session |
| `lp_set_storage` | 180 | 47 | 1121 | lib.rs:1568 set_storage_json |
| `lp_set_user_agent` | 162 | 34 | 964 | lib.rs:1484 set_user_agent |
| `lp_set_wait_ms` | 161 | 33 | 958 | lib.rs:1480 set_wait_ms |
| `lp_storage` | 179 | 46 | 1108 | lib.rs:1563 storage |
| `lp_streams` | 347 | 105 | 2483 | lib.rs:3092 streams |
| `lp_trace_clear` | 293 | 90 | 1813 | trace.rs:196 clear |
| `lp_trace_disable` | 292 | 89 | 1806 | trace.rs:191 disable |
| `lp_trace_dump` | 294 | 91 | 1833 | trace.rs:277 refresh |
| `lp_trace_dump_dir` | 295 | 92 | 1850 | trace.rs:211 dump_dir, trace.rs:218 dump_to_dir |
| `lp_trace_enable` | 291 | 88 | 1796 | trace.rs:186 enable |
| `lp_url` | 278 | 73 | 1630 | lib.rs:2093 url |
| `lp_wait_script` | 193 | 54 | 1222 | lib.rs:1631 wait_script |
| `lp_wait_selector` | 199 | 55 | 1247 | lib.rs:1642 wait_selector |

## Public surface

All-feature rustdoc items and inherent methods. Excludes private items and blanket trait methods.

| Kind | Path | Methods / fields / variants |
| --- | --- | --- |
| constant | `ORIGIN_STUB` | — |
| enum | `AccessKind` | Call, Get |
| enum | `By` | Attr, Css, Field, Placeholder, Rel, Role, Text, XPath, attr, css, email, field, is_css, parse, password, phone, placeholder, role, sms_code, text, xpath |
| enum | `Captcha` | Aliyun, Geetest, None |
| enum | `Capture` | Field, Text, field, text |
| enum | `DeviceMemory` | Gb0_25, Gb0_5, Gb1, Gb16, Gb2, Gb32, Gb4, Gb8, as_f64 |
| enum | `EngineMode` | Bundled, System, as_str, from_build |
| enum | `ErrorKind` | Eval, Fingerprint, Internal, Invalid, Navigate, NoPage, NotFound, Timeout |
| enum | `FailureKind` | Console, Eval, Http, JsError |
| enum | `Field` | Email, Password, Phone, Sms, as_str |
| enum | `HookAction` | Abort, Fulfill, Listen, Modify, Pause, as_str |
| enum | `Language` | Custom, De, DeDe, En, EnGb, EnUs, Es, EsEs, Fr, FrFr, IdId, ItIt, Ja, JaJp, Ko, KoKr, PtBr, Ru, RuRu, ThTh, ViVn, Zh, ZhCn, ZhHk, ZhTw, as_str, custom |
| enum | `Locale` | Custom, DeDe, EnGb, EnUs, EsEs, FrFr, JaJp, KoKr, PtBr, RuRu, ZhCn, ZhTw, as_str, custom |
| enum | `MatchKind` | Exact, Glob, Regex, as_str |
| enum | `MediaKind` | Audio, Image, Other, Video |
| enum | `NavigationStatus` | Challenge, Denied, Document, HttpError, NoResponse, RateLimited, Redirect |
| enum | `PageFaultKind` | Crypto, Error, Http, Rejection |
| enum | `PageResult` | AccessDenied, Challenge, Content, Empty, HttpError, NetworkError, RateLimited, RenderError |
| enum | `Preset` | ChromeLinux, ChromeMac, ChromeWin, Custom, FirefoxMac, FirefoxWin, SafariMac, as_str |
| enum | `Realm` | IFrame, Window, Worker |
| enum | `Rel` | Above, After, Before, Below, Child, Left, Next, Parent, Prev, Right |
| enum | `Rename` | Guid, Overwrite, Unique |
| enum | `Resource` | All, Document, Fetch, Image, Script, Stylesheet, Xhr, as_str |
| enum | `ScriptKind` | Eval, External, Inline |
| enum | `StorageKind` | Local, Session |
| enum | `Timezone` | AmericaChicago, AmericaLosAngeles, AmericaNewYork, AmericaSaoPaulo, AsiaBangkok, AsiaHongKong, AsiaKolkata, AsiaSeoul, AsiaShanghai, AsiaSingapore, AsiaTaipei, AsiaTokyo, Custom, EuropeBerlin, EuropeLondon, EuropeParis, Utc, as_str, custom |
| enum | `WaitUntil` | DomContentLoaded, Done, Load, NetworkAlmostIdle, NetworkIdle |
| fn | `block_on` | — |
| fn | `enter_worker` | — |
| fn | `is_blank_url` | — |
| fn | `join` | — |
| fn | `join_all` | — |
| fn | `origin_matches` | — |
| fn | `query_param` | — |
| fn | `runtime` | — |
| fn | `session_file` | — |
| fn | `worker_main` | — |
| fn | `jsrpc::call` | — |
| struct | `jsrpc::Endpoint` | borrow, borrow_mut, call, from, into, open, timeout, trust_pem, try_from, try_into, type_id, worker |
| struct | `jsrpc::JsRpc` | bind, bind_tls, handle, page_action, port, tls, url |
| macro | `cookies` | — |
| macro | `headers` | — |
| macro | `js` | — |
| macro | `json` | — |
| macro | `queries` | — |
| struct | `AsyncBrowser` | accept_dialog, add, add_cookies, add_hook, add_inject_script, alerts, body_text, capture, capture_alerts, capture_page_faults, check, clear_cookies, clear_extra_headers, clear_fingerprint, clear_hooks, clear_requests, clear_slots, clear_storage, clear_streams, click, click_any, click_at, click_download, click_on, click_text, click_texts, close_page, construct, context, cookie_list, cookies, delete, detect_captcha, dismiss_dialog, document_cookie, download, download_urls, download_with, downloads, drag, drag_by, drag_onto, drop_page, dump_to_dir, ele, ele_by, ele_rel, ensure_origin, ensure_origin_html, eval, eval_json, eval_script, eval_value, exists, fail, fail_request, fetch_bytes, fetch_bytes_with, fill, fill_any, fill_on, fill_password, fill_phone, fill_sms, frame_selector, frames, gc, get, head, heap_stats, hits, hook, hooks, hover, html, image_bytes, images, install, invoke, is_blank, jsrpc_action, last_nav, list_requests, load_cookies, load_session, local_storage, locator, media_bytes, media_file, medias, mouse_down, mouse_move, mouse_up, new_page, new_session, observe_requests, open, open_result, open_until, open_with, origin_ready, page_count, page_faults, page_result, pages, patch, pending, play, play_html, play_html_with, play_script, play_until, post, press, press_on, pump, put, quit, recent_hits, rect, replace_cookies, reply, req, request, reset_identity, restore_session, resume, run, save_image, save_session, save_url, screenshot, screenshot_clip, scroll, scroll_by, scroll_into_view, select, serve_jsrpc, serve_jsrpc_tls, session_json, session_storage, set_checked, set_cookie, set_cookies, set_cookies_json, set_dialog, set_download_dir, set_extra_header, set_file, set_files, set_fingerprint, set_frame, set_headers, set_jar, set_local_storage, set_page, set_proxy, set_proxy_auth, set_resources, set_session_storage, set_storage_json, set_user_agent, set_wait_ms, slide, slide_any, slot, spawn, storage, streams, tab, title, trace_clear, trace_disable, trace_dump, trace_enable, try_click, uncheck, url, view, wait_clickable, wait_download, wait_files, wait_function, wait_gone, wait_hidden, wait_on, wait_pending, wait_pending_url, wait_script, wait_selector, wait_sse, wait_stable, wait_tab, wait_title, wait_url, wait_visible, wait_ws, window_keys |
| struct | `AsyncHookBuilder` | abort, add, add_header, all, body, borrow, borrow_mut, document, exact, fetch, flags, from, fulfill, glob, header, ignore_case, into, listen, method, modify, pause, regex, resource, resources, set_body, set_header, set_method, set_url, status, try_from, try_into, type_id, xhr |
| struct | `AsyncReplyBuilder` | body, borrow, borrow_mut, from, header, into, send, status, try_from, try_into, type_id |
| struct | `AsyncRequest` | bearer, block, body, body_bytes, bytes, file, form, header, json, multipart, queries, query, send, spec, timeout_ms, upload |
| struct | `AsyncResumeBuilder` | add_header, body, borrow, borrow_mut, from, header, into, method, send, try_from, try_into, type_id, url |
| struct | `Browser` | accept_dialog, add, add_cookies, add_hook, add_inject_script, alerts, body_text, builder, callback, callback_call, callback_value, capture, capture_alerts, capture_page_faults, check, clear_cookies, clear_extra_headers, clear_fingerprint, clear_hooks, clear_requests, clear_slots, clear_storage, clear_streams, click, click_any, click_at, click_download, click_on, click_text, click_texts, close_page, close_tabs, construct, context, continue_request, cookie, cookie_list, cookies, defaults, delete, detect_captcha, dismiss_dialog, document_cookie, download, download_urls, download_with, downloads, drag, drag_by, drag_onto, drop_page, ele, ele_rel, ensure_origin, ensure_origin_html, ensure_origin_with, eval, eval_json, eval_script, eval_text, eval_value, exists, export_fingerprint, fail_request, fetch_bytes, fetch_bytes_with, fill, fill_any, fill_on, fill_password, fill_phone, fill_sms, fingerprint_sample, frame_list, frame_selector, frames, fulfill_request, gc, get, get_request, head, heap_stats, hits, hook, hook_hits, hook_list, hooks, hover, html, http, human_click, image_bytes, image_list, images, install, invoke, is_blank, jsrpc_action, last_nav, launch, list_requests, load_cookies, load_session, local_storage, media_bytes, media_file, media_list, medias, mouse_down, mouse_down_on, mouse_move, mouse_move_on, mouse_up, mouse_up_on, new, new_page, new_session, observe_requests, open, open_result, open_until, open_with, origin_ready, page_count, page_faults, page_iterators, page_list, page_result, pages, patch, pending, pending_requests, play, play_html, play_html_until, play_html_with, play_script, play_until, play_with, pool, post, press, press_on, protocol, pump, put, quit, recent_hits, rect, replace_cookies, reply, req, request, requests, reset_identity, resolve, restore_session, resume, save_image, save_session, save_url, screenshot, screenshot_clip, scroll, scroll_by, scroll_into_view, select, serve_jsrpc, serve_jsrpc_tls, session_json, session_storage, set_checked, set_cookie, set_cookies, set_cookies_json, set_dialog, set_download_dir, set_env, set_extra_header, set_file, set_files, set_fingerprint, set_fingerprint_json, set_frame, set_headers, set_jar, set_local_storage, set_page, set_proxy, set_proxy_auth, set_resources, set_session_storage, set_storage_json, set_user_agent, set_wait_ms, shared, slide, slide_any, slot, spawn, storage, storage_map, streams, tab, title, trace, try_click, uncheck, url, user_agent_data, value, view, wait_clickable, wait_download, wait_files, wait_function, wait_gone, wait_hidden, wait_on, wait_pending, wait_pending_url, wait_script, wait_selector, wait_sse, wait_stable, wait_tab, wait_title, wait_url, wait_visible, wait_ws, window_keys |
| struct | `BrowserBuilder` | chrome_linux, chrome_linux_amd, chrome_linux_intel, chrome_linux_nvidia, chrome_linux_random, chrome_mac, chrome_mac_intel, chrome_mac_m1, chrome_mac_m2, chrome_mac_m3, chrome_mac_m4, chrome_mac_m5, chrome_mac_random, chrome_win, chrome_win_amd, chrome_win_gtx1080, chrome_win_intel, chrome_win_laptop, chrome_win_random, chrome_win_rtx3060, chrome_win_rtx4070, chrome_win_rtx4090, cookie, cookies, fingerprint, firefox_mac, firefox_win, header, inject, launch, observe, open, patch, protocol, proxy, proxy_auth, random, resources, safari_mac, session, spawn, timeout_ms, user_agent, user_data |
| struct | `Business` | add_cookies, cookies, ensure_origin_html, eval, eval_json, gc, get, name, open, pid, replace_cookies, request, set_extra_header |
| struct | `BusinessOpts` | fingerprint, header, headers, protocol, proxy, user_agent |
| struct | `Call` | constructor, mount, new, on, options, script, then, watch |
| struct | `Callback` | borrow, borrow_mut, error, from, into, read, ready, show, success, try_from, try_into, type_id |
| struct | `Canvas` | new, noise, quiet, seed |
| struct | `Clip` | height, width, x, y |
| struct | `Cookie` | domain, expires, for_site, from_json, http_only, name, new, parse, parse_header, parse_netscape, path, same_site, secure, url, value |
| struct | `DownloadTask` | done, filename, guid, path, received, state, total, url |
| struct | `Elem` | above, after, before, below, child, click, fill, hover, left, next, parent, prev, right, sel, selector, text |
| struct | `EnvAccess` | api, args, count, kind, realm, value |
| struct | `EnvView` | borrow, borrow_mut, count, from, into, reads, try_from, try_into, type_id, value, was_read |
| struct | `Error` | kind, message |
| struct | `Failure` | kind, message, url |
| struct | `FetchOptions` | max_bytes, timeout_ms |
| struct | `Fingerprint` | accept_language, architecture, as_json, canvas, chrome_build, chrome_linux, chrome_linux_amd, chrome_linux_intel, chrome_linux_nvidia, chrome_linux_random, chrome_linux_random_seed, chrome_mac, chrome_mac_catalog, chrome_mac_imac, chrome_mac_intel, chrome_mac_m1, chrome_mac_m1max, chrome_mac_m1pro, chrome_mac_m2, chrome_mac_m2max, chrome_mac_m2pro, chrome_mac_m3, chrome_mac_m3max, chrome_mac_m3pro, chrome_mac_m4, chrome_mac_m4max, chrome_mac_m4pro, chrome_mac_m5, chrome_mac_mini, chrome_mac_random, chrome_mac_random_seed, chrome_win, chrome_win_amd, chrome_win_catalog, chrome_win_desk, chrome_win_gtx1080, chrome_win_gtx1660, chrome_win_intel, chrome_win_laptop, chrome_win_random, chrome_win_random_seed, chrome_win_rtx2060, chrome_win_rtx3060, chrome_win_rtx3060ti, chrome_win_rtx3070, chrome_win_rtx3080, chrome_win_rtx4060, chrome_win_rtx4070, chrome_win_rtx4070ti, chrome_win_rtx4080, chrome_win_rtx4090, chrome_win_rx6600, chrome_win_rx7800, chrome_win_uhd620, chrome_win_uhd770, connection, device_memory, en_gb, en_us, firefox_mac, firefox_win, geolocation, hardware_concurrency, ja_jp, json, ko_kr, language, languages, locale, max_touch_points, new, outer, platform, preset, random, random_seed, safari_mac, screen, screen_position, timezone, ua_full_version, unique, user_agent, viewport, webdriver, webgl, window_chrome, zh_cn, zh_tw |
| struct | `FingerprintExport` | instances, prototypes, values |
| struct | `FingerprintSample` | audio_hash, canvas_hash, fragment_high_precision, fragment_medium_range_max, max_texture_image_units, max_texture_size, platform, renderer, user_agent |
| struct | `Fleet` | business, detach, has, names, new |
| struct | `FrameInfo` | id, parent, url |
| struct | `Geo` | accuracy, beijing, hong_kong, latitude, london, longitude, los_angeles, new, new_york, seoul, shanghai, singapore, taipei, tokyo |
| struct | `GotoOptions` | ms, new, timeout_ms, wait_until |
| struct | `HeaderMap` | get, is_empty, items |
| struct | `HeapStats` | external, limit, malloced, physical, rss, total, used |
| struct | `Hook` | abort, action, action_abort, action_listen, action_pause, add_header, add_headers, all, body, document, exact, fetch, flags, fulfill, glob, header, ignore_case, listen, match_kind, method, modify, new, pause, regex, resource, resources, response_headers, set_body, set_header, set_headers, set_method, set_url, status, to_json, url, xhr |
| struct | `HookBuilder` | abort, add, add_header, all, body, borrow, borrow_mut, document, exact, fetch, flags, from, fulfill, glob, header, ignore_case, into, listen, method, modify, pause, regex, resource, resources, set_body, set_header, set_method, set_url, status, try_from, try_into, type_id, xhr |
| struct | `HookRule` | action, id, match_kind, method, resource, url |
| struct | `Html` | as_str, ele, eles, links, parse, title |
| struct | `HtmlNode` | attr, attrs, html, inner, tag, text |
| struct | `Http` | borrow, borrow_mut, delete, from, get, head, into, options, patch, post, post_json, put, req, request, send, send_json, try_from, try_into, type_id |
| struct | `HttpMsg` | body, body_sha256, borrow, borrow_mut, error_msg, form, from, header, id, into, json, method, query, resource_type, status, try_from, try_into, type_id, url |
| struct | `HttpRecord` | id, is_xhr, method, query, req_body, req_headers, res_body, res_headers, resource, status, url |
| struct | `HttpResponse` | body, bytes, ele, eles, error_for_status, header, headers, html, json, ok, status, text, url |
| struct | `HttpSpec` | body, body_b64, from_value, headers, method, new, query, send, timeout_ms, url |
| struct | `Hub` | detach, get, has, names, new, protocol, running, session, session_with |
| struct | `ImageInfo` | bytes, class_name, height, hint, id, kind, mime, ready, selector, src, width, x, y |
| struct | `IterState` | error, iterable, yielded |
| struct | `Locator` | click, fill, image_bytes, screenshot, wait |
| struct | `LpFuture` | block |
| struct | `MediaInfo` | bytes, height, kind, mime, ready, selector, source, src, url, width |
| struct | `MediaItem` | bytes, channels, data, decoded, file, height, http_id, id, kind, mime, sample_rate, samples, sha256, source, truncated, url, width |
| struct | `Modify` | add_header, add_headers, body, header, is_empty, method, new, set_body, set_headers, set_method, set_url, to_json, url |
| struct | `Multipart` | file, into_parts, new, text |
| struct | `Nav` | disposition, headers, ok, page_result, status, success, url |
| struct | `PageFault` | kind, message |
| struct | `PageInfo` | id, index, url |
| struct | `PageIterators` | brands, fonts, mime_types, plugins |
| struct | `PageView` | alerts, captcha, has_captcha, has_phone, looks_logged_in, password, phone, sms, text, title, url |
| struct | `Patch` | apply, domain, eval, hash, host, hostname, href, name, new, origin, pathname, port, protocol, referrer, script, search, site, stealth, title, to_script |
| struct | `PendingRequest` | action, body, headers, id, method, query, resource, rule_id, url |
| struct | `Play` | cookies_changed, released, status, url, value |
| struct | `PlayOpts` | ms, nav, nav_ms, wait_ms |
| struct | `PlayUntil` | and_cookie, and_function, call, cookie, function, keep_page, wait_ms |
| struct | `Rect` | center, height, width, x, y |
| struct | `ReplyBuilder` | body, borrow, borrow_mut, from, header, into, send, status, try_from, try_into, type_id |
| struct | `RequestBuilder` | basic, bearer, body, body_bytes, borrow, borrow_mut, bytes, file, form, form_bytes, from, header, headers, into, json, multipart, queries, query, send, spec, timeout_ms, try_from, try_into, type_id, upload |
| struct | `Resources` | all, iframe, iframes, image, images, none, stylesheet, stylesheets, worker, workers |
| struct | `ResumeBuilder` | add_header, body, borrow, borrow_mut, from, header, into, method, send, try_from, try_into, type_id, url |
| struct | `RuntimeInfo` | arch, engine, engine_mode, linux_ok, os, version, wsl |
| struct | `Screen` | avail_height, avail_width, fhd, hd, height, macbook_air_13, macbook_air_13_m2, macbook_pro_14, macbook_pro_16, new, qhd, uhd, width, wxga |
| struct | `Script` | embedded, external, label, program, source |
| struct | `ScriptEvent` | kind, ok, preview, url |
| struct | `Session` | add_cookies, borrow, borrow_mut, browser, cookie_list, cookies, delete, document_cookie, drop_page, ensure_origin, ensure_origin_html, from, from_browser, gc, get, http, into, into_browser, is_blank, launch, new, open, origin_ready, patch, play, play_html, play_html_with, play_until, post, post_json, protocol, put, replace_cookies, req, request, reset_identity, send, send_json, set_env, set_extra_header, set_proxy, set_proxy_auth, set_user_agent, shared, try_from, try_into, type_id |
| struct | `Slot` | add_cookies, browser, cookie_list, cookies, fingerprint_key, get, name, open_tab, post, replace_cookies, req, reset_identity, tab |
| struct | `SlotOpts` | fingerprint, observe, protocol, proxy, user_agent |
| struct | `StreamEvent` | data, event, id, is_sse, is_ws, kind, phase, url |
| struct | `Tab` | add_cookies, click, close, document_cookie, ensure_origin, ensure_origin_html, eval, eval_json, fill, get, html, is_blank, name, open, open_with, origin_ready, page_id, post, replace_cookies, req, reset_identity, run, slot, title, url, wait_selector, wait_visible |
| struct | `Trace` | borrow, borrow_mut, clear, disable, dump, dump_dir, dump_to_dir, enable, env, failures, from, into, media, request, requests, response, scripts, try_from, try_into, type_id |
| struct | `UaBrand` | brand, version |
| struct | `UserAgentData` | architecture, bitness, brands, form_factors, full_version_list, mobile, model, platform, platform_version, ua_full_version, wow64 |
| struct | `Viewport` | device_scale_factor, fhd, hd, height, new, qhd, qhd_win, retina, uhd_win, width |
| struct | `Webgl` | amd_rx_6600, amd_rx_6800, amd_rx_7800, apple_m1, apple_m1_max, apple_m1_pro, apple_m2, apple_m2_max, apple_m2_pro, apple_m3, apple_m3_max, apple_m3_pro, apple_m4, apple_m4_max, apple_m4_pro, apple_m5, intel_iris_xe, intel_uhd_620, intel_uhd_630, intel_uhd_770, linux_amd_rx_6800, linux_intel_iris_xe, linux_intel_uhd_620, linux_nvidia_rtx_3060, linux_nvidia_rtx_4070, mac_intel_iris_plus, mac_intel_uhd_630, mac_radeon_pro_5300, new, nvidia_gtx_1080, nvidia_gtx_1660_super, nvidia_rtx_2060, nvidia_rtx_3060, nvidia_rtx_3060_ti, nvidia_rtx_3070, nvidia_rtx_3080, nvidia_rtx_4060, nvidia_rtx_4070, nvidia_rtx_4070_ti, nvidia_rtx_4080, nvidia_rtx_4090, renderer, vendor, version |
| struct | `XhrWatch` | request, response, urls |
| trait | `CookieInput` | to_cookies |
| type | `HookHit` | action, body, headers, id, method, resource, rule_id, url |
| type | `Result` | Err, Ok |
| fn | `vision::find_patch` | — |
| fn | `vision::gap_left` | — |
| fn | `vision::restore_png` | — |
| fn | `vision::slide_gap` | — |
| struct | `vision::Gap` | bg_h, bg_w, score, x |
| struct | `vision::Glyph` | score, text, x, y |
| struct | `vision::GlyphReader` | borrow, borrow_mut, chars, from, into, order, read, save_plates, sequence, sim, start, try_from, try_into, type_id |
| struct | `vision::PatchHit` | h, score, w, x, y |
| struct | `vision::Siglip` | score_image, score_text, start |

136 public items; 1638 named members; 85 distinct FFI references.
