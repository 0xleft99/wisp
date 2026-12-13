// Chrome-shaped HTTP/2 SETTINGS + connection WINDOW_UPDATE, applied by
// intercepting nghttp2 calls from curl (see lp_http2_hook.h).
//
// Current Chrome (119+) Akamai string:
//   1:65536;2:0;4:6291456;6:262144|15663105|0|m,a,s,p
// Do not advertise SETTINGS 3/5/8/9 — those belong to older Chrome or
// other browsers and fail a Chrome 140 UA check.

#include "lp_http2_settings.h"

#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

#include <nghttp2/nghttp2.h>
#include "nghttp2_session.h"

#define LP_CHROME_HEADER_TABLE_SIZE 65536u
#define LP_CHROME_INITIAL_WINDOW_SIZE 6291456u
#define LP_CHROME_MAX_HEADER_LIST_SIZE 262144u
#define LP_CHROME_CONNECTION_WINDOW 15728640 /* 65535 + 15663105 */

static atomic_int g_chrome = 0;

static const nghttp2_settings_entry k_chrome_settings[] = {
    {NGHTTP2_SETTINGS_HEADER_TABLE_SIZE, LP_CHROME_HEADER_TABLE_SIZE},
    {NGHTTP2_SETTINGS_ENABLE_PUSH, 0},
    {NGHTTP2_SETTINGS_INITIAL_WINDOW_SIZE, LP_CHROME_INITIAL_WINDOW_SIZE},
    {NGHTTP2_SETTINGS_MAX_HEADER_LIST_SIZE, LP_CHROME_MAX_HEADER_LIST_SIZE},
};

static int chrome_on(void) {
    return atomic_load_explicit(&g_chrome, memory_order_relaxed) != 0;
}

void lp_http2_use_chrome_settings(int on) {
    atomic_store_explicit(&g_chrome, on ? 1 : 0, memory_order_relaxed);
}

int lp_http2_chrome_enabled(void) {
    return chrome_on();
}

uint32_t lp_http2_chrome_connection_window(void) {
    return LP_CHROME_CONNECTION_WINDOW;
}

size_t lp_http2_chrome_settings_copy(int32_t *ids, uint32_t *vals, size_t cap) {
    const size_t n = sizeof(k_chrome_settings) / sizeof(k_chrome_settings[0]);
    const size_t out = n < cap ? n : cap;
    size_t i;
    for (i = 0; i < out; i++) {
        if (ids)
            ids[i] = k_chrome_settings[i].settings_id;
        if (vals)
            vals[i] = k_chrome_settings[i].value;
    }
    return n;
}

static int looks_like_curl_hello(const nghttp2_settings_entry *iv, size_t niv) {
    /* curl populate_settings always emits 3 entries: streams, window, push. */
    if (niv >= 3)
        return 1;
    /* Later curl may send a one-entry INITIAL_WINDOW_SIZE update. */
    if (niv == 1 && iv && iv[0].settings_id == NGHTTP2_SETTINGS_INITIAL_WINDOW_SIZE)
        return 1;
    return 0;
}

int lp_nghttp2_submit_settings(nghttp2_session *session, uint8_t flags,
    const nghttp2_settings_entry *iv, size_t niv) {
    if (chrome_on() && looks_like_curl_hello(iv, niv)) {
        if (niv == 1) {
            nghttp2_settings_entry one = {
                NGHTTP2_SETTINGS_INITIAL_WINDOW_SIZE,
                LP_CHROME_INITIAL_WINDOW_SIZE,
            };
            return nghttp2_submit_settings(session, flags, &one, 1);
        }
        return nghttp2_submit_settings(session, flags, k_chrome_settings,
            sizeof(k_chrome_settings) / sizeof(k_chrome_settings[0]));
    }
    return nghttp2_submit_settings(session, flags, iv, niv);
}

ssize_t lp_nghttp2_pack_settings_payload(uint8_t *buf, size_t buflen,
    const nghttp2_settings_entry *iv, size_t niv) {
    if (chrome_on() && looks_like_curl_hello(iv, niv) && niv != 1) {
        return nghttp2_pack_settings_payload(buf, buflen, k_chrome_settings,
            sizeof(k_chrome_settings) / sizeof(k_chrome_settings[0]));
    }
    return nghttp2_pack_settings_payload(buf, buflen, iv, niv);
}

int lp_nghttp2_session_set_local_window_size(nghttp2_session *session,
    uint8_t flags, int32_t stream_id, int32_t window_size) {
    if (chrome_on() && stream_id == 0 && window_size > (int32_t)LP_CHROME_CONNECTION_WINDOW) {
        window_size = (int32_t)LP_CHROME_CONNECTION_WINDOW;
    }
    return nghttp2_session_set_local_window_size(session, flags, stream_id,
        window_size);
}

#define LP_NV_STACK 64

static int nv_name_is(const nghttp2_nv *nv, const char *name, size_t nlen) {
    return nv->namelen == nlen && memcmp(nv->name, name, nlen) == 0;
}

