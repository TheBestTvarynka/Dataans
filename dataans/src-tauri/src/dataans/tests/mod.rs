//! Tauri command tests.
//!
//! Every test builds a mock Tauri app with the `dataans` plugin and a fresh app data directory,
//! and sends Tauri commands to the plugin as the frontend does.
//!
//! Synchronization tests (see [sync]) run a real sync server and several app instances (devices).

mod migration;
mod server;
mod sign_in;
mod sync;

use std::path::PathBuf;
use std::sync::Arc;

use common::group::{DEFAULT_GROUP_COLOR, Group, Password};
use common::note::{
    File, FileId, FileStatus, Id as NoteId, NoteOperation, NoteOperationKind, NoteVersion, OwnedNote, SpaceFile,
};
use common::profile::{
    SpaceStatsState, SpaceStatsWidth, SpacesBarState, SpacesBarWidth, Sync, SyncMode, UiState, UserProfile,
};
use common::space::OwnedSpace;
use common::{DEFAULT_SPACE_AVATAR_ID, DEFAULT_SPACE_AVATAR_PATH};
use dataans_crypto::MasterKey;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tauri::Manager;
use tauri::async_runtime::block_on;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::{InvokeRequest, WebviewWindow, WebviewWindowBuilder};
use tempfile::TempDir;
use uuid::Uuid;

use self::server::TestServer;
use super::{DataansState, plugin_builder};
use crate::FILES_DIR;
use crate::window::NOTE_HISTORY_WINDOW_PREFIX;

/// Sends the command to the `dataans` plugin from the webview.
///
/// The [TestApp] cannot be shared between threads, but its webview can.
fn invoke(webview: &WebviewWindow<MockRuntime>, command: &str, args: Value) -> Result<Value, Value> {
    invoke_from(webview, "tauri://localhost", command, args)
}

/// Sends the command to the `dataans` plugin from the page with the given URL opened in the webview.
fn invoke_from(webview: &WebviewWindow<MockRuntime>, url: &str, command: &str, args: Value) -> Result<Value, Value> {
    get_ipc_response(
        webview,
        InvokeRequest {
            cmd: format!("plugin:{}|{command}", common::APP_PLUGIN_NAME),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: url.parse().unwrap(),
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_owned(),
        },
    )
    .map(|body| body.deserialize::<Value>().unwrap())
}

struct TestApp {
    // The app must be dropped before the app data directory.
    webview: WebviewWindow<MockRuntime>,
    _app: tauri::App<MockRuntime>,
    app_data: TempDir,
}

impl TestApp {
    fn new() -> Self {
        let app_data = TempDir::new().unwrap();
        let db_dir = app_data.path().join("db");
        std::fs::create_dir_all(&db_dir).unwrap();
        std::fs::create_dir_all(app_data.path().join(FILES_DIR)).unwrap();
        std::fs::create_dir_all(app_data.path().join(crate::PROFILE_DIR)).unwrap();

        let state = block_on(DataansState::init(db_dir, Arc::from(app_data.path())));

        let mut context = tauri::generate_context!(test = true);
        // The tray icon needs system libraries that are not available in tests.
        context.config_mut().app.tray_icon = None;
        context.set_tray_icon(None);

        let app = mock_builder()
            .plugin(
                plugin_builder()
                    .setup(move |app, _api| {
                        app.manage(state);

                        Ok(())
                    })
                    .build(),
            )
            .build(context)
            .unwrap();

        // The `desktop` capability allows `dataans` plugin commands for the `main` window.
        let webview = WebviewWindowBuilder::new(&app, crate::MAIN_WINDOW_NAME, Default::default())
            .build()
            .unwrap();

        Self {
            webview,
            _app: app,
            app_data,
        }
    }

