use common::group::{Color, Group, Id as GroupId};
use leptos::prelude::*;

/// Returns the CSS style of the group name: the group color background and a readable text color.
pub fn group_name_style(color: &Color) -> String {
    let text_color = if color.is_light() {
        "var(--icon-dark-color)"
    } else {
        "var(--space-text-color)"
    };

    format!("background-color: {color}; color: {text_color};")
}

/// Group dropdown.
#[component]
pub fn GroupSelect(
    groups: Vec<Group>,
    selected: ReadSignal<Option<GroupId>>,
    #[prop(into)] on_select: Callback<(GroupId,), ()>,
) -> impl IntoView {
    let (show_options, set_show_options) = signal(false);

    let selected_name = {
        let groups = groups.clone();
        move || {
            selected
                .get()
                .and_then(|id| groups.iter().find(|group| group.id == id))
                .map(|group| group.name.to_string())
                .unwrap_or_else(|| "Select group".to_owned())
        }
    };

    view! {
        <div class="menu" on:mouseleave=move |_| set_show_options.set(false)>
            <button
                class="dropdown-trigger"
                title="Space group"
                on:click=move |_| set_show_options.update(|show| *show = !*show)
            >
                <span>{selected_name}</span>
                <span>"▾"</span>
            </button>
            <Show when=move || show_options.get()>
                <div class="menu-items dropdown-items">
                    {groups
                        .iter()
                        .map(|group| {
                            let id = group.id;
                            view! {
                                <button
                                    class="menu-item"
                                    on:click=move |_| {
                                        set_show_options.set(false);
                                        on_select.run((id,));
                                    }
                                >
                                    {group.name.to_string()}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
            </Show>
        </div>
    }
}
