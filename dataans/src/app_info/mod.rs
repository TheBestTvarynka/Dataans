mod groups;
mod sync_settings;

use std::path::PathBuf;

use common::key_bindings::KeyBindings;
use common::{App, Appearance, Config};
use leptos::prelude::*;
use leptos::task::spawn_local;

pub use self::groups::CreateGroupForm;
use self::groups::Groups;
use self::sync_settings::SyncState;
use crate::backend::{config_file_path, open_config_file, open_config_file_folder, open_theme_file};
use crate::common::icons::{EditIcon, FolderIcon, GearIcon, GroupsIcon, RefreshIcon};
use crate::notes::md_node::InlineCode;

/// App info window section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Groups,
    Synchronization,
    Settings,
}

impl Section {
    const ALL: [Section; 3] = [Section::Groups, Section::Synchronization, Section::Settings];

    fn name(self) -> &'static str {
        match self {
            Section::Groups => "Groups",
            Section::Synchronization => "Synchronization",
            Section::Settings => "Settings",
        }
    }

    fn icon(self) -> AnyView {
        match self {
            Section::Groups => view! { <GroupsIcon /> }.into_any(),
            Section::Synchronization => view! { <RefreshIcon /> }.into_any(),
            Section::Settings => view! { <GearIcon /> }.into_any(),
        }
    }
}

/// App info window: the sections list on the left and the selected section on the right.
#[component]
pub fn AppInfo() -> impl IntoView {
    let (section, set_section) = signal(Section::Groups);

    view! {
        <div class="app-info">
            <nav class="app-info-sections">
                {Section::ALL
                    .into_iter()
                    .map(|item| view! {
                        <button
                            class="app-info-sections-item"
                            class:app-info-sections-item-selected=move || section.get() == item
                            on:click=move |_| set_section.set(item)
                        >
                            {item.icon()}
                            <span>{item.name()}</span>
                        </button>
                    })
                    .collect_view()}
            </nav>
            <div class="app-info-content">
                {move || match section.get() {
                    Section::Groups => view! { <Groups /> }.into_any(),
                    Section::Synchronization => view! { <Synchronization /> }.into_any(),
                    Section::Settings => view! { <Settings /> }.into_any(),
                }}
            </div>
        </div>
    }
}

/// Synchronization settings: sync server URL, sync mode, sign in and sign out.
#[component]
fn Synchronization() -> impl IntoView {
    view! {
        <div class="app-info-section">
            <h2>"Synchronization"</h2>
            <span class="app-info-section-description">"Back up and synchronize your data between devices."</span>
            <SyncState />
        </div>
    }
}