    fn state(&self) -> tauri::State<'_, DataansState> {
        self.webview.state::<DataansState>()
    }

    fn files_path(&self) -> PathBuf {
        self.app_data.path().join(FILES_DIR)
    }

    /// Sends the command to the `dataans` plugin.
    fn invoke(&self, command: &str, args: Value) -> Result<Value, Value> {
        invoke(&self.webview, command, args)
    }

    /// Sends the command and expects a successful result.
    fn call<T: DeserializeOwned>(&self, command: &str, args: Value) -> T {
        let result = self.invoke(command, args);

        match result {
            Ok(value) => serde_json::from_value(value).unwrap(),
            Err(error) => panic!("command `{command}` failed: {error}"),
        }
    }

    /// Sends the command and expects an error.
    fn call_err(&self, command: &str, args: Value) -> String {
        match self.invoke(command, args) {
            Ok(value) => panic!("command `{command}` should fail, but returned: {value}"),
            Err(error) => error.to_string(),
        }
    }

    /// Creates a group with a random master key.
    ///
    /// The master key derivation from the password is slow (especially in debug builds), so most tests use random keys.
    fn add_group(&self, name: &str) -> Group {
        let key = [Uuid::new_v4().into_bytes(), Uuid::new_v4().into_bytes()].concat();

        block_on(
            self.state()
                .group_service
                .add_group(name.to_owned().into(), MasterKey::from_slice(&key).unwrap()),
        )
        .unwrap()
    }

    /// Signs in to the sync server.
    ///
    /// The `sign_in` command is allowed only in the CF-Auth window, so the profile is saved directly.
    fn sign_in(&self, server: &TestServer) {
        self.sign_in_with(server, server.auth_token());
    }

    /// Signs in to the sync server with the given Cloudflare Access token.
    fn sign_in_with(&self, server: &TestServer, auth_token: String) {
        block_on(self.state().web_service.authorize(UserProfile {
            auth_token: auth_token.into(),
            sync_config: Sync {
                url: server.url.clone().into(),
                mode: SyncMode::Manual,
            },
        }))
        .unwrap();
    }

    /// Joins the group created on another device.
    ///
    /// The master key is used instead of the password: the key derivation is slow.
    fn join_group(&self, other: &TestApp, group: &Group) -> Group {
        let state = self.state();
        let client = state.web_service.client().unwrap();
        let master_key = block_on(other.state().group_service.master_key(group.id));

        block_on(
            state
                .group_service
                .join_group_with_key(&client, group.name.clone(), master_key),
        )
        .unwrap()
    }

    /// Synchronizes all groups and expects success.
    fn sync(&self) {
        self.call::<()>("full_sync", json!({}));
    }

    /// Synchronizes the group and expects success.
    fn sync_group(&self, group: &Group) {
        self.call::<()>("sync_group", json!({ "groupId": group.id }));
    }

    fn create_space(&self, group: &Group, name: &str) -> OwnedSpace {
        self.call(
            "create_space",
            json!({ "spaceData": { "id": Uuid::new_v4(), "name": name, "group_id": group.id } }),
        )
    }

    fn upload_file(&self, space: &OwnedSpace, name: &str) -> File {
        self.upload_file_with(space, name, &[1, 2, 3])
    }

    /// Adds the file to the space.
    ///
    /// The `pick_files` command opens the native file dialog, so the file service is called directly.
    fn upload_file_with(&self, space: &OwnedSpace, name: &str, data: &[u8]) -> File {
        let source_dir = TempDir::new().unwrap();
        let source = source_dir.path().join(name);
        std::fs::write(&source, data).unwrap();

        block_on(self.state().file_service.add_file(space.id, &source)).unwrap()
    }

    fn create_note(&self, space: &OwnedSpace, text: &str, files: &[&File]) -> OwnedNote {
        self.call(
            "create_note",
            json!({ "note": { "id": Uuid::new_v4(), "text": text, "space_id": space.id, "files": files } }),
        )
    }

    fn list_spaces(&self) -> Vec<OwnedSpace> {
        self.call("list_spaces", json!({}))
    }

    fn list_notes(&self, space: &OwnedSpace) -> Vec<OwnedNote> {
        self.call("list_notes", json!({ "spaceId": space.id }))
    }

    fn list_space_files(&self, space: &OwnedSpace) -> Vec<SpaceFile> {
        self.call("list_space_files", json!({ "spaceId": space.id }))
    }

    /// Returns ids of space files and their notes.
    fn space_file_ids(&self, space: &OwnedSpace) -> Vec<(FileId, NoteId)> {
        self.list_space_files(space)
            .into_iter()
            .map(|space_file| (space_file.file.id, space_file.note_id))
            .collect()
    }

    fn list_deleted_notes(&self, space: &OwnedSpace) -> Vec<OwnedNote> {
        self.call("list_deleted_notes", json!({ "spaceId": space.id }))
    }

    /// Sends the `note_history` command from the note history window.
    ///
    /// Only the note history window is allowed to send this command.
    fn invoke_note_history(&self, note_id: NoteId) -> Result<Value, Value> {
        let label = format!("{NOTE_HISTORY_WINDOW_PREFIX}{note_id}");
        let window = self._app.get_webview_window(&label).unwrap_or_else(|| {
            WebviewWindowBuilder::new(&self._app, label, Default::default())
                .build()
                .unwrap()
        });

        invoke(&window, "note_history", json!({ "noteId": note_id }))
    }

    fn note_history(&self, note_id: NoteId) -> Vec<NoteOperationKind> {
        let history = self.invoke_note_history(note_id).unwrap();
        let history: Vec<NoteOperation> = serde_json::from_value(history).unwrap();
        assert!(history.is_sorted_by_key(|operation| operation.created_at.clone()));

        history.into_iter().map(|operation| operation.kind).collect()
    }

    fn file_exists(&self, file: &File) -> bool {
        self.files_path().join(&file.path).exists()
    }

    fn read_file(&self, file: &File) -> Vec<u8> {
        std::fs::read(self.files_path().join(&file.path)).unwrap()
    }
}

