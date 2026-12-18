use leptos::prelude::request_animation_frame;
use leptos::tachys::dom::document;
use wasm_bindgen::JsCast;

/// Focuses the element with the given id.
///
/// The focusing is deferred to the next animation frame.
/// Leptos applies DOM updates asynchronously, so the element may not be rendered or visible yet when this function is called.
pub fn focus_element(id: impl AsRef<str>) {
    let id = id.as_ref().to_owned();
    request_animation_frame(move || {
        let Some(element) = document().get_element_by_id(&id) else {
            warn!(id, "Element not found");
            return;
        };
        let element = element
            .dyn_into::<web_sys::HtmlElement>()
            .expect("Expected HtmlElement");
        if let Err(err) = element.focus() {
            warn!(error = ?err, id, "Can not focus element");
        }
    });
}
