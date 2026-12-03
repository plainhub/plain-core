// Serial queue ownership adapted from dispatch2 0.3.1 (SOURCE.json).
use std::ffi::{CStr, c_char, c_void};
use std::ptr::{self, NonNull};

#[link(name = "System")]
unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attributes: *const c_void) -> *mut c_void;
    fn dispatch_retain(object: *mut c_void);
    fn dispatch_release(object: *mut c_void);
}

pub(crate) struct SerialQueue(NonNull<c_void>);

// Dispatch queues can be retained, used and released on different threads.
unsafe impl Send for SerialQueue {}

impl SerialQueue {
    pub(crate) fn new(label: &CStr) -> Option<Self> {
        NonNull::new(unsafe { dispatch_queue_create(label.as_ptr(), ptr::null()) }).map(Self)
    }

    pub(crate) fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    #[cfg(feature = "apple-video")]
    pub(crate) fn as_object(&self) -> &objc2::runtime::AnyObject {
        // A dispatch queue is an Objective-C object borrowed for the lifetime of this owner.
        unsafe { self.0.cast().as_ref() }
    }
}

impl Clone for SerialQueue {
    fn clone(&self) -> Self {
        unsafe { dispatch_retain(self.as_ptr()) };
        Self(self.0)
    }
}

impl Drop for SerialQueue {
    fn drop(&mut self) {
        unsafe { dispatch_release(self.as_ptr()) };
    }
}
