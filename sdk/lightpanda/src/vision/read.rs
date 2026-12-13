//! Glyph reader for font checks.
//!
//! One process stays up so the models load once. [`GlyphReader::read`] returns
//! every character it can see. [`GlyphReader::order`] returns centers from a
//! text prompt. [`GlyphReader::sequence`] returns centers from a prompt picture,
//! left to right, which is a click-in-order captcha.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

const WORKER_PY: &str = r#"import os, sys
root = sys.argv[1]
sys.path.insert(0, root)
sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8")
from glyph_match import click_order, read_glyphs, read_char, _reader, _embed
from lift_ink import flatten, ink_mask
from src.utils.matchingMode import find_overall_index_fast, open_image
from src.utils.ver_onnx import PreONNX
from src.utils.yolo_onnx import YOLO
yolo = YOLO(os.path.join(root, "model", "best_v3.onnx"), conf_threshold=0.12)
pre_net = PreONNX(os.path.join(root, "model", "pre_model_v7.onnx"))
_reader()
sys.stdout.write("READY\n")
sys.stdout.flush()

def boxes_of(img):
    boxes = []
    for box in yolo.inference(img):
        if int(box[5]) != 0:
            continue
        x1, y1, x2, y2 = [int(v) for v in box[:4]]
        x1, y1 = max(0, x1), max(0, y1)
        x2, y2 = min(img.shape[1], x2), min(img.shape[0], y2)
        if x2 - x1 < 8 or y2 - y1 < 8:
            continue
        boxes.append((x1, y1, x2, y2, (x1 + x2) / 2.0, (y1 + y2) / 2.0, float(box[4])))
    boxes.sort(key=lambda item: item[6], reverse=True)
    kept = []
    def overlap(a, b):
        ax1, ay1, ax2, ay2 = a[:4]
        bx1, by1, bx2, by2 = b[:4]
        iw = max(0, min(ax2, bx2) - max(ax1, bx1))
        ih = max(0, min(ay2, by2) - max(ay1, by1))
        return iw * ih / float(max(1, (ax2 - ax1) * (ay2 - ay1)))
    for box in boxes:
        if any(overlap(box, old) > 0.55 for old in kept):
            continue
        kept.append(box)
    return [(b[0], b[1], b[2], b[3], b[4], b[5]) for b in kept]

