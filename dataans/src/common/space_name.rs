use leptos::prelude::*;
use markdown::mdast::Node;
use markdown::{Constructs, ParseOptions};

use crate::notes::md_node::InlineCode;

/// Space name with rendered inline Markdown.
///
/// Images are rendered as their alt text.
#[component]
pub fn SpaceName(name: String) -> impl IntoView {
    match parse_space_name(&name) {
        Some(node) => render_node(&node),
        None => name.into_any(),
    }
}

/// Returns the space name without the Markdown syntax.
///
/// Use it where only plain text can be displayed.
pub fn plain_space_name(name: &str) -> String {
    match parse_space_name(name) {
        Some(node) => node_text(&node),
        None => name.to_owned(),
    }
}

/// Parses inline Markdown in the space name.
///
/// The space name is a single line of text.
/// Block constructs are disabled, so names like `# general`, `1. Work`, or `- misc` are left as they are.
/// Raw HTML is also treated as regular text.
fn parse_space_name(name: &str) -> Option<Node> {
    let options = ParseOptions {
        constructs: Constructs {
            block_quote: false,
            code_fenced: false,
            code_indented: false,
            definition: false,
            gfm_footnote_definition: false,
            gfm_label_start_footnote: false,
            gfm_table: false,
            gfm_task_list_item: false,
            heading_atx: false,
            heading_setext: false,
            html_flow: false,
            html_text: false,
            list_item: false,
            thematic_break: false,
            ..Constructs::gfm()
        },
        ..ParseOptions::gfm()
    };

    markdown::to_mdast(name, &options)
        .inspect_err(|err| warn!(error = ?err, "Can not parse the space name"))
        .ok()
}

fn render_node(node: &Node) -> AnyView {
    let children = || {
        node.children()
            .map(|children| children.iter().map(render_node).collect_view())
    };

    match node {
        Node::Strong(_) => view! { <b>{children()}</b> }.into_any(),
        Node::Emphasis(_) => view! { <em>{children()}</em> }.into_any(),
        Node::Delete(_) => view! { <s>{children()}</s> }.into_any(),
        Node::InlineCode(code) => view! { <InlineCode code=code.value.clone() /> }.into_any(),
        Node::Link(link) => view! {
            <a class="link" href=link.url.clone() target="_blank">{children()}</a>
        }
        .into_any(),
        node if node.children().is_some() => children().into_any(),
        node => node_text(node).into_any(),
    }
}

/// Returns the Markdown node text without the Markdown syntax.
pub fn node_text(node: &Node) -> String {
    match node {
        Node::Image(image) => image.alt.clone(),
        node => match node.children() {
            Some(children) => children.iter().map(node_text).collect(),
            None => node.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::plain_space_name;

    #[test]
    fn inline_markdown_is_parsed() {
        for (name, expected) in [
            ("**Work** notes", "Work notes"),
            ("*Work* _notes_", "Work notes"),
            ("~~old~~ `code`", "old code"),
            ("***nested `code`***", "nested code"),
            ("[docs](https://example.com)", "docs"),
            ("![logo](logo.png) app", "logo app"),
            (r"\*escaped\*", "*escaped*"),
        ] {
            assert_eq!(plain_space_name(name), expected, "{name}");
        }
    }

    #[test]
    fn other_names_are_unchanged() {
        for name in [
            "",
            "Work",
            "snake_case_name",
            "2 * 3 * 4",
            "**unclosed",
            "# general",
            "#rust",
            "1. Work",
            "- misc",
            "+ misc",
            "> quote",
            "---",
            "```",
            "[ref]: target",
            "[^1]: note",
            "[x] done",
            "<b>html</b>",
            "<div>",
        ] {
            assert_eq!(plain_space_name(name), name);
        }
    }
}
