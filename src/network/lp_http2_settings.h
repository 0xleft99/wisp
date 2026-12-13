#ifndef LP_HTTP2_SETTINGS_H
#define LP_HTTP2_SETTINGS_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

void lp_http2_use_chrome_settings(int on);
int lp_http2_chrome_enabled(void);
uint32_t lp_http2_chrome_connection_window(void);
size_t lp_http2_chrome_settings_copy(int32_t *ids, uint32_t *vals, size_t cap);
void lp_http2_reorder_chrome_names(const char **names, size_t n);

#ifdef __cplusplus
}
#endif

#endif
