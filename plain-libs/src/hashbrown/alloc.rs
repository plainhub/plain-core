use core::ptr::NonNull;
use std::alloc::{Layout, alloc, dealloc};
pub unsafe trait Allocator {
    fn allocate(&self, layout: Layout) -> Result<NonNull<u8>, ()>;
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout);
}
#[derive(Copy, Clone, Default)]
pub struct Global;
unsafe impl Allocator for Global {
    #[inline]
    fn allocate(&self, layout: Layout) -> Result<NonNull<u8>, ()> {
        NonNull::new(unsafe { alloc(layout) }).ok_or(())
    }
    #[inline]
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        unsafe {
            dealloc(ptr.as_ptr(), layout);
        }
    }
}
