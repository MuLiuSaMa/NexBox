use std::cell::Cell;

use rune::{el, El};

thread_local! {
    static VIEWPORT_SIZE: Cell<(f32, f32)> = const { Cell::new((1230.0, 771.0)) };
}

pub fn set_viewport_size(width: f32, height: f32) {
    if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
        if crate::glass::perf_c() {
            VIEWPORT_SIZE.with(|size| {
                if size.get() != (width, height) {
                    size.set((width, height));
                }
            });
        } else {
            VIEWPORT_SIZE.with(|size| size.set((width, height)));
        }
    }
}

pub fn viewport_size() -> (f32, f32) {
    VIEWPORT_SIZE.with(Cell::get)
}

pub fn popover_backdrop() -> El {
    let (width, height) = viewport_size();
    el().size(width, height)
}
