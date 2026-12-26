use leptos::ev::KeyboardEvent;
use leptos::prelude::*;

/// Search input of the space stats panel.
///
/// The query is changed on every user input and cleared on `Esc`.
#[component]
pub fn SearchInput(query: RwSignal<String>, #[prop(into)] placeholder: Signal<&'static str>) -> impl IntoView {
    let clear_query = move |ev: KeyboardEvent| {
        if ev.key() == "Escape" {
            ev.prevent_default();
            // Otherwise, the same key press also closes the notes search.
            ev.stop_propagation();
            query.set(String::new());
        }
    };

    view! {
        <div class="space-stats-search">
            <input
                type="text"
                class="input"
                placeholder=placeholder
                prop:value=query
                on:input=move |ev| query.set(event_target_value(&ev))
                on:keydown=clear_query
            />
        </div>
    }
}

/// Renders items and shows only those that match the search query.
///
/// `texts` returns item texts to search in.
///
/// All items are rendered once, and the search only hides them.
/// So the user input does not render (e.g., parse Markdown of) items again.
pub fn search_results<T, V: IntoView + 'static>(
    items: Vec<T>,
    query: RwSignal<String>,
    texts: impl Fn(&T) -> Vec<String>,
    render: impl Fn(T) -> V,
) -> impl IntoView {
    let texts = items
        .iter()
        .map(|item| texts(item).iter().map(|text| text.to_lowercase()).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let matches = Memo::new(move |_| {
        let query = query.with(|query| query.to_lowercase());

        texts.iter().map(|texts| is_match(texts, &query)).collect::<Vec<_>>()
    });

    view! {
        {items
            .into_iter()
            .enumerate()
            .map(|(index, item)| view! {
                <div
                    class="space-stats-item"
                    class:space-stats-item-hidden=move || matches.with(|matches| !matches[index])
                >
                    {render(item)}
                </div>
            })
            .collect_view()}
        <Show when=move || matches.with(|matches| !matches.contains(&true))>
            <span class="space-stats-empty">"Nothing found"</span>
        </Show>
    }
}

/// Returns `true` if any of the texts contains the query.
///
/// Texts and the query must be in lower case.
fn is_match(texts: &[String], query: &str) -> bool {
    texts.iter().any(|text| text.contains(query))
}

#[cfg(test)]
mod tests {
    use super::is_match;

    #[test]
    fn query_is_searched_in_every_text() {
        let texts = ["report.pdf".to_owned(), "/files/work/звіт.pdf".to_owned()];

        for (query, expected) in [
            ("", true),
            ("report", true),
            ("work/", true),
            ("звіт", true),
            (".pdf", true),
            ("report work", false),
            ("pdf/files", false),
            (".*", false),
        ] {
            assert_eq!(is_match(&texts, query), expected, "{query}");
        }
    }
}
