use crate::{AsyncPage, Command, Mode, decode, json};
use std::marker::PhantomData;

pub struct Wait<M> {
    page: AsyncPage,
    ms: u32,
    mode: PhantomData<M>,
}

impl<M: Mode> Wait<M> {
    pub(crate) fn new(page: AsyncPage) -> Self {
        Self {
            page,
            ms: 0,
            mode: PhantomData,
        }
    }
    pub fn timeout_ms(mut self, ms: u32) -> Self {
        self.ms = ms;
        self
    }
    pub fn timeout_secs(self, seconds: u32) -> Self {
        self.timeout_ms(seconds.saturating_mul(1000))
    }
    pub fn script(self, expression: &str) -> M::Output<()> {
        M::finish(
            self.page
                .request(Command::Wait(expression.into()), self.ms)
                .map(decode),
        )
    }
    fn dom(self, expr: &str) -> M::Output<()> {
        M::finish(self.page.wait_dom(expr, self.ms))
    }
    pub fn title(self, needle: &str) -> M::Output<()> {
        M::finish(self.page.wait_title(needle, self.ms))
    }
    pub fn url(self, needle: &str) -> M::Output<()> {
        M::finish(self.page.wait_url(needle, self.ms))
    }
    pub fn text(self, needle: &str) -> M::Output<()> {
        self.dom(&format!(
            "document.body?.innerText.includes({})",
            json!(needle)
        ))
    }
    pub fn selector(self, selector: &str) -> M::Output<()> {
        M::finish(self.page.wait_selector(selector, self.ms))
    }
    pub fn gone(self, selector: &str) -> M::Output<()> {
        self.dom(&format!("!document.querySelector({})", json!(selector)))
    }
    pub fn visible(self, selector: &str) -> M::Output<()> {
        M::finish(self.page.find(selector).wait(self.ms))
    }
    pub fn hidden(self, selector: &str) -> M::Output<()> {
        let expr = self
            .page
            .find(selector)
            .state_script(crate::locator::VISIBLE);
        self.dom(&format!("!({expr})"))
    }
    pub fn enabled(self, selector: &str) -> M::Output<()> {
        let expr = self
            .page
            .find(selector)
            .state_script(crate::locator::ENABLED);
        self.dom(&expr)
    }
    pub fn count(self, selector: &str, n: usize) -> M::Output<()> {
        self.dom(&format!(
            "document.querySelectorAll({}).length==={n}",
            json!(selector)
        ))
    }
    pub fn min_count(self, selector: &str, n: usize) -> M::Output<()> {
        self.dom(&format!(
            "document.querySelectorAll({}).length>={n}",
            json!(selector)
        ))
    }
}
