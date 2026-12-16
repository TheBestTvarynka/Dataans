use leptos::callback::Callback;
use leptos::prelude::*;

/// An item of the [MoreMenu].
#[derive(Clone)]
pub struct MenuItem {
    /// Path to the item icon.
    pub icon: &'static str,
    /// Item label.
    pub label: &'static str,
    /// Runs when the user selects the item.
    pub on_select: Callback<(), ()>,
}

/// Look of the [MoreMenu] three-dot icon.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MenuIcon {
    /// Light icon for dark backgrounds.
    #[default]
    Light,
    /// Dark icon that becomes light on hover.
    LightOnHover,
}

/// Three-dot button that shows a list of actions.
///
/// The list opens above the button by default.
/// Set `open_down` to open it below the button.
#[component]
pub fn MoreMenu(
    items: Vec<MenuItem>,
    #[prop(optional)] open_down: bool,
    #[prop(optional)] icon: MenuIcon,
) -> impl IntoView {
    let (show_items, set_show_items) = signal(false);

    let items_class = if open_down {
        "menu-items menu-items-down"
    } else {
        "menu-items"
    };

    view! {
        <div class="menu">
            {match icon {
                MenuIcon::Light => view! {
                    <button title="More actions" class="tool" on:click=move |_| set_show_items.set(true)>
                        <img alt="more actions" src="/public/icons/more_light.svg" />
                    </button>
                }.into_any(),
                MenuIcon::LightOnHover => view! {
                    <button title="More actions" class="menu-trigger" on:click=move |_| set_show_items.set(true)>
                        <img alt="more actions" class="menu-trigger-icon" src="/public/icons/more.svg" />
                        <img alt="more actions" class="menu-trigger-icon-hover" src="/public/icons/more_light.svg" />
                    </button>
                }.into_any(),
            }}
            <Show when=move || show_items.get()>
                <div class=items_class on:mouseleave=move |_| set_show_items.set(false)>
                    {items
                        .clone()
                        .into_iter()
                        .map(|MenuItem { icon, label, on_select }| view! {
                            <button
                                class="menu-item"
                                on:click=move |_| {
                                    set_show_items.set(false);
                                    on_select.run(());
                                }
                            >
                                <img alt="" src=icon />
                                <span>{label}</span>
                            </button>
                        })
                        .collect_view()}
                </div>
            </Show>
        </div>
    }
}
