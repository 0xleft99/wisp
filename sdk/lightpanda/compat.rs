//! Transitional import path. All operations use the current Servo SDK.
pub use wisp_current::*;

#[cfg(test)]
mod tests {
    #[test]
    fn legacy_path_starts_servo() -> super::Result<()> {
        let page = super::Browser::launch()?;
        assert_eq!(page.url()?, "about:blank");
        assert_eq!(page.eval("Promise.resolve('ready')")?, "ready");
        assert!(page.capabilities().layout);
        Ok(())
    }
}