#[test]
fn create_group_derives_master_key() {
    let app = TestApp::new();

    let group: Group = app.call(
        "create_group",
        json!({ "groupData": { "name": " work ", "password": "secret-password" } }),
    );

    // The group name is trimmed.
    assert_eq!(group.name.as_ref(), "work");
    assert_eq!(
        app.call::<Vec<Group>>("list_groups", json!({})),
        std::slice::from_ref(&group)
    );
    // The group keys are loaded, so the group can be used right away.
    assert!(app.state().group_service.has_keys(group.id));

    let expected_key = MasterKey::derive("work", Password::from("secret-password".to_owned()).secret());
    let stored = block_on(app.state().group_service.master_key(group.id));
    assert_eq!(
        dataans_crypto::secrecy::ExposeSecret::expose_secret(&stored),
        dataans_crypto::secrecy::ExposeSecret::expose_secret(&expected_key)
    );

    // The password is never stored.
    let db = std::fs::read(app.app_data.path().join("db").join("dataans.sqlite")).unwrap();
    assert!(
        !db.windows(b"secret-password".len())
            .any(|bytes| bytes == b"secret-password")
    );
}

#[test]
fn create_group_rejects_invalid_data() {
    let app = TestApp::new();
    app.add_group("work");

    let error = app.call_err(
        "create_group",
        json!({ "groupData": { "name": "  ", "password": "password" } }),
    );
    assert!(error.contains("group name must not be empty"), "{error}");

    let error = app.call_err(
        "create_group",
        json!({ "groupData": { "name": "personal", "password": "" } }),
    );
    assert!(error.contains("group password must not be empty"), "{error}");

    let error = app.call_err(
        "create_group",
        json!({ "groupData": { "name": "work", "password": "password" } }),
    );
    assert!(error.contains("group with the same name already exists"), "{error}");

    assert_eq!(app.call::<Vec<Group>>("list_groups", json!({})).len(), 1);
}

#[test]
fn set_group_color() {
    let app = TestApp::new();
    let work = app.add_group("work");
    let personal = app.add_group("personal");
    assert_eq!(work.color.as_ref(), DEFAULT_GROUP_COLOR);

    app.call::<()>("set_group_color", json!({ "groupId": work.id, "color": "#123abc" }));

    let groups = app.call::<Vec<Group>>("list_groups", json!({}));
    assert_eq!(groups[0].color.as_ref(), "#123abc");
    assert_eq!(groups[1], personal);

    for invalid in ["", "red", "#123", "123abc0", "#12345g"] {
        let error = app.call_err("set_group_color", json!({ "groupId": work.id, "color": invalid }));
        assert!(error.contains("invalid group color"), "{error}");
    }
    let error = app.call_err(
        "set_group_color",
        json!({ "groupId": Uuid::new_v4(), "color": "#123abc" }),
    );
    assert!(error.contains("not found"), "{error}");

    assert_eq!(
        app.call::<Vec<Group>>("list_groups", json!({}))[0].color.as_ref(),
        "#123abc"
    );
}

#[test]
fn groups_are_loaded_on_start() {
    let app_data = TempDir::new().unwrap();
    let db_dir = app_data.path().join("db");
    std::fs::create_dir_all(&db_dir).unwrap();

    let group_id = {
        let state = block_on(DataansState::init(db_dir.clone(), Arc::from(app_data.path())));
        let key = [Uuid::new_v4().into_bytes(), Uuid::new_v4().into_bytes()].concat();

        block_on(
            state
                .group_service
                .add_group("work".to_owned().into(), MasterKey::from_slice(&key).unwrap()),
        )
        .unwrap()
        .id
    };

    // The app restart.
    let state = block_on(DataansState::init(db_dir, Arc::from(app_data.path())));

    assert!(state.group_service.has_keys(group_id));
}

#[test]
fn spaces_bar_state_is_remembered() {
    let app = TestApp::new();

    // The spaces bar is minimized by default.
    assert_eq!(
        app.call::<UiState>("ui_state", json!({})).spaces_bar,
        SpacesBarState::Minimized
    );

    app.call::<()>("set_spaces_bar_state", json!({ "spacesBar": "Expanded" }));
    assert_eq!(
        app.call::<UiState>("ui_state", json!({})).spaces_bar,
        SpacesBarState::Expanded
    );

    // The app restart.
    let state = block_on(DataansState::init(
        app.app_data.path().join("db"),
        Arc::from(app.app_data.path()),
    ));
    assert_eq!(state.ui_state_service.ui_state().spaces_bar, SpacesBarState::Expanded);
}

#[test]
fn spaces_bar_width_is_remembered() {
    let app = TestApp::new();
    let width = || app.call::<UiState>("ui_state", json!({})).spaces_bar_width;

    assert_eq!(width(), SpacesBarWidth::default());

    app.call::<()>("set_spaces_bar_state", json!({ "spacesBar": "Expanded" }));
    app.call::<()>("set_spaces_bar_width", json!({ "spacesBarWidth": 400 }));
    assert_eq!(width(), SpacesBarWidth::from(400));

    // The app restart.
    let state = block_on(DataansState::init(
        app.app_data.path().join("db"),
        Arc::from(app.app_data.path()),
    ));
    assert_eq!(
        state.ui_state_service.ui_state(),
        UiState {
            spaces_bar: SpacesBarState::Expanded,
            spaces_bar_width: SpacesBarWidth::from(400),
            ..Default::default()
        }
    );
}

