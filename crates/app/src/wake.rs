//! How a background thread tells the interface that something changed. The egui bar repaints;
//! the Slint preview (crates/slint-ui) refreshes its properties. Neither thread module needs to
//! know which interface it is serving.
pub trait Wake: Clone + Send + 'static {
    fn wake(&self);
}
