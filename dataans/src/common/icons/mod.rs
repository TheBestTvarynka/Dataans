//! App icons.
//!
//! Every icon is an SVG image embedded into the app binary.
//! Icons do not have their own color: they use `fill="currentColor"`, and the icon component sets the color from the theme.
//!
//! Icon components are plain images.
//! Wrap an icon into a button (or another element) in the outer component to make it interactive.

use common::Theme;
use leptos::prelude::*;

/// Icon color.
///
/// The actual color value is taken from the app [Theme].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum IconColor {
    /// Light icon for dark backgrounds.
    #[default]
    Light,
    /// Dark icon for light backgrounds.
    Dark,
    /// Icon of a dangerous action.
    Danger,
}

impl IconColor {
    fn value(self, theme: &Theme) -> &str {
        match self {
            IconColor::Light => theme.icon_light_color(),
            IconColor::Dark => theme.icon_dark_color(),
            IconColor::Danger => theme.danger_color(),
        }
    }
}

/// Renders the SVG icon colored according to the app theme from the context.
fn icon(svg: &'static str, color: IconColor, class: String) -> impl IntoView {
    let theme = expect_context::<RwSignal<Theme>>();

    view! {
        <span
            class=format!("icon {class}")
            style=move || theme.with(|theme| format!("color: {};", color.value(theme)))
            aria-hidden="true"
            inner_html=svg
        />
    }
}

macro_rules! icons {
    ($($(#[$meta:meta])* $name:ident => $file:literal,)*) => {$(
        $(#[$meta])*
        #[component]
        pub fn $name(
            /// Icon color.
            #[prop(optional)]
            color: IconColor,
            /// Additional CSS classes of the icon element.
            #[prop(optional, into)]
            class: String,
        ) -> impl IntoView {
            icon(include_str!(concat!("svg/", $file)), color, class)
        }
    )*};
}

icons! {
    /// The "accept" icon.
    AcceptIcon => "accept.svg",
    /// The "attachment" icon.
    AttachmentIcon => "attachment.svg",
    /// The "cancel" icon.
    CancelIcon => "cancel.svg",
    /// The "cloud backup" icon.
    CloudBackupIcon => "cloud-backup.svg",
    /// The "copy" icon.
    CopyIcon => "copy.svg",
    /// The "create note" icon.
    CreateNoteIcon => "create-note.svg",
    /// The "delete" icon.
    DeleteIcon => "delete.svg",
    /// The "document" icon.
    DocumentIcon => "document.svg",
    /// The "download" icon.
    DownloadIcon => "download.svg",
    /// The "edit" icon.
    EditIcon => "edit.svg",
    /// The "eye" icon.
    EyeIcon => "eye.svg",
    /// The "file broken" icon.
    FileBrokenIcon => "file-broken.svg",
    /// The "file certificate" icon.
    FileCertificateIcon => "file-certificate.svg",
    /// The "file code" icon.
    FileCodeIcon => "file-code.svg",
    /// The "file excel" icon.
    FileExcelIcon => "file-excel.svg",
    /// The "file" icon.
    FileIcon => "file.svg",
    /// The "file download" icon.
    FileDownloadIcon => "file-download.svg",
    /// The "file pdf" icon.
    FilePdfIcon => "file-pdf.svg",
    /// The "file upload" icon.
    FileUploadIcon => "file-upload.svg",
    /// The "file word" icon.
    FileWordIcon => "file-word.svg",
    /// The "file zipper" icon.
    FileZipperIcon => "file-zipper.svg",
    /// The "folder" icon.
    FolderIcon => "folder.svg",
    /// The "gear" icon.
    GearIcon => "gear.svg",
    /// The "groups" icon.
    GroupsIcon => "groups.svg",
    /// The "history" icon.
    HistoryIcon => "history.svg",
    /// The "HTML file" icon.
    HtmlFileIcon => "html-file.svg",
    /// The "image" icon.
    ImageIcon => "image.svg",
    /// The "link" icon.
    LinkIcon => "link.svg",
    /// The "more" icon.
    MoreIcon => "more.svg",
    /// The "plus" icon.
    PlusIcon => "plus.svg",
    /// The "purge" icon.
    PurgeIcon => "purge.svg",
    /// The "refresh" icon.
    RefreshIcon => "refresh.svg",
    /// The "search" icon.
    SearchIcon => "search.svg",
    /// The "settings" icon.
    SettingsIcon => "settings.svg",
    /// The "side left" icon.
    SideLeftIcon => "side-left.svg",
    /// The "side right" icon.
    SideRightIcon => "side-right.svg",
    /// The "sign out" icon.
    SignOutIcon => "sign-out.svg",
}