#[test]
fn spaces_bar_width_is_limited() {
    let app = TestApp::new();

    for (width, expected) in [
        (0, SpacesBarWidth::MIN),
        (SpacesBarWidth::MIN, SpacesBarWidth::MIN),
        (SpacesBarWidth::MAX, SpacesBarWidth::MAX),
        (u32::MAX, SpacesBarWidth::MAX),
    ] {
        app.call::<()>("set_spaces_bar_width", json!({ "spacesBarWidth": width }));

        let ui_state: Value = app.call("ui_state", json!({}));
        assert_eq!(ui_state["spaces_bar_width"], expected, "{width}");
    }
}

#[test]
fn space_stats_panel_state_is_remembered() {
    let app = TestApp::new();

    let ui_state: UiState = app.call("ui_state", json!({}));
    assert_eq!(ui_state.space_stats, SpaceStatsState::Hidden);
    assert_eq!(ui_state.space_stats_width, SpaceStatsWidth::default());

    app.call::<()>("set_space_stats_state", json!({ "spaceStats": "Shown" }));
    app.call::<()>("set_space_stats_width", json!({ "spaceStatsWidth": 500 }));

    // The app restart.
    let state = block_on(DataansState::init(
        app.app_data.path().join("db"),
        Arc::from(app.app_data.path()),
    ));
    assert_eq!(
        state.ui_state_service.ui_state(),
        UiState {
            space_stats: SpaceStatsState::Shown,
            space_stats_width: SpaceStatsWidth::from(500),
            ..Default::default()
        }
    );
}

#[test]
fn space_stats_width_is_limited() {
    let app = TestApp::new();

    for (width, expected) in [
        (0, SpaceStatsWidth::MIN),
        (SpaceStatsWidth::MIN, SpaceStatsWidth::MIN),
        (SpaceStatsWidth::MAX, SpaceStatsWidth::MAX),
        (u32::MAX, SpaceStatsWidth::MAX),
    ] {
        app.call::<()>("set_space_stats_width", json!({ "spaceStatsWidth": width }));

        let ui_state: Value = app.call("ui_state", json!({}));
        assert_eq!(ui_state["space_stats_width"], expected, "{width}");
    }
}

#[test]
fn unknown_space_stats_state_is_rejected() {
    let app = TestApp::new();

    app.call_err("set_space_stats_state", json!({ "spaceStats": "Unknown" }));

    assert_eq!(app.call::<UiState>("ui_state", json!({})), UiState::default());
}

