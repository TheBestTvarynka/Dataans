use common::error::CommandResultEmpty;
use common::note::Id as NoteId;
use serde::Serialize;
use url::Url;

use crate::backend::{EmptyArgs, invoke_command};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShowAuthWindowArgs<'a> {
    pub url: &'a Url,
}

pub async fn show_cf_auth_window(url: &Url) -> CommandResultEmpty {
    invoke_command("cf_auth", &ShowAuthWindowArgs { url }).await
}

pub async fn show_app_info_window() -> CommandResultEmpty {
    invoke_command("open_app_info_window", &EmptyArgs {}).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NoteHistoryWindowArgs {
    note_id: NoteId,
}

pub async fn show_note_history_window(note_id: NoteId) -> CommandResultEmpty {
    invoke_command("open_note_history_window", &NoteHistoryWindowArgs { note_id }).await
}