def split_plates(path):
    import numpy as np
    import cv2
    raw = cv2.imread(path, cv2.IMREAD_UNCHANGED)
    if raw is None or raw.ndim != 3 or raw.shape[2] != 4:
        raise RuntimeError("tpl")
    alpha = raw[:, :, 3] > 38
    # A colored curve cuts gray glyphs into slivers. Closing only the
    # gray pixels joins a character without gluing it to the next one.
    # A full-width row is the older stroke; keep that path when the
    # gray split is not four plates.
    bgr = raw[:, :, :3].astype(np.int16)
    sat = bgr.max(axis=2) - bgr.min(axis=2)
    gray = alpha & (sat < 40)
    def column_runs(mask):
        cols = np.asarray(mask).sum(axis=0)
        found = []
        start = None
        width = int(mask.shape[1])
        for x, on in enumerate(cols > 2):
            on = bool(on)
            if on and start is None:
                start = x
            if (not on) and start is not None:
                if x - start >= 10:
                    found.append([start, x])
                start = None
        if start is not None and width - start >= 10:
            found.append([start, width])
        return found
    # A 7px close glues neighboring characters (their gap is often 5px)
    # and still misses the stroke cut inside a character (often ~11px).
    closed = cv2.morphologyEx(gray.astype(np.uint8), cv2.MORPH_CLOSE, cv2.getStructuringElement(cv2.MORPH_RECT, (3, 1)))
    def merge_fragments(found):
        # Join a sliver back onto the character it was cut from. Two
        # full characters sit closer than that sliver's gap, so the
        # nearest gap is the wrong pair. A sliver is the narrow run;
        # attach it to the side that comes out near the other widths.
        found = [list(item) for item in found]
        while len(found) > 4:
            widths = [item[1] - item[0] for item in found]
            frag = int(np.argmin(widths))
            others = [widths[i] for i in range(len(widths)) if i != frag]
            if not others:
                break
            med = float(np.median(others))
            if widths[frag] > 0.62 * med:
                break
            best = None
            for pair in (frag - 1, frag):
                if pair < 0 or pair + 1 >= len(found):
                    continue
                merged = found[pair + 1][1] - found[pair][0]
                if merged > med * 1.45:
                    continue
                score = abs(merged - med)
                if best is None or score < best[0]:
                    best = (score, pair)
            if best is None:
                break
            pair = best[1]
            found = found[:pair] + [[found[pair][0], found[pair + 1][1]]] + found[pair + 2:]
        return found
    # The stroke cuts one glyph into two gray pieces. Join that sliver
    # before falling back to the colored ink.
    runs = merge_fragments(column_runs(closed))
    cleaned = gray
    if len(runs) != 4:
        rows = alpha.sum(axis=1)
        cleaned = alpha.copy()
        cleaned[rows > int(0.42 * alpha.shape[1])] = False
        if int(cleaned.sum()) < 80:
            cleaned = alpha
        runs = merge_fragments(column_runs(cleaned))
    if len(runs) != 4:
        raise RuntimeError("plates")
    plates = []
    for a, b in runs:
        ys, xs = np.where(cleaned[:, a:b])
        if len(xs) < 8:
            raise RuntimeError("plates")
        plate = np.full((int(ys.max() - ys.min() + 1), int(xs.max() - xs.min() + 1), 3), 255, np.uint8)
        plate[ys - ys.min(), xs - xs.min()] = 0
        plates.append(plate)
    return plates

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    parts = line.split("\t")
    try:
        kind = parts[0]
        if kind == "ORDER":
            img = open_image(parts[1])
            flat = flatten(img, ink_mask(img)[0])
            chars = [ch for ch in parts[2] if "\u4e00" <= ch <= "\u9fff"]
            boxes = boxes_of(img)
            if len(boxes) < len(chars):
                raise RuntimeError("few")
            points = click_order(flat, boxes, chars)
            if not points:
                raise RuntimeError("none")
            sys.stdout.write(" ".join("%.0f %.0f" % (x, y) for x, y in points) + "\n")
        elif kind == "STRIP":
            plates = split_plates(parts[1])
            chars = []
            for plate in plates:
                ch, s = read_char(plate)
                if not ch or s < 0.45:
                    raise RuntimeError("read")
                chars.append(ch)
            sys.stdout.write("".join(chars) + "\n")
        elif kind == "PLATES":
            import cv2
            plates = split_plates(parts[1])
            os.makedirs(parts[2], exist_ok=True)
            for i, plate in enumerate(plates):
                cv2.imwrite(os.path.join(parts[2], "%d.png" % (i + 1)), plate)
            sys.stdout.write("OK\n")
        elif kind == "SEQUENCE":
            import itertools
            import cv2
            import numpy as np
            plates = split_plates(parts[2])
            scene = open_image(parts[1])
            found = []
            for box in yolo.inference(scene):
                if int(box[5]) != 0 or float(box[4]) < 0.50:
                    continue
                x1, y1, x2, y2 = [int(v) for v in box[:4]]
                x1, y1 = max(0, x1), max(0, y1)
                x2, y2 = min(scene.shape[1], x2), min(scene.shape[0], y2)
                if x2 - x1 < 8 or y2 - y1 < 8:
                    continue
                found.append((x1, y1, x2, y2, float(box[4])))
            found.sort(key=lambda item: item[4], reverse=True)
            kept = []
            def hit(a, b):
                iw = max(0, min(a[2], b[2]) - max(a[0], b[0]))
                ih = max(0, min(a[3], b[3]) - max(a[1], b[1]))
                return iw * ih / float(max(1, (a[2] - a[0]) * (a[3] - a[1])))
            for box in found:
                if any(hit(box, old) > 0.55 for old in kept):
                    continue
                kept.append(box)
            if len(kept) < len(plates):
                raise RuntimeError("few")
            # A bird or a cloud can outscore the fifth glyph. Four clicks
            # only need the five strongest boxes.
            kept.sort(key=lambda item: item[4], reverse=True)
            pool = kept[:8]
            heights = sorted((b[3] - b[1]) for b in pool[:4]) or [1]
            med_h = heights[len(heights) // 2]
            sized = [b for b in pool if (b[3] - b[1]) >= 0.75 * med_h and (b[2] - b[0]) >= 0.75 * med_h]
            kept = sized[:5] if len(sized) >= 4 else pool[:5]
            crops = [scene[b[1]:b[3], b[0]:b[2]] for b in kept]
            def hue_crop(crop):
                hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)
                sat = hsv[:, :, 1]
                hue = hsv[:, :, 0]
                strong = sat > 25
                if int(strong.sum()) < 20:
                    strong = sat > 8
                if int(strong.sum()) < 20:
                    return crop
                hist = np.bincount(hue[strong], minlength=180)
                peak = int(np.argmax(hist))
                dist = np.minimum(np.abs(hue.astype(np.int16) - peak), 180 - np.abs(hue.astype(np.int16) - peak))
                ink = (dist <= 14) & (sat > 8)
                if int(ink.sum()) < 20:
                    return crop
                ys, xs = np.where(ink)
                plate = np.full((int(ys.max() - ys.min() + 1), int(xs.max() - xs.min() + 1), 3), 255, np.uint8)
                plate[ys - ys.min(), xs - xs.min()] = 0
                return plate
            def solve(scores):
                n = len(plates)
                m = len(crops)
                best_cols = None
                best_sum = -1.0
                second = -1.0
                for cols in itertools.permutations(range(m), n):
                    total = sum(float(scores[i][cols[i]]) for i in range(n))
                    if total > best_sum:
                        second = best_sum
                        best_sum = total
                        best_cols = cols
                    elif total > second:
                        second = total
                gap = best_sum - second if second >= 0 else best_sum
                return best_cols, gap
            def as_bgr(img):
                if img.ndim == 3 and img.shape[2] == 4:
                    return cv2.cvtColor(img, cv2.COLOR_BGRA2BGR)
                return img
            def invert(img):
                img = as_bgr(img)
                return 255 - img
            def highlight(img):
                img = as_bgr(img)
                hsv = cv2.cvtColor(img, cv2.COLOR_BGR2HSV).astype(np.int16)
                hsv[:, :, 1] = np.clip(hsv[:, :, 1] * 2, 0, 255)
                hsv[:, :, 2] = np.clip(np.maximum(hsv[:, :, 2], 40) + 30, 0, 255)
                return cv2.cvtColor(hsv.astype(np.uint8), cv2.COLOR_HSV2BGR)
            def sat_ink(img):
                # Mountains and fog stay under this. The colored glyph does not.
                # Dark pixels are not ink: a low cutoff paints the hills black.
                img = as_bgr(img)
                hsv = cv2.cvtColor(img, cv2.COLOR_BGR2HSV)
                ink = hsv[:, :, 1] > 90
                out = np.full_like(img, 255)
                out[ink] = img[ink]
                return out
            def gray_body(img):
                bgr = as_bgr(img)
                if img.ndim == 3 and img.shape[2] == 4:
                    alpha = img[:, :, 3] > 38
                else:
                    alpha = np.ones(bgr.shape[:2], dtype=bool)
                sat = bgr.max(axis=2) - bgr.min(axis=2)
                body = alpha & (sat < 40)
                out = np.full(bgr.shape, 255, np.uint8)
                out[body] = (30, 30, 30)
                return out
            def repair_body(img):
                # The yellow stroke cuts through the gray glyph. Close only
                # that gap. Each plate is already one character, so a 3x3
                # close cannot glue two characters together.
                body = gray_body(img)
                ink = (cv2.cvtColor(body, cv2.COLOR_BGR2GRAY) < 128).astype(np.uint8)
                kernel = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (3, 3))
                closed = cv2.morphologyEx(ink, cv2.MORPH_CLOSE, kernel)
                out = np.full(body.shape, 255, np.uint8)
                out[closed > 0] = (30, 30, 30)
                return out
            def plate_margin(cols, table):
                worst = 1.0
                width = len(table[0])
                for i in range(len(cols)):
                    here = float(table[i][cols[i]])
                    rest = max(float(table[i][j]) for j in range(width) if j != cols[i])
                    worst = min(worst, here - rest)
                return worst
            # Same glyphs, four drawings. Keep the drawing that pulls each
            # character furthest from the lookalike next to it.
            def score_view(name, v_plates, v_crops):
                table = pre_net.reason_all_batch(v_plates, v_crops)
                pairs = find_overall_index_fast(table)
                if len(pairs) < len(plates):
                    return None
                cols = [col for _, col in pairs]
                chosen = [float(table[i][cols[i]]) for i in range(len(plates))]
                margin = plate_margin(cols, table)
                return (name, cols, min(chosen), margin)
            # A score already at 0.80 is the path that passed the postal
            # check. Do not replace it. The misses never reached that line
            # on one view; submit them only when highlight and invert circle
            # the same four boxes.
            scored = []
            for name, drawn in (
                ("highlight", ([highlight(p) for p in plates], [highlight(c) for c in crops])),
                ("invert", ([invert(p) for p in plates], [invert(c) for c in crops])),
            ):
                item = score_view(name, drawn[0], drawn[1])
                if item is not None:
                    scored.append(item)
            primary = [item for item in scored if item[2] >= 0.80 and item[3] >= 0.04]
            if primary:
                primary.sort(key=lambda item: (item[3], item[2]), reverse=True)
                how, best_cols, low, margin = primary[0]
            else:
                agreed = None
                if len(scored) == 2 and list(scored[0][1]) == list(scored[1][1]):
                    low = min(scored[0][2], scored[1][2])
                    margin = min(scored[0][3], scored[1][3])
                    if low >= 0.55 and margin >= 0.15:
                        agreed = ("agree", scored[0][1], low, margin)
                if agreed is not None:
                    how, best_cols, low, margin = agreed
                else:
                    healed = [repair_body(p) for p in plates]
                    clear = [sat_ink(c) for c in crops]
                    item = score_view("repair", healed, clear)
                    if item is None or item[2] < 0.80 or item[3] < 0.04:
                        raise RuntimeError("weak")
                    how, best_cols, low, margin = item
            try:
                note = "%s min=%.3f margin=%.3f" % (how, low, margin)
                open(os.path.join(os.path.dirname(parts[1]), "ems-seq-how.txt"), "w", encoding="utf-8").write(note)
            except Exception:
                pass
            sys.stdout.write(" ".join("%.1f %.1f %.1f %.1f" % (kept[j][0], kept[j][1], kept[j][2], kept[j][3]) for j in best_cols) + "\n")
        elif kind == "SIM":
            import numpy as np
            import cv2
            def plate(path):
                img = open_image(path)
                return cv2.resize(img, None, fx=3, fy=3, interpolation=cv2.INTER_NEAREST)
            left = _embed(plate(parts[1]))
            right = _embed(plate(parts[2]))
            if left is None or right is None:
                raise RuntimeError("embed")
            a = left[0].astype("float64")
            b = right[0].astype("float64")
            sys.stdout.write("%.5f\n" % float(a.dot(b) / (np.linalg.norm(a) * np.linalg.norm(b) + 1e-6)))
        elif kind == "READ":
            found = read_glyphs(open_image(parts[1]))
            for ch, x, y, score in found:
                sys.stdout.write("%s\t%.1f\t%.1f\t%.3f\n" % (ch, x, y, score))
            sys.stdout.write("END\n")
        else:
            raise RuntimeError("kind")
    except Exception:
        sys.stdout.write("ERR\n")
    sys.stdout.flush()
