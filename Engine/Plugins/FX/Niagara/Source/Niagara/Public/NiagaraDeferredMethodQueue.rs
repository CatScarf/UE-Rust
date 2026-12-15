/// Queue of methods deferred until execution is safe.
#[derive(Default)]
pub struct FNiagaraDeferredMethodQueue {
    queue: Vec<Box<dyn FnMut()>>,
}

impl FNiagaraDeferredMethodQueue {
    /// Create an empty deferred method queue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a method to the queue.
    pub fn enqueue<F: FnMut() + 'static>(&mut self, method: F) {
        self.queue.push(Box::new(method));
    }

    /// Execute every queued method in order and clear the queue.
    pub fn execute_and_clear(&mut self) {
        for method in &mut self.queue {
            method();
        }
        self.queue.clear();
    }

    /// Return the number of queued methods.
    pub fn num(&self) -> usize {
        self.queue.len()
    }

    /// Return whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}
