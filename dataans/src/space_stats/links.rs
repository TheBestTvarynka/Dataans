use common::note::Id as NoteId;
use leptos::prelude::*;
use markdown::mdast::Node;

use crate::app::GlobalState;
use crate::common::icons::EyeIcon;
use crate::common::node_text;
use crate::dom::focus_element;
use crate::notes::parse_note_text;
use crate::space_stats::search::{SearchQuery, search_results};

/// Link from the note text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Link {
    url: String,
    /// Link text without the Markdown syntax.
    text: String,
}

/// All links from space notes.
///
/// Links are sorted by the note creation time from the newest to the oldest.
/// Links from the same note keep their order in the note text.
/// Links are searched by their texts and URLs.
#[component]
pub fn Links(search_query: SearchQuery) -> impl IntoView {
    let global_state = expect_context::<RwSignal<GlobalState>>();

    // Memoize notes, so unrelated global state updates do not parse all notes again.
    let notes = Memo::new(move |_| {
        global_state.with(|state| {
            // `state.notes` are sorted from the oldest to the newest.
            state
                .notes
                .iter()
                .rev()
                .map(|note| (note.id, note.text.to_string()))
                .collect::<Vec<(NoteId, String)>>()
        })
    });
    let links = Memo::new(move |_| {
        notes.with(|notes| {
            notes
                .iter()
                .flat_map(|(note_id, text)| note_links(text).into_iter().map(move |link| (*note_id, link)))
                .collect::<Vec<_>>()
        })
    });

    move || {
        let links = links.get();
        if links.is_empty() {
            return view! { <span class="space-stats-empty">"No links"</span> }.into_any();
        }

        search_results(
            links,
            search_query,
            |(_, Link { url, text })| vec![text.clone(), url.clone()],
            |(note_id, Link { url, text })| {
                // The text of an autolink is the same as its URL.
                let url_line = (text != url).then(|| view! { <span class="space-stats-link-url">{url.clone()}</span> });

                view! {
                    <div class="space-stats-link">
                        <button class="tool" title="See link" on:click=move |_| focus_element(note_id.to_string())>
                            <EyeIcon />
                        </button>
                        <a class="link space-stats-link-text" href=url.clone() target="_blank" title=url.clone()>
                            <span>{text}</span>
                            {url_line}
                        </a>
                    </div>
                }
            },
        )
        .into_any()
    }
}

/// Returns all links from the note text.
fn note_links(text: &str) -> Vec<Link> {
    let mut links = Vec::new();
    collect_links(&parse_note_text(text), &mut links);

    return links;

    fn collect_links(node: &Node, links: &mut Vec<Link>) {
        if let Node::Link(link) = node {
            if link.url.is_empty() {
                return;
            }

            let text = node_text(node);
            links.push(Link {
                url: link.url.clone(),
                // The link may have no text: `[](https://example.com)`.
                text: if text.trim().is_empty() { link.url.clone() } else { text },
            });

            // Links can not contain other links.
            return;
        }

        for child in node.children().into_iter().flatten() {
            collect_links(child, links);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Link, note_links};

    fn link(url: &str, text: &str) -> Link {
        Link {
            url: url.to_owned(),
            text: text.to_owned(),
        }
    }

    #[test]
    fn links_are_found() {
        for (text, expected) in [
            ("[docs](https://a.com)", link("https://a.com", "docs")),
            ("[**bold** `code`](https://a.com)", link("https://a.com", "bold code")),
            ("[![logo](logo.png)](https://a.com)", link("https://a.com", "logo")),
            ("[](https://a.com)", link("https://a.com", "https://a.com")),
            ("<https://a.com>", link("https://a.com", "https://a.com")),
            (
                "text https://a.com/?q=1#x, text",
                link("https://a.com/?q=1#x", "https://a.com/?q=1#x"),
            ),
            ("www.a.com", link("http://www.a.com", "www.a.com")),
            ("me@a.com", link("mailto:me@a.com", "me@a.com")),
            ("[docs](https://a.com \"title\")", link("https://a.com", "docs")),
        ] {
            assert_eq!(note_links(text), [expected], "{text}");
        }
    }

    #[test]
    fn nested_links_keep_text_order() {
        let text = "# [1](https://1.com)\n\n* item\n  * **[2](https://2.com)**\n\n> [3](https://3.com)\n\n\
            | a | b |\n|---|---|\n| x | https://4.com |\n\n1. - [ ] ~~[5](https://5.com)~~ https://5.com";

        let urls = note_links(text).into_iter().map(|link| link.url).collect::<Vec<_>>();

        // The same link can be used several times.
        assert_eq!(
            urls,
            [
                "https://1.com",
                "https://2.com",
                "https://3.com",
                "https://4.com",
                "https://5.com",
                "https://5.com"
            ]
        );
    }

    #[test]
    fn other_text_has_no_links() {
        for text in [
            "",
            "text",
            "`https://a.com`",
            "```\nhttps://a.com\n```",
            "![image](https://a.com/image.png)",
            "[empty]()",
            "[not a link]",
        ] {
            assert!(note_links(text).is_empty(), "{text}");
        }
    }
}
