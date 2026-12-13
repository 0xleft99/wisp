//! Semantic picture matching with SigLIP 2 (`google/siglip2-base-patch16-224`).
//!
//! [`find_patch`] still matches a crop by pixels. [`Siglip`] matches by meaning:
//! a caption against pictures, or one picture against others. One process stays
//! up so the weights load once.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

const CKPT: &str = "google/siglip2-base-patch16-224";

const WORKER_PY: &str = r#"import os, sys
sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8")
os.environ.setdefault("HF_HUB_DISABLE_TELEMETRY", "1")
os.environ.setdefault("TOKENIZERS_PARALLELISM", "false")

def reply(text):
    sys.stdout.write(text + "\n")
    sys.stdout.flush()

try:
    import torch
    from PIL import Image
    from transformers import AutoModel, AutoProcessor
    ckpt = "google/siglip2-base-patch16-224"
    device = "cuda" if torch.cuda.is_available() else "cpu"
    dtype = torch.float16 if device == "cuda" else torch.float32
    processor = AutoProcessor.from_pretrained(ckpt)
    model = AutoModel.from_pretrained(ckpt, dtype=dtype).to(device).eval()
    torch.set_grad_enabled(False)
except Exception as exc:
    reply("FAIL\t" + str(exc).replace("\n", " ")[:400])
    sys.exit(1)

cache = {}

def tensors(batch):
    out = {}
    for key, value in batch.items():
        if torch.is_tensor(value):
            out[key] = value.to(device)
        else:
            out[key] = value
    return out

def pooled(out):
    emb = getattr(out, "pooler_output", None)
    if emb is None and isinstance(out, (tuple, list)):
        for item in out:
            if torch.is_tensor(item) and item.ndim == 2:
                emb = item
                break
    if emb is None:
        raise RuntimeError("no embedding")
    emb = emb.float()
    return emb / emb.norm(dim=-1, keepdim=True).clamp_min(1e-6)

def embed_images(paths):
    missing = [p for p in paths if p not in cache]
    for i in range(0, len(missing), 16):
        chunk = missing[i:i + 16]
        images = [Image.open(p).convert("RGB") for p in chunk]
        inputs = tensors(processor(images=images, return_tensors="pt"))
        emb = pooled(model.get_image_features(**inputs))
        for path, row in zip(chunk, emb):
            cache[path] = row.detach()
    return torch.stack([cache[p] for p in paths])

def as_list(value):
    if isinstance(value, float):
        return [value]
    return value

sys.stderr.write("SIGLIP device=%s ckpt=%s\n" % (device, ckpt))
sys.stderr.flush()
reply("READY")

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    parts = line.split("\t")
    try:
        kind = parts[0]
        if kind == "TEXT":
            prompt = parts[1].strip()
            paths = [p for p in parts[2:] if p]
            if not prompt or not paths:
                raise RuntimeError("empty")
            images = embed_images(paths)
            text_in = tensors(processor(
                text=[prompt], padding="max_length", truncation=True, return_tensors="pt"
            ))
            text = pooled(model.get_text_features(**text_in))
            sims = (images @ text.T).squeeze(-1)
            sims = as_list(sims.detach().cpu().tolist())
            reply("OK\t" + " ".join("%.5f" % float(p) for p in sims))
        elif kind == "IMG":
            query = parts[1]
            paths = [p for p in parts[2:] if p]
            if not query or not paths:
                raise RuntimeError("empty")
            images = embed_images([query] + paths)
            sims = (images[1:] @ images[0:1].T).squeeze(-1)
            sims = as_list(sims.detach().cpu().tolist())
            reply("OK\t" + " ".join("%.5f" % float(p) for p in sims))
        else:
            raise RuntimeError("kind")
    except Exception as exc:
        reply("ERR\t" + str(exc).replace("\n", " ")[:300])
"#;

/// Warm SigLIP 2 matcher.
///
/// `python` is the interpreter that has the model runtime. Weights download
/// into the Hugging Face cache on the first call.
pub struct Siglip {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
    ready: bool,
    /// Windows `python.exe` started from WSL. Picture paths are rewritten to `C:/...`.
    windows_host: bool,
}