/// App settings: about info, config file location, autostart, and config values.
#[component]
fn Settings() -> impl IntoView {
    let toaster = leptoaster::expect_toaster();

    let global_config = expect_context::<RwSignal<Config>>();

    let open_config_file = move |_| spawn_local(open_config_file());
    let open_config_file_folder = move |_| spawn_local(open_config_file_folder());
    let open_theme_file = move |theme: PathBuf| spawn_local(async move { open_theme_file(&theme).await });

    let (config_file, set_config_file) = signal(String::new());

    let t = toaster.clone();
    spawn_local(async move {
        let path = try_exec!(config_file_path().await, "Failed to get config file path", t);
        set_config_file.set(path.display().to_string());
    });

    let (is_autostart_enabled, set_autostart) = signal(false);

    let t = toaster.clone();
    spawn_local(async move {
        set_autostart.set(try_exec!(
            crate::backend::autostart::is_enabled().await,
            "Failed to check autostart state",
            t
        ));
    });

    let toggle_autostart = move |ev| {
        let enable = event_target_checked(&ev);
        let t = toaster.clone();
        spawn_local(async move {
            let (result, msg) = if enable {
                (crate::backend::autostart::enable().await, "Failed to enable autostart")
            } else {
                (
                    crate::backend::autostart::disable().await,
                    "Failed to disable autostart",
                )
            };
            // On failure, restore the previous value so the checkbox reflects the actual state.
            let result = result.inspect_err(|_| set_autostart.set(!enable));
            set_autostart.set(try_exec!(result, msg, t));
        })
    };

    view! {
        <div class="app-info-section">
            <h2>"Settings"</h2>
            <span>"Take notes in the form of markdown snippets grouped into spaces."</span>
            <span>{format!("Version: {}.", env!("CARGO_PKG_VERSION"))}</span>
            <span>"Source code: "<a href="https://github.com/TheBestTvarynka/Dataans" target="_blank">"GitHub/TbeBestTvarynka/Dataans"</a>"."</span>
            <span>
                "Icons by "<a href="https://icons8.com" target="_blank">"Icons8"</a>
                " and "<a href="https://www.flaticon.com/uicons" target="_blank">"Flaticon"</a>"."
            </span>
            <div class="horizontal">
                <span>"Config file:"</span>
                {move || view! { <InlineCode code=config_file.get() /> }}
                <button class="tool" title="Edit config file" on:click=open_config_file>
                    <EditIcon />
                </button>
                <button
                    class="tool"
                    title="Open config file location"
                    on:click=open_config_file_folder
                >
                    <FolderIcon />
                </button>
            </div>
            <label class="horizontal" title="Launch the app on system startup">
                <input
                    type="checkbox"
                    prop:checked=move || is_autostart_enabled.get()
                    on:change=toggle_autostart
                />
                "Autostart"
            </label>
            {move || {
                let Config { key_bindings, appearance, app } = global_config.get();

                let KeyBindings { toggle_spaces_bar, create_space, edit_current_space, delete_current_space, select_next_list_item, select_prev_list_item, find_note, find_note_in_selected_space, regenerate_space_avatar, open_app_info } = key_bindings;
                let Appearance { theme } = appearance;
                let App { app_toggle, always_on_top, hide_window_decorations, hide_taskbar_icon, base_path, sync_server_url } = app;

                view!{
                    <table class="app-window-config-table">
                        // App config
                        <tr>
                            <th colspan="2">"App"</th>
                        </tr>
                        <tr>
                            <td>"App window toggle"</td>
                            <td>
                                <InlineCode code=app_toggle />
                            </td>
                        </tr>
                        <tr>
                            <td>"App data folder"</td>
                            <td>
                                <InlineCode code=base_path />
                            </td>
                        </tr>
                        <tr>
                            <td>"Always on top"</td>
                            <td>
                                <InlineCode code=always_on_top.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Hide window decorations"</td>
                            <td>
                                <InlineCode code=hide_window_decorations.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Hide app taskbar icon"</td>
                            <td>
                                <InlineCode code=hide_taskbar_icon.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Default sync server"</td>
                            <td>
                                <InlineCode code=sync_server_url.as_ref().to_string() />
                            </td>
                        </tr>

                        // Appearance config
                        <tr>
                            <th colspan="2">"Appearance"</th>
                        </tr>
                        <tr>
                            <td>"Theme file"</td>
                            <td class="horizontal">
                                <InlineCode code=theme.display().to_string() />
                                <button
                                    class="tool"
                                    title="Edit theme file"
                                    on:click=move |_| open_theme_file(theme.clone())
                                >
                                    <EditIcon />
                                </button>
                            </td>
                        </tr>

                        // Keyboard shortcuts config
                        <tr>
                            <th colspan="2">"Keyboard Shortcuts"</th>
                        </tr>
                        <tr>
                            <td>"Toggle side bar"</td>
                            <td>
                                <InlineCode code=toggle_spaces_bar.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Create a new space"</td>
                            <td>
                                <InlineCode code=create_space.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Edit current space"</td>
                            <td>
                                <InlineCode code=edit_current_space.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Delete current space"</td>
                            <td>
                                <InlineCode code=delete_current_space.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Select next item in the side bar list"</td>
                            <td>
                                <InlineCode code=select_next_list_item.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Select previous item in the side bar list"</td>
                            <td>
                                <InlineCode code=select_prev_list_item.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Search notes globally"</td>
                            <td>
                                <InlineCode code=find_note.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Search notes in the current space"</td>
                            <td>
                                <InlineCode code=find_note_in_selected_space.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Regenerate space avatar image"</td>
                            <td>
                                <InlineCode code=regenerate_space_avatar.to_string() />
                            </td>
                        </tr>
                        <tr>
                            <td>"Open the app info window"</td>
                            <td>
                                <InlineCode code=open_app_info.to_string() />
                            </td>
                        </tr>
                    </table>
                }
            }}
        </div>
    }
}
