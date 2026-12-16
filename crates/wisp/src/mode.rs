//! Both calling conventions terminate the same task, including error paths.
use crate::{Result, Task};

#[doc(hidden)]
pub trait Mode: Clone + Send + Sync + 'static {
    type Output<T: 'static>;
    fn finish<T: 'static>(task: Task<T>) -> Self::Output<T>;
}

#[derive(Clone)]
pub struct Blocking;
#[derive(Clone)]
pub struct Deferred;

impl Mode for Blocking {
    type Output<T: 'static> = Result<T>;
    fn finish<T: 'static>(task: Task<T>) -> Result<T> {
        task.block()
    }
}
impl Mode for Deferred {
    type Output<T: 'static> = Task<T>;
    fn finish<T: 'static>(task: Task<T>) -> Task<T> {
        task
    }
}