impl Siglip {
    /// Start the matcher. The weights load in the background until the first score.
    pub fn start(python: &Path) -> Result<Self, String> {
        let windows_host = windows_python(python);
        let script_arg = write_worker(python, windows_host)?;
        let mut child = Command::new(python)
            .arg(script_arg)
            .env_remove("LD_LIBRARY_PATH")
            .env("PYTHONIOENCODING", "utf-8")
            .env("HF_HUB_DISABLE_TELEMETRY", "1")
            .env("TOKENIZERS_PARALLELISM", "false")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|err| format!("无法启动 {}: {err}", python.display()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "模型进程没有输出".to_string())?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "模型进程没有输入".to_string())?;
        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            ready: false,
            windows_host,
        })
    }

    /// Cosine similarity of each picture to `text`. Same order as `images`.
    pub fn score_text(&mut self, text: &str, images: &[PathBuf]) -> Result<Vec<f64>, String> {
        if images.is_empty() {
            return Err("没有图片".into());
        }
        let text = one_line(text);
        if text.is_empty() {
            return Err("没有文字".into());
        }
        let line = self.ask(&format!("TEXT\t{text}\t{}", self.join_paths(images)?))?;
        parse_scores(&line, images.len())
    }

    /// Cosine similarity of each picture to `query`. Same order as `images`.
    pub fn score_image(&mut self, query: &Path, images: &[PathBuf]) -> Result<Vec<f64>, String> {
        if images.is_empty() {
            return Err("没有图片".into());
        }
        let query = self.host_text(query)?;
        let line = self.ask(&format!("IMG\t{query}\t{}", self.join_paths(images)?))?;
        parse_scores(&line, images.len())
    }

    fn join_paths(&self, images: &[PathBuf]) -> Result<String, String> {
        let mut parts = Vec::with_capacity(images.len());
        for image in images {
            parts.push(self.host_text(image)?);
        }
        Ok(parts.join("\t"))
    }

    fn host_text(&self, path: &Path) -> Result<String, String> {
        let text = path_text(path)?;
        if !self.windows_host {
            return Ok(text);
        }
        Ok(host_path(Path::new(&text))
            .to_string_lossy()
            .replace('\\', "/"))
    }

    fn ask(&mut self, message: &str) -> Result<String, String> {
        self.ensure()?;
        writeln!(self.stdin, "{message}").map_err(|err| err.to_string())?;
        self.stdin.flush().map_err(|err| err.to_string())?;
        let mut line = String::new();
        self.stdout
            .read_line(&mut line)
            .map_err(|err| err.to_string())?;
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("OK\t") {
            return Ok(rest.to_string());
        }
        if let Some(rest) = line.strip_prefix("ERR\t") {
            return Err(rest.to_string());
        }
        if line.is_empty() {
            return Err("模型进程退出了".into());
        }
        Err(line.to_string())
    }

    fn ensure(&mut self) -> Result<(), String> {
        if self.ready {
            return Ok(());
        }
        let mut line = String::new();
        self.stdout
            .read_line(&mut line)
            .map_err(|err| err.to_string())?;
        let line = line.trim();
        if line == "READY" {
            self.ready = true;
            return Ok(());
        }
        if let Some(rest) = line.strip_prefix("FAIL\t") {
            return Err(format!("{CKPT} 没有加载: {rest}"));
        }
        if line.is_empty() {
            return Err(format!("{CKPT} 没有启动"));
        }
        Err(line.to_string())
    }
}

impl Drop for Siglip {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn windows_python(python: &Path) -> bool {
    let name = python
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let text = python.to_string_lossy().replace('\\', "/");
    name.ends_with(".exe") && text.starts_with("/mnt/")
}

fn write_worker(python: &Path, windows_host: bool) -> Result<std::ffi::OsString, String> {
    let script = if windows_host {
        windows_temp(python)
            .ok_or_else(|| "临时目录不可用".to_string())?
            .join("wisp-siglip-worker.py")
    } else {
        std::env::temp_dir().join("wisp-siglip-worker.py")
    };
    std::fs::write(&script, WORKER_PY).map_err(|err| err.to_string())?;
    if windows_host {
        Ok(host_path(&script))
    } else {
        Ok(script.as_os_str().to_owned())
    }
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
                return std::ffi::OsString::from(format!("{}:/{tail}", drive.to_ascii_uppercase()));
            }
        }
    }
    path.as_os_str().to_owned()
}

fn one_line(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn path_text(path: &Path) -> Result<String, String> {
    let text = path.to_string_lossy().replace(['\t', '\r', '\n'], " ");
    if text.is_empty() {
        return Err("图片路径是空的".into());
    }
    Ok(text)
}

fn parse_scores(line: &str, n: usize) -> Result<Vec<f64>, String> {
    let scores = line
        .split_whitespace()
        .map(|item| {
            item.parse::<f64>()
                .map_err(|_| format!("分数读不了: {item}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if scores.len() != n {
        return Err(format!("分数数量 {} 对不上 {n}", scores.len()));
    }
    Ok(scores)
}
