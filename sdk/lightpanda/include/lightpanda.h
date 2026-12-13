#ifndef LIGHTPANDA_H
#define LIGHTPANDA_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

enum {
    LP_OK = 0,
    LP_ERR_INVALID = 1,
    LP_ERR_FINGERPRINT = 2,
    LP_ERR_NAVIGATE = 3,
    LP_ERR_EVAL = 4,
    LP_ERR_TIMEOUT = 5,
    LP_ERR_NO_PAGE = 6,
    LP_ERR_INTERNAL = 7,
    LP_ERR_NOT_FOUND = 8,
};

typedef struct LpRuntime LpRuntime;

typedef struct LpBuf {
    uint8_t *ptr;
    size_t len;
} LpBuf;

LpRuntime *lp_runtime_new(void);
void lp_runtime_free(LpRuntime *rt);
const char *lp_last_error(const LpRuntime *rt);
int lp_set_wait_ms(LpRuntime *rt, uint32_t wait_ms);
int lp_set_user_agent(LpRuntime *rt, const uint8_t *ptr, size_t len);
int lp_set_fingerprint(LpRuntime *rt, const uint8_t *ptr, size_t len);
int lp_clear_fingerprint(LpRuntime *rt);
int lp_add_inject_script(LpRuntime *rt, const uint8_t *ptr, size_t len);

int lp_new_session(LpRuntime *rt);
int lp_set_proxy(LpRuntime *rt, const uint8_t *ptr, size_t len);
int lp_set_extra_header(LpRuntime *rt, const uint8_t *nptr, size_t nlen, const uint8_t *vptr, size_t vlen);
int lp_clear_extra_headers(LpRuntime *rt);
int lp_cookies(LpRuntime *rt, LpBuf *out);
int lp_set_cookies(LpRuntime *rt, const uint8_t *ptr, size_t len);
int lp_clear_cookies(LpRuntime *rt);
int lp_storage(LpRuntime *rt, int kind, LpBuf *out);
int lp_set_storage(LpRuntime *rt, int kind, const uint8_t *ptr, size_t len);
int lp_clear_storage(LpRuntime *rt, int kind);
int lp_session(LpRuntime *rt, LpBuf *out);
int lp_set_session(LpRuntime *rt, const uint8_t *ptr, size_t len);

int lp_goto(LpRuntime *rt, const uint8_t *ptr, size_t len);
int lp_goto_ex(LpRuntime *rt, const uint8_t *ptr, size_t len, uint32_t timeout_ms, int wait_until);
int lp_wait_script(LpRuntime *rt, const uint8_t *ptr, size_t len, uint32_t timeout_ms);
int lp_wait_selector(LpRuntime *rt, const uint8_t *ptr, size_t len, uint32_t timeout_ms);
int lp_click(LpRuntime *rt, const uint8_t *ptr, size_t len);
int lp_fill(LpRuntime *rt, const uint8_t *sptr, size_t slen, const uint8_t *tptr, size_t tlen);
int lp_press(LpRuntime *rt, const uint8_t *kptr, size_t klen, const uint8_t *sptr, size_t slen);
int lp_hover(LpRuntime *rt, const uint8_t *ptr, size_t len);
int lp_scroll(LpRuntime *rt, const uint8_t *ptr, size_t len, int32_t x, int32_t y);
int lp_scroll_into_view(LpRuntime *rt, const uint8_t *ptr, size_t len);
int lp_select(LpRuntime *rt, const uint8_t *sptr, size_t slen, const uint8_t *vptr, size_t vlen);
int lp_check(LpRuntime *rt, const uint8_t *ptr, size_t len, int checked);
int lp_set_files(LpRuntime *rt, const uint8_t *sptr, size_t slen, const uint8_t *pptr, size_t plen);
int lp_set_dialog(LpRuntime *rt, int accept, const uint8_t *ptr, size_t len);
int lp_drag(LpRuntime *rt, const uint8_t *fptr, size_t flen, const uint8_t *tptr, size_t tlen);
int lp_mouse_event(LpRuntime *rt, int typ, double x, double y);
int lp_mouse_selector(LpRuntime *rt, int typ, double x, double y, const uint8_t *ptr, size_t len);
int lp_pump(LpRuntime *rt, uint32_t ms);
int lp_eval(LpRuntime *rt, const uint8_t *ptr, size_t len, LpBuf *out);
int lp_eval_json(LpRuntime *rt, const uint8_t *ptr, size_t len, LpBuf *out);
int lp_html(LpRuntime *rt, LpBuf *out);
int lp_url(LpRuntime *rt, LpBuf *out);