#[test]
fn ui_state_file_without_spaces_bar_width_is_loaded() {
    let app_data = TempDir::new().unwrap();
    let db_dir = app_data.path().join("db");
    let profile_dir = app_data.path().join(crate::PROFILE_DIR);
    std::fs::create_dir_all(&db_dir).unwrap();
    std::fs::create_dir_all(&profile_dir).unwrap();
    std::fs::write(profile_dir.join("ui_state.json"), br#"{"spaces_bar":"Expanded"}"#).unwrap();

    let state = block_on(DataansState::init(db_dir, Arc::from(app_data.path())));

    assert_eq!(
        state.ui_state_service.ui_state(),
        UiState {
            spaces_bar: SpacesBarState::Expanded,
            ..Default::default()
        }
    );
}

#[test]
fn broken_ui_state_file_is_ignored() {
    let app_data = TempDir::new().unwrap();
    let db_dir = app_data.path().join("db");
    let profile_dir = app_data.path().join(crate::PROFILE_DIR);
    std::fs::create_dir_all(&db_dir).unwrap();
    std::fs::create_dir_all(&profile_dir).unwrap();
    std::fs::write(profile_dir.join("ui_state.json"), b"not a json").unwrap();

    let state = block_on(DataansState::init(db_dir, Arc::from(app_data.path())));

    assert_eq!(state.ui_state_service.ui_state(), UiState::default());
}

#[test]
fn leave_group_removes_group_data() {
    let app = TestApp::new();
    let work = app.add_group("work");
    let personal = app.add_group("personal");
    let work_space = app.create_space(&work, "work space");
    let personal_space = app.create_space(&personal, "personal space");
    let file = app.upload_file(&work_space, "file.txt");
    let personal_file = app.upload_file(&personal_space, "file.txt");
    app.create_note(&work_space, "note", &[&file]);

    app.call::<()>("leave_group", json!({ "groupId": work.id }));

    assert_eq!(app.call::<Vec<Group>>("list_groups", json!({})), [personal]);
    assert_eq!(app.list_spaces(), [personal_space]);
    assert!(!app.file_exists(&file));
    // Empty group and space directories are removed too.
    assert!(!app.files_path().join("work").exists());
    assert!(app.file_exists(&personal_file));
    assert!(!app.state().group_service.has_keys(work.id));

    let error = app.call_err("leave_group", json!({ "groupId": work.id }));
    assert!(error.contains("not found"), "{error}");
}

#[test]
fn delete_group_requires_sign_in() {
    let app = TestApp::new();
    let group = app.add_group("work");
    app.create_space(&group, "space");

    let error = app.call_err("delete_group", json!({ "groupId": group.id }));
    assert!(error.contains("not signed in"), "{error}");

    // The local data is kept.
    assert_eq!(app.call::<Vec<Group>>("list_groups", json!({})), [group]);
    assert_eq!(app.list_spaces().len(), 1);
}

#[test]
fn new_files_are_placed_in_group_and_space_directories() {
    let app = TestApp::new();
    let group = app.add_group("work/personal");
    let space = app.create_space(&group, "space: notes");

    let file = app.upload_file(&space, "file.txt");
    let avatar: File = app.call("gen_random_avatar", json!({ "spaceId": space.id }));

    assert_eq!(
        file.path,
        PathBuf::from(format!("work_personal/{}/{}_file.txt", space.id.inner(), file.id))
    );
    assert_eq!(app.read_file(&file), [1, 2, 3]);
    assert_eq!(
        avatar.path,
        PathBuf::from(format!("work_personal/{}/{}.png", space.id.inner(), avatar.id))
    );
    assert!(app.file_exists(&avatar));

    // The space directory is named after the space id: renaming the space does not change the directory.
    app.call::<OwnedSpace>(
        "update_space",
        json!({ "spaceData": { "id": space.id, "name": "renamed" } }),
    );
    let new_file = app.upload_file(&space, "file.txt");

    assert_eq!(
        new_file.path,
        PathBuf::from(format!("work_personal/{}/{}_file.txt", space.id.inner(), new_file.id))
    );
    assert!(app.file_exists(&file));
    assert!(app.file_exists(&new_file));
}

#[test]
fn space_lifecycle() {
    let app = TestApp::new();
    let group = app.add_group("work");

    let space = app.create_space(&group, "space");

    // Every space is created with the default avatar.
    assert_eq!(space.group_id, group.id);
    assert_eq!(space.avatar.id(), DEFAULT_SPACE_AVATAR_ID);
    assert_eq!(space.avatar.path(), DEFAULT_SPACE_AVATAR_PATH);
    assert_eq!(app.list_spaces(), std::slice::from_ref(&space));

    let avatar: File = app.call("gen_random_avatar", json!({ "spaceId": space.id }));
    assert!(app.file_exists(&avatar));

    let updated: OwnedSpace = app.call(
        "update_space",
        json!({ "spaceData": { "id": space.id, "name": "renamed" } }),
    );
    assert_eq!(updated.name.as_ref(), "renamed");
    assert_eq!(updated.avatar.id(), DEFAULT_SPACE_AVATAR_ID);

    let updated: OwnedSpace = app.call(
        "set_space_avatar",
        json!({ "spaceId": space.id, "avatarId": avatar.id }),
    );
    assert_eq!(updated.name.as_ref(), "renamed");
    assert_eq!(updated.avatar.id(), avatar.id.inner());
    assert_eq!(app.list_spaces(), std::slice::from_ref(&updated));

    // The space name update does not change the avatar.
    let updated: OwnedSpace = app.call(
        "update_space",
        json!({ "spaceData": { "id": space.id, "name": "renamed again" } }),
    );
    assert_eq!(updated.avatar.id(), avatar.id.inner());

    // Reset to the default avatar.
    let updated: OwnedSpace = app.call("set_space_avatar", json!({ "spaceId": space.id, "avatarId": null }));
    assert_eq!(updated.avatar.id(), DEFAULT_SPACE_AVATAR_ID);

    app.call::<()>("delete_space", json!({ "spaceData": { "id": space.id } }));
    assert!(app.list_spaces().is_empty());
}

#[test]
fn create_space_in_unknown_group_fails() {
    let app = TestApp::new();

    let error = app.call_err(
        "create_space",
        json!({ "spaceData": { "id": Uuid::new_v4(), "name": "space", "group_id": Uuid::new_v4() } }),
    );

    assert!(error.contains("sync device group not found"), "{error}");
    assert!(app.list_spaces().is_empty());
}

#[test]
fn space_avatar_must_belong_to_space() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let other_space = app.create_space(&group, "other space");
    let avatar: File = app.call("gen_random_avatar", json!({ "spaceId": other_space.id }));

    let error = app.call_err(
        "set_space_avatar",
        json!({ "spaceId": space.id, "avatarId": avatar.id }),
    );
    assert!(error.contains("space avatar file must belong to the space"), "{error}");

    let error = app.call_err(
        "set_space_avatar",
        json!({ "spaceId": space.id, "avatarId": Uuid::new_v4() }),
    );
    assert!(error.contains("space avatar file must belong to the space"), "{error}");
}

#[test]
fn file_upload_requires_space() {
    let app = TestApp::new();

    let source_dir = TempDir::new().unwrap();
    let source = source_dir.path().join("file.txt");
    std::fs::write(&source, [1]).unwrap();

    let error = block_on(app.state().file_service.add_file(Uuid::new_v4().into(), &source)).unwrap_err();

    assert!(format!("{error:?}").contains("RowNotFound"), "{error:?}");
    assert_eq!(std::fs::read_dir(app.files_path()).unwrap().count(), 0);
}

