//! Page scripts that stay JavaScript.
//!
//! Write a normal `.js` file that defines `function main(arg)`. The editor
//! completes that file. [`js!`] turns the path into a [`Script`], and
//! [`crate::Browser::eval_script`] runs `main` in the page.
//!
//! By default the file is embedded in the binary. Enable the `external-js`
//! feature to read it from disk instead, so a rebuild is not required after
//! an edit. Lookup order: `$WISP_JS_DIR`, the source tree next to the Rust
//! file, the executable's directory, then the current directory.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use crate::{Error, ErrorKind, Result};

/// A JavaScript file selected at compile time.
#[derive(Clone, Debug)]
pub struct Script {
    label: &'static str,
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Kind {
    Embedded(&'static str),
    External {
        relative: &'static str,
        manifest_dir: &'static str,
        caller_file: &'static str,
    },
}

impl Script {
    pub fn embedded(label: &'static str, source: &'static str) -> Self {
        Self {
            label,
            kind: Kind::Embedded(source),
        }
    }

    pub fn external(
        relative: &'static str,
        manifest_dir: &'static str,
        caller_file: &'static str,
    ) -> Self {
        Self {
            label: relative,
            kind: Kind::External {
                relative,
                manifest_dir,
                caller_file,
            },
        }
    }

    pub fn label(&self) -> &str {
        self.label
    }

    /// File text. Embedded scripts do not touch the disk.
    pub fn source(&self) -> Result<Cow<'static, str>> {
        match self.kind {
            Kind::Embedded(text) => Ok(Cow::Borrowed(text)),
            Kind::External {
                relative,
                manifest_dir,
                caller_file,
            } => {
                let paths = candidates(relative, manifest_dir, caller_file);
                for path in &paths {
                    if let Ok(text) = std::fs::read_to_string(path) {
                        return Ok(Cow::Owned(text));
                    }
                }
                Err(Error {
                    kind: ErrorKind::NotFound,
                    message: format!(
                        "script {relative} not found; looked in {}",
                        paths
                            .iter()
                            .map(|path| path.display().to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                })
            }
        }
    }

    /// Program passed to the page. `arg` is the value `main` receives.
    pub fn program(&self, arg: &impl serde::Serialize) -> Result<String> {
        let source = self.source()?;
        let arg = serde_json::to_string(arg).map_err(|err| Error {
            kind: ErrorKind::Invalid,
            message: format!("script arg: {err}"),
        })?;
        Ok(format!(
            "var __wispArg={arg};\n{source}\nreturn typeof main===\"function\"?main(__wispArg):\"script has no main\";"
        ))
    }
}

fn candidates(relative: &str, manifest_dir: &str, caller_file: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let name = Path::new(relative)
        .file_name()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(relative));
    if let Some(root) = std::env::var_os("WISP_JS_DIR") {
        let root = PathBuf::from(root);
        out.push(root.join(relative));
        out.push(root.join(&name));
    }
    out.push(beside_source(manifest_dir, caller_file, relative));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join(relative));
            out.push(dir.join(&name));
        }
    }
    out.push(PathBuf::from(relative));
    out.push(std::env::current_dir().unwrap_or_default().join(relative));
    out
}

fn beside_source(manifest_dir: &str, caller_file: &str, relative: &str) -> PathBuf {
    let caller = Path::new(caller_file);
    let dir = if caller.is_absolute() {
        caller
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(manifest_dir))
    } else {
        Path::new(manifest_dir)
            .join(caller)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(manifest_dir))
    };
    dir.join(relative)
}

/// Load `path` for [`crate::Browser::eval_script`].
///
/// `path` is relative to the Rust file that invokes the macro. The file defines
/// `function main(arg)`.
///
/// The default build embeds the file. `--features external-js` reads it at
/// runtime. Enable that feature on the package you compile: this crate's
/// examples live in the `wisp` package, so one flag is enough.
#[macro_export]
macro_rules! js {
    ($path:literal) => {{
        #[cfg(not(feature = "external-js"))]
        let script = $crate::Script::embedded($path, include_str!($path));
        #[cfg(feature = "external-js")]
        let script = $crate::Script::external($path, env!("CARGO_MANIFEST_DIR"), file!());
        script
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_calls_main_with_the_argument() {
        let script = Script::embedded("echo.js", "function main(arg) {\n  return arg;\n}\n");
        let program = script.program(&serde_json::json!({"x": 3})).unwrap();
        assert!(program.contains("function main(arg)"));
        assert!(program.contains("return typeof main===\"function\"?main(__wispArg)"));
        assert!(program.contains("\"x\":3"));
        assert_eq!(script.label(), "echo.js");
    }

    #[test]
    fn external_script_reads_the_file_beside_the_caller() {
        let script = Script::external("echo.js", env!("CARGO_MANIFEST_DIR"), "tests/js/holder.rs");
        let text = script.source().unwrap();
        assert!(text.contains("function main"));
        let missing = Script::external(
            "missing.js",
            env!("CARGO_MANIFEST_DIR"),
            "tests/js/holder.rs",
        );
        let err = missing.source().unwrap_err();
        assert_eq!(err.kind, ErrorKind::NotFound);
        assert!(err.message.contains("missing.js"));
    }

    #[test]
    fn macro_loads_the_fixture() {
        let script = crate::js!("../tests/js/echo.js");
        let text = script.source().unwrap();
        assert!(text.contains("function main"));
        assert_eq!(script.label(), "../tests/js/echo.js");
    }
}
