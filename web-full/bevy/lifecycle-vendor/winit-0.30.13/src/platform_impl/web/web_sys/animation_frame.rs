//! Dịch Trận retained renderer web demand scheduling. Original Winit
//! authors and license remain in the vendored package. Only this web
//! redraw driver changes; a browser task is not a display refresh count.
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use web_sys::{MessageChannel, MessageEvent, MessagePort};

pub struct AnimationFrameHandler {
    receiver: MessagePort,
    sender: MessagePort,
    closure: Closure<dyn FnMut(MessageEvent)>,
    handle: Rc<Cell<Option<u32>>>,
    serial: Cell<u32>,
}
impl AnimationFrameHandler {
    pub fn new(_window: web_sys::Window) -> Self {
        let channel = MessageChannel::new().expect("Failed to create demand redraw channel");
        let receiver = channel.port1();
        let sender = channel.port2();
        let handle = Rc::new(Cell::new(None));
        let closure = Self::callback(handle.clone(), || {});
        receiver.set_onmessage(Some(closure.as_ref().unchecked_ref()));
        Self {
            receiver,
            sender,
            closure,
            handle,
            serial: Cell::new(0),
        }
    }
    fn callback<F: FnMut() + 'static>(
        handle: Rc<Cell<Option<u32>>>,
        mut f: F,
    ) -> Closure<dyn FnMut(MessageEvent)> {
        Closure::new(move |event: MessageEvent| {
            let Some(id) = event.data().as_f64().map(|n| n as u32) else {
                return;
            };
            if handle.get() != Some(id) {
                return;
            }
            handle.set(None);
            f();
        })
    }
    pub fn on_animation_frame<F: FnMut() + 'static>(&mut self, f: F) {
        let closure = Self::callback(self.handle.clone(), f);
        self.receiver
            .set_onmessage(Some(closure.as_ref().unchecked_ref()));
        self.closure = closure;
    }
    pub fn request(&self) {
        // Coalesce until actual callback; never cancel/restart a queued wake.
        if self.handle.get().is_some() {
            return;
        }
        let id = self.serial.get().wrapping_add(1).max(1);
        self.serial.set(id);
        self.handle.set(Some(id));
        if self.sender.post_message(&JsValue::from(id)).is_err() {
            self.handle.set(None);
            panic!("Failed to enqueue demand redraw");
        }
    }
    pub fn cancel(&mut self) {
        // The old task may still arrive but cannot invoke the callback.
        self.handle.set(None);
    }
}
impl Drop for AnimationFrameHandler {
    fn drop(&mut self) {
        self.cancel();
        self.receiver.set_onmessage(None);
        self.receiver.close();
        self.sender.close();
    }
}