#[test]
fn file_upload_copies_file() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let source_dir = TempDir::new().unwrap();
    let source = source_dir.path().join("файл 1.txt");
    std::fs::write(&source, b"data").unwrap();

    let file = block_on(app.state().file_service.add_file(space.id, &source)).unwrap();
    // The same file can be added again.
    let same_file = block_on(app.state().file_service.add_file(space.id, &source)).unwrap();

    assert_eq!(file.name, "файл 1.txt");
    assert_ne!(file.id, same_file.id);
    assert_eq!(app.read_file(&file), b"data");
    assert_eq!(app.read_file(&same_file), b"data");
    // The original file is not moved.
    assert_eq!(std::fs::read(&source).unwrap(), b"data");
}

#[test]
fn failed_file_upload_leaves_no_files() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let source_dir = TempDir::new().unwrap();

    // Directories and missing files can not be copied.
    for source in [source_dir.path().to_owned(), source_dir.path().join("missing.txt")] {
        block_on(app.state().file_service.add_file(space.id, &source)).unwrap_err();
    }

    let space_dir = app.files_path().join("work").join(space.id.inner().to_string());
    assert!(!space_dir.exists() || std::fs::read_dir(space_dir).unwrap().count() == 0);
}

#[test]
fn note_files() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let file_1 = app.upload_file(&space, "1.txt");
    let file_2 = app.upload_file(&space, "2.txt");

    let note = app.create_note(&space, "note", &[&file_1]);
    assert_eq!(note.files.iter().map(|file| file.id).collect::<Vec<_>>(), [file_1.id]);

    // The note update changes only the note text.
    let updated: OwnedNote = app.call(
        "update_note",
        json!({ "noteData": { "id": note.id, "text": "updated" } }),
    );
    assert_eq!(updated.text.as_ref(), "updated");
    assert_eq!(updated.files, note.files);

    let updated: OwnedNote = app.call("add_note_file", json!({ "noteId": note.id, "fileId": file_2.id }));
    assert_eq!(
        updated.files.iter().map(|file| file.id).collect::<Vec<_>>(),
        [file_1.id, file_2.id]
    );
    // Attaching an already attached file changes nothing.
    let same: OwnedNote = app.call("add_note_file", json!({ "noteId": note.id, "fileId": file_2.id }));
    assert_eq!(same, updated);

    let updated: OwnedNote = app.call("remove_note_file", json!({ "noteId": note.id, "fileId": file_1.id }));
    assert_eq!(
        updated.files.iter().map(|file| file.id).collect::<Vec<_>>(),
        [file_2.id]
    );
    assert_eq!(app.list_notes(&space), [updated]);
    // The removed file is not deleted.
    assert!(app.file_exists(&file_1));

    // A removed file is never reattached.
    let error = app.call_err("add_note_file", json!({ "noteId": note.id, "fileId": file_1.id }));
    assert!(error.contains("can not be attached again"), "{error}");

    let error = app.call_err("remove_note_file", json!({ "noteId": note.id, "fileId": file_1.id }));
    assert!(error.contains("is not attached to the note"), "{error}");
}

#[test]
fn note_file_must_belong_to_note_space() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let other_space = app.create_space(&group, "other space");
    let file = app.upload_file(&other_space, "file.txt");

    let error = app.call_err(
        "create_note",
        json!({ "note": { "id": Uuid::new_v4(), "text": "note", "space_id": space.id, "files": [file] } }),
    );
    assert!(error.contains("does not belong to the note space"), "{error}");

    let file = app.upload_file(&space, "file.txt");
    app.create_note(&space, "note", &[&file]);
    let error = app.call_err(
        "create_note",
        json!({ "note": { "id": Uuid::new_v4(), "text": "note", "space_id": space.id, "files": [file] } }),
    );
    assert!(error.contains("is attached to another note"), "{error}");

    let other_note = app.create_note(&space, "other note", &[]);
    let error = app.call_err("add_note_file", json!({ "noteId": other_note.id, "fileId": file.id }));
    assert!(error.contains("is attached to another note"), "{error}");

    let other_file = app.upload_file(&other_space, "file.txt");
    let error = app.call_err(
        "add_note_file",
        json!({ "noteId": other_note.id, "fileId": other_file.id }),
    );
    assert!(error.contains("does not belong to the note space"), "{error}");

    // The failed note creation does not leave a note without files.
    assert_eq!(app.list_notes(&space).len(), 2);
}

#[test]
fn space_files_are_sorted_from_newest() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let other_space = app.create_space(&group, "other space");
    assert!(app.list_space_files(&space).is_empty());

    let file_1 = app.upload_file(&space, "1.txt");
    let file_2 = app.upload_file(&space, "2.png");
    let file_3 = app.upload_file(&space, "3.pdf");
    let other_file = app.upload_file(&other_space, "other.txt");
    // The order depends on the file creation time and not on the note creation time or the attachment order.
    let note_1 = app.create_note(&space, "1", &[&file_3]);
    let note_2 = app.create_note(&space, "2", &[&file_2, &file_1]);
    let other_note = app.create_note(&other_space, "other", &[&other_file]);

    assert_eq!(
        app.space_file_ids(&space),
        [(file_3.id, note_1.id), (file_2.id, note_2.id), (file_1.id, note_2.id)]
    );
    assert_eq!(app.space_file_ids(&other_space), [(other_file.id, other_note.id)]);

    // Files are the same as note files: with absolute paths and statuses.
    let files = app.list_space_files(&space);
    assert_eq!(files[0].file, note_1.files[0]);
    assert_eq!(files[0].file.path, app.files_path().join(&file_3.path));
    assert_eq!(files[0].file.status, FileStatus::ExistAndNotUploaded);
}

