use std::sync::LazyLock;

use leptos::callback::Callback;
use leptos::ev::keydown;
use leptos::html;
use leptos::prelude::*;
use leptos_use_event_listener::use_event_listener;

/// Words for the confirmation phrase, one word per line.
///
/// It is the [Mnemonicode] word list (1633 easy-to-pronounce words) taken from the [phraze] repository.
/// The Mnemonicode word list is copyrighted by Oren Tirosh under the MIT License.
///
/// [Mnemonicode]: https://github.com/singpolyma/mnemonicode
/// [phraze]: https://github.com/sts10/phraze/blob/main/word-lists/mnemonicode.txt
static PHRASE_WORDS: LazyLock<Vec<&'static str>> = LazyLock::new(|| include_str!("mnemonicode.txt").lines().collect());

/// Number of words in the confirmation phrase.
const PHRASE_WORDS_COUNT: usize = 5;

/// Confirmation modal for actions that cannot be undone.
///
/// The user must type a random phrase to confirm the action.
/// It makes accidental confirmation impossible.
#[component]
pub fn PhraseConfirm(
    message: String,
    #[prop(into)] on_confirm: Callback<(), ()>,
    #[prop(into)] on_cancel: Callback<(), ()>,
) -> impl IntoView {
    let phrase = random_phrase();
    let (typed_phrase, set_typed_phrase) = signal(String::new());

    let is_confirmed = {
        let phrase = phrase.clone();
        Signal::derive(move || typed_phrase.with(|typed_phrase| *typed_phrase == phrase))
    };

    let confirm = move || {
        if is_confirmed.get_untracked() {
            on_confirm.run(());
        }
    };

    let ref_input = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        ref_input.on_load(|input| {
            if let Err(err) = input.focus() {
                warn!(error = ?err, "Can not focus the confirmation phrase input");
            }
        });
    });

    let confirm_window_element = NodeRef::new();
    let _ = use_event_listener(confirm_window_element, keydown, move |ev| match ev.key().as_str() {
        "Escape" => {
            ev.prevent_default();
            on_cancel.run(());
        }
        "Enter" => {
            ev.prevent_default();
            confirm();
        }
        _ => {}
    });

    view! {
        <div class="confirm-page" tabindex=0 node_ref=confirm_window_element>
            <div class="confirm-window">
                <span>{message}</span>
                <span>
                    <span class="confirm-danger">"This action cannot be undone."</span>
                    " Type the phrase below to confirm:"
                </span>
                <span class="inline-code">{phrase}</span>
                <input
                    node_ref=ref_input
                    type="text"
                    class="input"
                    placeholder="Confirmation phrase"
                    prop:value=typed_phrase
                    on:input=move |ev| set_typed_phrase.set(event_target_value(&ev))
                />
                <div class="confirm-actions">
                    <button on:click=move |_| on_cancel.run(()) class="confirm-action-button confirm-cancel-button">
                        "Cancel"
                    </button>
                    <button
                        on:click=move |_| confirm()
                        class="confirm-action-button confirm-ok-button"
                        disabled=move || !is_confirmed.get()
                    >
                        "Confirm"
                    </button>
                </div>
            </div>
        </div>
    }
}

fn random_phrase() -> String {
    (0..PHRASE_WORDS_COUNT)
        .map(|_| {
            // `Math.random()` returns a value in [0, 1), so the index is always in bounds.
            let index = (js_sys::Math::random() * PHRASE_WORDS.len() as f64) as usize;
            PHRASE_WORDS[index]
        })
        .collect::<Vec<_>>()
        .join(" ")
}
