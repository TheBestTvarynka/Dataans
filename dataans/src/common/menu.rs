use leptos::callback::Callback;
use leptos::ev::MouseEvent;
use leptos::prelude::*;

use crate::common::icons::{IconColor, MoreIcon};

/// An item of the [MoreMenu].
#[derive(Clone)]
pub struct MenuItem {
    /// Item icon.
    pub icon: ViewFn,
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

/// Place where the [MoreMenu] list opens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MenuPlacement {
    /// Above the button.
    #[default]
    Above,
    /// Below the button.
    Below,
    /// On the left side of the button: above or below it, depending on where the window has more place.
    ///
    /// Use it in scrollable lists on the right side of the window.
    Auto,
}

/// Three-dot button that shows a list of actions.
#[component]
pub fn MoreMenu(
    items: Vec<MenuItem>,
    #[prop(optional)] placement: MenuPlacement,
    #[prop(optional)] icon: MenuIcon,
) -> impl IntoView {
    let (show_items, set_show_items) = signal(false);

    let (items_class, set_items_class) = signal(match placement {
        MenuPlacement::Above => "menu-items",
        MenuPlacement::Below | MenuPlacement::Auto => "menu-items menu-items-down",
    });

    let open = move |ev: MouseEvent| {
        if placement == MenuPlacement::Auto
            && let Some(window_height) = window().inner_height().ok().and_then(|height| height.as_f64())
        {
            set_items_class.set(if f64::from(ev.client_y()) * 2.0 < window_height {
                "menu-items menu-items-down"
            } else {
                "menu-items menu-items-up"
            });
        }
        set_show_items.set(true);
    };

    view! {
        <div class="menu">
            {match icon {
                MenuIcon::Light => view! {
                    <button title="More actions" class="tool" on:click=open>
                        <MoreIcon />
                    </button>
                }.into_any(),
                MenuIcon::LightOnHover => view! {
                    <button title="More actions" class="menu-trigger" on:click=open>
                        <MoreIcon color=IconColor::Dark class="menu-trigger-icon" />
                        <MoreIcon class="menu-trigger-icon-hover" />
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
                                {icon.run()}
                                <span>{label}</span>
                            </button>
                        })
                        .collect_view()}
                </div>
            </Show>
        </div>
    }
}