#[test]
fn space_files_are_only_attached_files() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let avatar = app.upload_file(&space, "avatar.png");
    app.call::<OwnedSpace>(
        "set_space_avatar",
        json!({ "spaceId": space.id, "avatarId": avatar.id }),
    );
    let _draft_file = app.upload_file(&space, "draft.txt");
    let kept = app.upload_file(&space, "kept.txt");
    let removed = app.upload_file(&space, "removed.txt");
    let purged = app.upload_file(&space, "purged.txt");
    let deleted_with_note = app.upload_file(&space, "deleted.txt");
    let note = app.create_note(&space, "note", &[&kept, &removed, &purged]);
    let deleted_note = app.create_note(&space, "deleted note", &[&deleted_with_note]);
    assert_eq!(app.list_space_files(&space).len(), 4);

    app.call::<OwnedNote>("remove_note_file", json!({ "noteId": note.id, "fileId": removed.id }));
    app.call::<()>("purge_file", json!({ "id": purged.id }));
    app.call::<()>("delete_note", json!({ "noteId": deleted_note.id }));

    assert_eq!(app.space_file_ids(&space), [(kept.id, note.id)]);

    // The file deleted outside the app is still listed, so the user knows about it.
    std::fs::remove_file(app.files_path().join(&kept.path)).unwrap();
    assert_eq!(
        app.list_space_files(&space)[0].file.status,
        FileStatus::NotExistAndNotUploaded
    );
}

#[test]
fn deleted_notes_are_sorted_from_newest() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let other_space = app.create_space(&group, "other space");
    let note_1 = app.create_note(&space, "1", &[]);
    let note_2 = app.create_note(&space, "2", &[]);
    let note_3 = app.create_note(&space, "3", &[]);
    let other_note = app.create_note(&other_space, "other", &[]);
    assert!(app.list_deleted_notes(&space).is_empty());

    // The order depends on the note creation time and not on the deletion time.
    for note in [&note_3, &note_1, &other_note] {
        app.call::<()>("delete_note", json!({ "noteId": note.id }));
    }

    let deleted = app.list_deleted_notes(&space);
    assert_eq!(
        deleted.iter().map(|note| note.id).collect::<Vec<_>>(),
        [note_3.id, note_1.id]
    );
    assert_eq!(deleted[0].text, note_3.text);
    assert_eq!(deleted[0].created_at, note_3.created_at);
    assert_eq!(app.list_notes(&space), [note_2]);
}

#[test]
fn deleted_note_keeps_files_until_purged() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let file = app.upload_file(&space, "file.txt");
    let removed_file = app.upload_file(&space, "removed.txt");
    let note = app.create_note(&space, "note", &[&file, &removed_file]);
    app.call::<OwnedNote>(
        "remove_note_file",
        json!({ "noteId": note.id, "fileId": removed_file.id }),
    );
    app.call::<()>("delete_note", json!({ "noteId": note.id }));

    // The file removed from the note before the note deletion is not a note file anymore.
    let deleted = app.list_deleted_notes(&space);
    assert_eq!(deleted.len(), 1);
    assert_eq!(
        deleted[0].files.iter().map(|file| file.id).collect::<Vec<_>>(),
        [file.id]
    );
    assert_eq!(deleted[0].files[0].status, FileStatus::ExistAndNotUploaded);
    assert!(app.file_exists(&file));

    app.call::<()>("purge_note", json!({ "noteId": note.id }));

    assert!(app.list_deleted_notes(&space).is_empty());
    assert!(!app.file_exists(&file));
    assert!(!app.file_exists(&removed_file));

    // The purged note does not exist anymore.
    let error = app.call_err("purge_note", json!({ "noteId": note.id }));
    assert!(error.contains("not found"), "{error}");
}

#[test]
fn deleted_note_can_not_be_changed() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let file = app.upload_file(&space, "file.txt");
    let new_file = app.upload_file(&space, "new.txt");
    let note = app.create_note(&space, "note", &[&file]);
    app.call::<()>("delete_note", json!({ "noteId": note.id }));
    let deleted = app.list_deleted_notes(&space);

    for (command, args) in [
        ("update_note", json!({ "noteData": { "id": note.id, "text": "new" } })),
        ("add_note_file", json!({ "noteId": note.id, "fileId": new_file.id })),
        ("remove_note_file", json!({ "noteId": note.id, "fileId": file.id })),
    ] {
        let error = app.call_err(command, args);
        assert!(error.contains("not found"), "{command}: {error}");
    }

    assert_eq!(app.list_deleted_notes(&space), deleted);
}

/// Returns the note version with the given text and files.
fn note_version(text: &str, files: &[&File]) -> NoteVersion {
    NoteVersion {
        text: text.to_owned().into(),
        files: files.iter().map(|&file| file.clone()).collect(),
    }
}