int lp_new_page(LpRuntime *rt);
int lp_page_count(LpRuntime *rt);
int lp_set_page(LpRuntime *rt, uint32_t index);
int lp_close_page(LpRuntime *rt);
int lp_pages(LpRuntime *rt, LpBuf *out);
int lp_frames(LpRuntime *rt, LpBuf *out);
int lp_set_frame(LpRuntime *rt, uint32_t frame_id);
int lp_frame_selector(LpRuntime *rt, const uint8_t *ptr, size_t len);

int lp_observe_requests(LpRuntime *rt, int on);
int lp_requests(LpRuntime *rt, LpBuf *out);
int lp_request(LpRuntime *rt, uint32_t id, LpBuf *out);
int lp_clear_requests(LpRuntime *rt);
int lp_trace_enable(LpRuntime *rt);
int lp_trace_disable(LpRuntime *rt);
int lp_trace_clear(LpRuntime *rt);
int lp_trace_dump(LpRuntime *rt, LpBuf *out);
int lp_trace_dump_dir(LpRuntime *rt, const uint8_t *ptr, size_t len);

int lp_images(LpRuntime *rt, LpBuf *out);
int lp_image_bytes(LpRuntime *rt, const uint8_t *ptr, size_t len, LpBuf *out);
int lp_medias(LpRuntime *rt, LpBuf *out);
int lp_media_bytes(LpRuntime *rt, const uint8_t *ptr, size_t len, LpBuf *out);
int lp_media_file(LpRuntime *rt, const uint8_t *ptr, size_t len, LpBuf *out);
int lp_fetch(LpRuntime *rt, const uint8_t *ptr, size_t len, uint32_t timeout_ms, uint32_t max_bytes, LpBuf *out);
int lp_download(LpRuntime *rt, const uint8_t *uptr, size_t ulen, const uint8_t *pptr, size_t plen, uint32_t timeout_ms);
int lp_http(LpRuntime *rt, const uint8_t *ptr, size_t len, LpBuf *out_meta, LpBuf *out_body);
int lp_nav(LpRuntime *rt, LpBuf *out);
int lp_set_download(LpRuntime *rt, const uint8_t *ptr, size_t len, int mode);
int lp_downloads(LpRuntime *rt, LpBuf *out);
int lp_streams(LpRuntime *rt, LpBuf *out);
int lp_clear_streams(LpRuntime *rt);
int lp_capture(LpRuntime *rt, const uint8_t *ptr, size_t len, float x, float y, float w, float h, LpBuf *out);

int lp_hook_add(LpRuntime *rt, const uint8_t *ptr, size_t len, uint32_t *out_id);
int lp_hook_clear(LpRuntime *rt);
int lp_hooks(LpRuntime *rt, LpBuf *out);
int lp_hook_pending(LpRuntime *rt, LpBuf *out);
int lp_hook_hits(LpRuntime *rt, LpBuf *out);
int lp_hook_continue(LpRuntime *rt, uint32_t id, const uint8_t *ptr, size_t len);
int lp_hook_fulfill(LpRuntime *rt, uint32_t id, const uint8_t *ptr, size_t len);
int lp_hook_fail(LpRuntime *rt, uint32_t id);

void lp_buf_free(LpBuf buf);

#ifdef __cplusplus
}
#endif

#endif