/* Chrome 119+ Akamai / JA4H pseudo order: m,a,s,p */
static int chrome_pseudo_rank(const nghttp2_nv *nv) {
    if (nv_name_is(nv, ":method", 7))
        return 0;
    if (nv_name_is(nv, ":authority", 10))
        return 1;
    if (nv_name_is(nv, ":scheme", 7))
        return 2;
    if (nv_name_is(nv, ":path", 5))
        return 3;
    return -1;
}

static void lp_reorder_chrome_nva(nghttp2_nv *nva, size_t nvlen) {
    nghttp2_nv stack[LP_NV_STACK];
    nghttp2_nv *scratch = stack;
    nghttp2_nv *heap = NULL;
    nghttp2_nv picked[4];
    int have[4] = {0, 0, 0, 0};
    size_t i, o = 0;

    if (!nva || nvlen < 2)
        return;

    if (nvlen > LP_NV_STACK) {
        heap = (nghttp2_nv *)malloc(nvlen * sizeof(*heap));
        if (!heap)
            return;
        scratch = heap;
    }
    memcpy(scratch, nva, nvlen * sizeof(*nva));

    for (i = 0; i < nvlen; i++) {
        int rank = chrome_pseudo_rank(&scratch[i]);
        if (rank >= 0 && !have[rank]) {
            picked[rank] = scratch[i];
            have[rank] = 1;
            scratch[i].name = NULL;
        }
    }

    if (!have[0]) {
        free(heap);
        return;
    }

    for (i = 0; i < 4; i++) {
        if (have[i])
            nva[o++] = picked[i];
    }
    for (i = 0; i < nvlen; i++) {
        if (scratch[i].name)
            nva[o++] = scratch[i];
    }
    free(heap);
}

void lp_http2_reorder_chrome_names(const char **names, size_t n) {
    nghttp2_nv stack[LP_NV_STACK];
    nghttp2_nv *nva = stack;
    nghttp2_nv *heap = NULL;
    static const uint8_t dummy[] = "";
    size_t i;

    if (!names || n == 0)
        return;
    if (n > LP_NV_STACK) {
        heap = (nghttp2_nv *)malloc(n * sizeof(*heap));
        if (!heap)
            return;
        nva = heap;
    }
    for (i = 0; i < n; i++) {
        const char *s = names[i] ? names[i] : "";
        nva[i].name = (const uint8_t *)s;
        nva[i].value = dummy;
        nva[i].namelen = strlen(s);
        nva[i].valuelen = 0;
        nva[i].flags = 0;
    }
    lp_reorder_chrome_nva(nva, n);
    for (i = 0; i < n; i++)
        names[i] = (const char *)nva[i].name;
    free(heap);
}

/* Chromium sets PRIORITY on the opening HEADERS frame and nowhere else.
   Captured flags are 0x25, payload 80 00 00 00 ff: exclusive, dependency 0,
   weight byte 255. The weight does not follow the Priority header urgency.
   nghttp2 1.69 ignores pri_spec, so the queued frame is stamped after
   submit and the packer emits the five-byte prefix. */
static int chrome_headers_weight(void) {
    return 256;
}

static void stamp_chrome_headers_priority(nghttp2_session *session,
    int32_t stream_id, int weight) {
    nghttp2_outbound_item *item;
    for (item = session->ob_syn.head; item; item = item->qnext) {
        if (item->frame.hd.type != NGHTTP2_HEADERS)
            continue;
        if (item->frame.hd.stream_id != stream_id)
            continue;
        item->frame.hd.flags =
            (uint8_t)(item->frame.hd.flags | NGHTTP2_FLAG_PRIORITY);
        nghttp2_priority_spec_init(&item->frame.headers.pri_spec, 0, weight, 1);
        return;
    }
}

int32_t lp_nghttp2_submit_request(nghttp2_session *session,
    const nghttp2_priority_spec *pri_spec, const nghttp2_nv *nva, size_t nvlen,
    const nghttp2_data_provider *data_prd, void *stream_user_data) {
    nghttp2_nv stack[LP_NV_STACK];
    const nghttp2_nv *use = nva;
    nghttp2_nv *heap = NULL;
    int32_t rv;

    if (chrome_on() && nva && nvlen) {
        nghttp2_nv *copy = stack;
        if (nvlen > LP_NV_STACK) {
            heap = (nghttp2_nv *)malloc(nvlen * sizeof(*heap));
            if (heap)
                copy = heap;
        }
        if (nvlen <= LP_NV_STACK || heap) {
            memcpy(copy, nva, nvlen * sizeof(*copy));
            lp_reorder_chrome_nva(copy, nvlen);
            use = copy;
        }
        /* No standalone PRIORITY frames. The HEADERS prefix is stamped
           below; nghttp2 1.69 drops pri_spec. */
        pri_spec = NULL;
    }
    rv = nghttp2_submit_request(session, pri_spec, use, nvlen, data_prd,
        stream_user_data);
    if (chrome_on() && rv > 0)
        stamp_chrome_headers_priority(session, rv, chrome_headers_weight());
    free(heap);
    return rv;
}