"#;

/// One character and its center, in bitmap pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub score: f64,
}

/// Warm glyph reader.
///
/// `model_root` holds `glyph_match.py` and `model/best_v3.onnx`.
pub struct GlyphReader {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
    ready: bool,
}

impl GlyphReader {
    /// Start the reader. Models load in the background until the first call.
    ///
    /// A Windows `python.exe` launched from WSL cannot read `/tmp`. The worker
    /// file is written under that user's Windows temp, and both arguments are
    /// passed as `C:/...` paths.
    pub fn start(python: &Path, model_root: &Path) -> Option<Self> {
        let windows = python
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".exe"));
        let script = if windows {
            Self::windows_temp(python)?.join("wisp-glyph-worker.py")
        } else {
            std::env::temp_dir().join("wisp-glyph-worker.py")
        };
        std::fs::write(&script, WORKER_PY).ok()?;
        let script_arg = if windows {
            Self::host_path(&script)
        } else {
            script.as_os_str().to_owned()
        };
        let root_arg = if windows {
            Self::host_path(model_root)
        } else {
            model_root.as_os_str().to_owned()
        };
        let mut child = Command::new(python)
            .arg(script_arg)
            .arg(root_arg)
            .env_remove("LD_LIBRARY_PATH")
            .env("PYTHONIOENCODING", "utf-8")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdout = child.stdout.take()?;
        let stdin = child.stdin.take()?;
        Some(Self {
            _child: child,
            stdin,
            stdout: BufReader::new(stdout),
            ready: false,
        })
    }

    /// Centers in prompt order. Coordinates are bitmap pixels of `image_path`.
    ///
    /// `hint` is the characters themselves, in the order they should be clicked.
    pub fn order(&mut self, image_path: &str, hint: &str) -> Option<Vec<(f64, f64)>> {
        let line = self.ask(&format!("ORDER\t{image_path}\t{hint}"))?;
        let mut points = Vec::new();
        let mut it = line.split_whitespace();
        while let (Some(xs), Some(ys)) = (it.next(), it.next()) {
            points.push((xs.parse().ok()?, ys.parse().ok()?));
        }
        if points.is_empty() {
            None
        } else {
            Some(points)
        }
    }

    /// Write the four strip glyphs, left to right, as `1.png` … `4.png`.
    ///
    /// The colored stroke is left out, so each file is one gray character.
    pub fn save_plates(&mut self, prompt: &str, folder: &str) -> bool {
        self.ask(&format!("PLATES\t{prompt}\t{folder}")).as_deref() == Some("OK")
    }

    /// Four prompt characters, left to right. `prompt` is the strip picture.
    pub fn chars(&mut self, prompt: &str) -> Option<String> {
        let line = self.ask(&format!("STRIP\t{prompt}"))?;
        let text: String = line
            .chars()
            .filter(|c| ('\u{4e00}'..='\u{9fff}').contains(c))
            .collect();
        if text.chars().count() == 4 {
            Some(text)
        } else {
            None
        }
    }

    /// Boxes in the order drawn on `prompt`. Each item is left, top, right, bottom
    /// in pixels of `scene`.
    ///
    /// `prompt` is the strip that shows which characters to click, left to right.
    /// `scene` is the picture those characters sit in. Extra characters on the
    /// scene are left unclicked.
    pub fn sequence(&mut self, scene: &str, prompt: &str) -> Option<Vec<(f64, f64, f64, f64)>> {
        let line = self.ask(&format!("SEQUENCE\t{scene}\t{prompt}"))?;
        let mut nums = Vec::new();
        for part in line.split_whitespace() {
            nums.push(part.parse::<f64>().ok()?);
        }
        if nums.is_empty() || nums.len() % 4 != 0 {
            return None;
        }
        let mut boxes = Vec::new();
        for chunk in nums.chunks(4) {
            boxes.push((chunk[0], chunk[1], chunk[2], chunk[3]));
        }
        Some(boxes)
    }

    /// Cosine similarity of the two glyph pictures. Each picture is one character.
    pub fn sim(&mut self, left: &str, right: &str) -> Option<f64> {
        let line = self.ask(&format!("SIM\t{left}\t{right}"))?;
        line.parse().ok()
    }

    /// Characters in the picture, left to right, then top to bottom. No prompt.
    pub fn read(&mut self, image_path: &str) -> Option<Vec<Glyph>> {
        self.ensure()?;
        writeln!(self.stdin, "READ\t{image_path}").ok()?;
        self.stdin.flush().ok()?;
        let mut found = Vec::new();
        loop {
            let mut line = String::new();
            self.stdout.read_line(&mut line).ok()?;
            let line = line.trim();
            if line.is_empty() || line == "END" {
                break;
            }
            if line == "ERR" {
                return None;
            }
            let mut parts = line.split('\t');
            let text = parts.next()?.to_string();
            let x = parts.next()?.parse().ok()?;
            let y = parts.next()?.parse().ok()?;
            let score = parts.next()?.parse().ok()?;
            found.push(Glyph { text, x, y, score });
        }
        Some(found)
    }

    fn windows_temp(python: &Path) -> Option<PathBuf> {
        let text = python.to_string_lossy().replace('\\', "/");
        let rest = text.strip_prefix("/mnt/c/Users/")?;
        let name = rest.split('/').next().filter(|name| !name.is_empty())?;
        let dir = PathBuf::from(format!("/mnt/c/Users/{name}/AppData/Local/Temp"));
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir)
    }

    fn host_path(path: &Path) -> std::ffi::OsString {
        let text = path.to_string_lossy().replace('\\', "/");
        if let Some(rest) = text.strip_prefix("/mnt/") {
            let mut chars = rest.chars();
            if let Some(drive) = chars.next() {
                if chars.next() == Some('/') {
                    let tail: String = chars.collect();
                    return std::ffi::OsString::from(format!(
                        "{}:/{tail}",
                        drive.to_ascii_uppercase()
                    ));
                }
            }
        }
        path.as_os_str().to_owned()
    }

    fn ask(&mut self, message: &str) -> Option<String> {
        self.ensure()?;
        writeln!(self.stdin, "{message}").ok()?;
        self.stdin.flush().ok()?;
        let mut line = String::new();
        self.stdout.read_line(&mut line).ok()?;
        let line = line.trim();
        if line.is_empty() || line == "ERR" {
            None
        } else {
            Some(line.to_string())
        }
    }

    fn ensure(&mut self) -> Option<()> {
        if self.ready {
            return Some(());
        }
        let mut line = String::new();
        self.stdout.read_line(&mut line).ok()?;
        if line.starts_with("READY") {
            self.ready = true;
            Some(())
        } else {
            None
        }
    }
}
