# Image-heavy storefronts: peak and post-close memory

**Three concurrent reads used 7.4–16.8% less peak memory.** The result did
not extend to every phase: two seconds after closing three apparel pages,
the live worker used **348.0 MiB instead of 186.3 MiB**. CPU and throughput
changes were small or inconsistent on repeat runs.

## Test conditions

- 2026-12-18, macOS arm64, 10 cores, 24 GiB, release builds. All arrows
  show baseline `62cd1278e` → candidate `7ad0862e5`. Both builds included
  local edits. This is a comparison of those binaries, not an isolated
  attribution to one commit or a benchmark of a clean checkout.
- Three storefront layouts, 117 distinct unmodified photographs and banners
  (107 JPEG, 10 WebP). The pixel counts below exclude PNG and SVG. No
  downscaling, transcoding or synthetic replacements.
- A memory-backed loopback server sent `no-store` responses. The home pages
  retained local CSS and scripts. The catalog used 42 instances of the
  product card template. External fonts and icon scripts were removed;
  footwear images loaded eagerly. These are local replay times, not
  production site latency. No third-party assets are distributed here.

| Layout | Image elements | Distinct JPEG/WebP files | Source megapixels |
| --- | ---: | ---: | ---: |
| Apparel | 87 | 53 | 29.43 |
| Catalog | 130 | 42 | 15.70 |
| Footwear | 27 | 22 | 2.31 |

## Concurrent reads

Each pair alternated run order. Each run used a new process and one browser
with N concurrent reads of the same layout using distinct query strings.
Batch time includes startup and page creation through the last read, not
shutdown. Rate is completed pages divided by batch time, not steady-state
capacity. CPU is user plus system time over the whole child lifetime;
peak RSS is the process high-water mark. Neither includes the server.
Each column reports its own median.

| Page | N | Pairs | Batch ms | CPU ms | Pages/s | Peak RSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Apparel | 1 | 10 | 106.5 → 124.5 | 218.9 → 248.0 | 9.39 → 8.03 | 246.6 → 237.5 |
| Apparel | 2 | 10 | 164.0 → 170.0 | 464.8 → 458.3 | 12.20 → 11.77 | 433.1 → 371.6 |
| Apparel | 3 | 10 | 227.0 → 210.5 | 700.5 → 698.1 | 13.22 → 14.25 | 601.2 → 500.0 |
| Catalog | 1 | 10 | 120.0 → 117.5 | 220.7 → 220.3 | 8.33 → 8.51 | 190.5 → 181.3 |
| Catalog | 2 | 10 | 164.5 → 164.0 | 419.0 → 415.5 | 12.16 → 12.20 | 295.0 → 273.7 |
| Catalog | 3 | 10 | 202.0 → 207.5 | 622.8 → 614.9 | 14.85 → 14.46 | 409.0 → 369.0 |
| Footwear | 1 | 10 | 91.5 → 90.5 | 125.4 → 124.9 | 10.93 → 11.05 | 111.5 → 106.9 |
| Footwear | 2 | 10 | 118.5 → 114.0 | 197.0 → 197.6 | 16.88 → 17.54 | 150.0 → 143.3 |
| Footwear | 3 | 10 | 143.0 → 141.5 | 274.0 → 271.3 | 20.98 → 21.20 | 192.5 → 178.2 |

Peak RSS fell in 89 of 90 pairs. All 540 reads across the primary and
repeat series succeeded. A successful read alone does not verify pixels.

### Separate repeat runs

| Page | N | Pairs | Batch ms | CPU ms | Pages/s | Peak RSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Apparel | 1 | 30 | 121.0 → 124.0 | 243.3 → 243.3 | 8.26 → 8.06 | 263.2 → 234.6 |
| Apparel | 3 | 10 | 227.0 → 222.0 | 701.9 → 685.8 | 13.22 → 13.52 | 603.7 → 502.5 |
| Catalog | 3 | 10 | 204.0 → 203.5 | 623.5 → 618.3 | 14.71 → 14.74 | 401.3 → 362.7 |

The single apparel page initially took 16.9% longer. In 30 additional
pairs the difference was 2.5% with equal median CPU time. The three-page
catalog rate changed from a 2.7% drop to a 0.2% gain. Neither run series
establishes a general speedup.

## Worker memory after close

A separate live worker opened N pages sequentially, kept them open together,
then closed them all. Values are median RSS in MiB sampled with `ps`.
The loaded column is a snapshot, not the high-water mark above.

| Page | N | Pairs | Idle | Loaded | Zero pages | After 2 s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Apparel | 1 | 4 | 25.1 → 25.1 | 265.4 → 240.6 | 264.1 → 239.2 | 245.0 → 219.6 |
| Apparel | 3 | 4 | 25.2 → 25.1 | 602.2 → 504.5 | 252.8 → 387.1 | 186.3 → 348.0 |
| Catalog | 1 | 4 | 25.1 → 25.1 | 190.6 → 182.0 | 189.7 → 181.0 | 163.1 → 154.8 |
| Catalog | 3 | 4 | 25.1 → 25.1 | 408.6 → 376.7 | 384.1 → 346.8 | 323.7 → 289.9 |
| Footwear | 1 | 4 | 25.2 → 25.1 | 110.6 → 106.3 | 110.0 → 105.4 | 106.9 → 102.3 |
| Footwear | 3 | 4 | 25.2 → 25.1 | 187.3 → 176.0 | 182.6 → 176.2 | 158.8 → 152.4 |

All 48 workers reached zero pages. Of 96 close replies, 11 were successful
and 85 reported `Closed`. Page lease cleanup can precede the explicit
close command. The page count was checked independently; `Closed` was not
counted as a successful reply. All 96 documents reported HTTP 200 and
completed loading. Raster image dimensions matched the sources. CSS
backgrounds were checked by request only. GL sampling warnings were seen;
this was not a pixel comparison.

Five of six cases improved at two seconds. For three apparel pages, two
additional pairs still showed 186.7–189.6 → 349.4–349.9 MiB at ten seconds
with zero pages. RSS alone cannot distinguish live references, caches and
memory retained by the allocator. This is a regression, not proof of a leak.

## Comparing future builds

Use the [headless lab](../labs/servo-headless/README.md) for controlled
synthetic tests. Its timing boundaries differ from this study. For a
photographic comparison, freeze the same authorized assets for both builds,
verify file hashes and dimensions, alternate build order, and sample the
worker before and after close. Keep timing and retention runs separate.
The original replay assets and local drivers are not part of the checkout.