#[test]
fn note_history_lists_all_operations() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let file_1 = app.upload_file(&space, "1.txt");
    let file_2 = app.upload_file(&space, "2.txt");
    let note = app.create_note(&space, "first", &[&file_1]);
    app.create_note(&space, "other note", &[]);
    app.call::<OwnedNote>(
        "update_note",
        json!({ "noteData": { "id": note.id, "text": "second" } }),
    );
    let note: OwnedNote = app.call("add_note_file", json!({ "noteId": note.id, "fileId": file_2.id }));
    app.call::<OwnedNote>("remove_note_file", json!({ "noteId": note.id, "fileId": file_1.id }));
    app.call::<OwnedNote>("update_note", json!({ "noteData": { "id": note.id, "text": "third" } }));
    app.call::<()>("delete_note", json!({ "noteId": note.id }));

    // Note files have absolute paths.
    let [file_1, file_2] = note.files.as_slice() else {
        panic!("the note should have two files");
    };
    assert_eq!(
        app.note_history(note.id),
        [
            NoteOperationKind::Create(note_version("first", &[])),
            NoteOperationKind::AddFile(file_1.clone()),
            NoteOperationKind::Update(note_version("second", &[file_1])),
            NoteOperationKind::AddFile(file_2.clone()),
            NoteOperationKind::RemoveFile(file_1.clone()),
            NoteOperationKind::Update(note_version("third", &[file_2])),
            NoteOperationKind::Delete,
        ]
    );
}

#[test]
fn note_history_has_no_purged_data() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let file = app.upload_file(&space, "file.txt");
    let note = app.create_note(&space, "note", &[&file]);

    app.call::<()>("purge_file", json!({ "id": file.id }));

    assert_eq!(
        app.note_history(note.id),
        [
            NoteOperationKind::Create(note_version("note", &[])),
            NoteOperationKind::Purged,
        ]
    );

    app.call::<()>("purge_note", json!({ "noteId": note.id }));

    assert_eq!(
        app.note_history(note.id),
        [
            NoteOperationKind::Purged,
            NoteOperationKind::Purged,
            NoteOperationKind::Purge,
        ]
    );
}

#[test]
fn history_of_unknown_note_is_rejected() {
    let app = TestApp::new();

    let error = app.invoke_note_history(Uuid::new_v4().into()).unwrap_err().to_string();
    assert!(error.contains("not found"), "{error}");
}

#[test]
fn stats_of_missing_space_are_rejected() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    app.call::<()>("delete_space", json!({ "spaceData": { "id": space.id } }));

    for space_id in [space.id, Uuid::new_v4().into()] {
        for command in ["list_space_files", "list_deleted_notes"] {
            app.call_err(command, json!({ "spaceId": space_id }));
        }
    }
}

#[test]
fn purge_file() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let avatar: File = app.call("gen_random_avatar", json!({ "spaceId": space.id }));
    let space: OwnedSpace = app.call(
        "set_space_avatar",
        json!({ "spaceId": space.id, "avatarId": avatar.id }),
    );
    assert_eq!(space.avatar.id(), avatar.id.inner());

    app.call::<()>("purge_file", json!({ "id": avatar.id }));

    // Space avatar purging sets the default avatar.
    assert_eq!(app.list_spaces()[0].avatar.id(), DEFAULT_SPACE_AVATAR_ID);
    assert!(!app.file_exists(&avatar));

    let error = app.call_err("purge_file", json!({ "id": avatar.id }));
    assert!(error.contains("RowNotFound"), "{error}");
}

#[test]
fn purge_note() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let file = app.upload_file(&space, "file.txt");
    let note = app.create_note(&space, "secret", &[&file]);
    let other_note = app.create_note(&space, "note", &[]);

    app.call::<()>("purge_note", json!({ "noteId": note.id }));

    assert_eq!(app.list_notes(&space), [other_note]);
    assert!(!app.file_exists(&file));

    let error = app.call_err("purge_note", json!({ "noteId": note.id }));
    assert!(error.contains("not found"), "{error}");
}

#[test]
fn purge_space() {
    let app = TestApp::new();
    let group = app.add_group("work");
    let space = app.create_space(&group, "space");
    let other_space = app.create_space(&group, "other space");
    let file = app.upload_file(&space, "file.txt");
    app.create_note(&space, "secret", &[&file]);

    app.call::<()>("purge_space", json!({ "spaceId": space.id }));

    assert_eq!(app.list_spaces(), [other_space]);
    assert!(!app.file_exists(&file));

    let error = app.call_err("purge_space", json!({ "spaceId": space.id }));
    assert!(error.contains("not found"), "{error}");
}

#[test]
fn sync_requires_sign_in() {
    let app = TestApp::new();
    let group = app.add_group("work");

    let error = app.call_err("full_sync", json!({}));
    assert!(error.contains("user is not signed in"), "{error}");

    let error = app.call_err("sync_group", json!({ "groupId": group.id }));
    assert!(error.contains("user is not signed in"), "{error}");
}
