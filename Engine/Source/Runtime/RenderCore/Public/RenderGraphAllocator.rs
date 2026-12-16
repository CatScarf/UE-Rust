use bumpalo::Bump;
use std::{marker::PhantomData, rc::Rc};

macro_rules! token {
    ($name:ident) => {
        #[derive(Debug)]
        pub struct $name<'thread>(PhantomData<(&'thread mut &'thread (), Rc<()>)>);
        impl $name<'_> {
            /// Issue a local capability for the duration of a thread entry point.
            pub fn scope<T>(run: impl for<'thread> FnOnce(&$name<'thread>) -> T) -> T {
                run(&$name(PhantomData))
            }
        }
    };
}

token!(GameThreadToken);
token!(RenderThreadToken);
token!(RhiThreadToken);

/// A frame snapshot transfers ownership without borrowing the submitting thread.
pub struct FRenderFrameSnapshot<T: Send + 'static>(T);
impl<T: Send + 'static> FRenderFrameSnapshot<T> {
    /// Freeze a packet at the game thread boundary.
    pub fn capture(_owner: &GameThreadToken<'_>, packet: T) -> Self {
        Self(packet)
    }
    /// Expose the packet read-only while building the frame.
    pub fn read(&self, _owner: &RenderThreadToken<'_>) -> &T {
        &self.0
    }
}

#[derive(Default)]
pub struct FRDGAllocator {
    storage: Bump,
}

#[derive(Clone, Copy)]
pub struct FFrameArena<'frame> {
    storage: &'frame Bump,
    brand: PhantomData<fn(&'frame ()) -> &'frame ()>,
}

impl FRDGAllocator {
    /// Recycle previous chunks only after all references to their frame have expired.
    pub fn frame<T>(&mut self, run: impl for<'frame> FnOnce(FFrameArena<'frame>) -> T) -> T {
        self.storage.reset();
        run(FFrameArena {
            storage: &self.storage,
            brand: PhantomData,
        })
    }

    /// Report reserved backing storage for renderer memory statistics.
    pub fn allocated_bytes(&self) -> usize {
        self.storage.allocated_bytes()
    }
}

impl<'frame> FFrameArena<'frame> {
    /// Copy a compact command array without extending its lifetime to another frame.
    pub fn copy<T: Copy>(&self, items: &[T]) -> &'frame [T] {
        self.storage.alloc_slice_copy(items)
    }
    /// Build a dense scratch table with automatic frame retirement.
    pub fn fill<T: Copy>(&self, count: usize, initial: T) -> &'frame mut [T] {
        self.storage.alloc_slice_fill_copy(count, initial)
    }
    /// Allocate UTF-8 debug text only for dynamically named passes.
    pub fn name(&self, name: &str) -> &'frame str {
        self.storage.alloc_str(name)
    }
}
