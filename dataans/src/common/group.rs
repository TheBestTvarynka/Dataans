use common::group::Color;

/// Returns the CSS style of the group name: the group color background and a readable text color.
pub fn group_name_style(color: &Color) -> String {
    let text_color = if color.is_light() {
        "var(--icon-dark-color)"
    } else {
        "var(--space-text-color)"
    };

    format!("background-color: {color}; color: {text_color};")
}
