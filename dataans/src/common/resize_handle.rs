use leptos::ev::PointerEvent;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use web_sys::HtmlElement;

/// The resizing in progress.
#[derive(Clone, Copy)]
struct Drag {
    /// Horizontal position of the pointer when the resizing started.
    start_x: i32,
    /// Width of the resized element when the resizing started.
    start_width: i32,
}

/// Position of the resized element relative to the [ResizeHandle].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ResizedElement {
    /// The element right before the handle (on the left side of it).
    #[default]
    Previous,
    /// The element right after the handle (on the right side of it).
    Next,
}

/// Draggable vertical line that resizes the adjacent element.
///
/// The handle does not change the element: the parent applies the width passed to `on_resize`.
#[component]
pub fn ResizeHandle(
    /// The element to resize.
    #[prop(optional)]
    resized_element: ResizedElement,
    /// Called on every pointer move with the new width of the element in CSS pixels.
    #[prop(into)]
    on_resize: Callback<u32>,
    /// Called when the user releases the handle.
    #[prop(into)]
    on_resize_end: Callback<()>,
) -> impl IntoView {
    let drag = RwSignal::new(None::<Drag>);

    let start = move |ev: PointerEvent| {
        if ev.button() != 0 {
            return;
        }
        let Some(handle) = ev
            .current_target()
            .and_then(|target| target.dyn_into::<HtmlElement>().ok())
        else {
            return;
        };
        let element = match resized_element {
            ResizedElement::Previous => handle.previous_element_sibling(),
            ResizedElement::Next => handle.next_element_sibling(),
        };
        let Some(element) = element.and_then(|element| element.dyn_into::<HtmlElement>().ok()) else {
            return;
        };

        // The captured pointer sends all events to the handle, even when it is outside the handle or the window.
        if let Err(error) = handle.set_pointer_capture(ev.pointer_id()) {
            warn!(?error, "Failed to capture the pointer");
            return;
        }
        drag.set(Some(Drag {
            start_x: ev.client_x(),
            start_width: element.offset_width(),
        }));
    };

    let resize = move |ev: PointerEvent| {
        if let Some(Drag { start_x, start_width }) = drag.get_untracked() {
            let offset = ev.client_x() - start_x;
            let width = match resized_element {
                ResizedElement::Previous => start_width + offset,
                ResizedElement::Next => start_width - offset,
            };
            on_resize.run(u32::try_from(width).unwrap_or(0));
        }
    };

    // The browser releases the pointer capture on pointer up and cancel, so this event covers both.
    let end = move |_| {
        drag.set(None);
        on_resize_end.run(());
    };

    view! {
        <div
            class="resize-handle"
            class:resize-handle-next=resized_element == ResizedElement::Next
            class:resize-handle-active=move || drag.get().is_some()
            // Otherwise, WebKit selects the text around the handle, and the next resizing drags the selected text.
            on:mousedown=|ev| ev.prevent_default()
            on:pointerdown=start
            on:pointermove=resize
            on:lostpointercapture=end
        />
    }
}
