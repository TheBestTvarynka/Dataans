//! Synchronization tests.
//!
//! Every test spawns a real sync server (see [TestServer]) and several app instances (devices).
//! Devices change their data and synchronize it as the user does: by sending Tauri commands.
//!
//! All devices and the sync server run on the same machine, so their clocks are the same.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::event::{DATA_EVENT, DataEvent};
use common::group::Group;
use common::note::{FileId, FileStatus, NoteOperationKind, OwnedNote};
use common::space::OwnedSpace;
use dataans_crypto::{GroupKeys, MasterKey};
use serde_json::json;
use tauri::async_runtime::block_on;
use tauri::{Listener, Manager};
use uuid::Uuid;

use super::server::TestServer;
use super::{TestApp, invoke, note_version};
use crate::dataans::db::OperationDb;
use crate::window::CF_WINDOW_TITLE;

/// Device-independent space state.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct SpaceState {
    space: (Uuid, Uuid, String),
    dates: (common::CreationDate, common::UpdateDate, common::CreationDate),
    avatar_id: Uuid,
    notes: Vec<NoteState>,
}

/// Device-independent note state: file paths and statuses depend on the device.
#[derive(Debug, PartialEq, Eq)]
struct NoteState {
    id: Uuid,
    text: String,
    dates: (common::CreationDate, common::UpdateDate),
    files: Vec<(FileId, String)>,
}

impl TestApp {
    /// Returns the state of all spaces sorted by id.
    pub(super) fn data(&self) -> Vec<SpaceState> {
        let mut spaces = self
            .list_spaces()
            .into_iter()
            .map(|space| {
                let OwnedSpace {
                    id,
                    group_id,
                    name,
                    created_at,
                    updated_at,
                    avatar,
                    newest_note,
                } = space.clone();

                let mut notes = self
                    .list_notes(&space)
                    .into_iter()
                    .map(|note| {
                        let OwnedNote {
                            id,
                            text,
                            created_at,
                            updated_at,
                            space_id: _,
                            files,
                        } = note;

                        NoteState {
                            id: id.inner(),
                            text: text.as_ref().to_owned(),
                            dates: (created_at, updated_at),
                            files: files.into_iter().map(|file| (file.id, file.name)).collect(),
                        }
                    })
                    .collect::<Vec<_>>();
                notes.sort_by_key(|note| note.id);

                SpaceState {
                    space: (id.inner(), group_id.inner(), name.as_ref().to_owned()),
                    dates: (created_at, updated_at, newest_note),
                    avatar_id: avatar.id(),
                    notes,
                }
            })
            .collect::<Vec<_>>();
        spaces.sort_by_key(|space| space.space.0);

        spaces
    }

    /// Returns the group operations history: operation id and whether it is purged.
    fn history(&self, group: &Group) -> BTreeMap<Uuid, bool> {
        block_on(self.state().sync_service.operation_logger().operations(group.id))
            .unwrap()
            .into_iter()
            .map(|operation| (operation.id, operation.is_purged))
            .collect()
    }

    fn sync_err(&self) -> String {
        self.call_err("full_sync", json!({}))
    }

    fn update_note(&self, note: &OwnedNote, text: &str) -> OwnedNote {
        self.call("update_note", json!({ "noteData": { "id": note.id, "text": text } }))
    }

    fn set_group_color(&self, group: &Group, color: &str) {
        self.call::<()>("set_group_color", json!({ "groupId": group.id, "color": color }));
    }

    fn group_color(&self, group: &Group) -> String {
        self.call::<Vec<Group>>("list_groups", json!({}))
            .into_iter()
            .find(|listed| listed.id == group.id)
            .map(|listed| listed.color.to_string())
            .expect("the device has the group")
    }

    /// Records all data events emitted by the backend from now on.
    fn record_events(&self) -> Arc<Mutex<Vec<DataEvent>>> {
        let events = Arc::new(Mutex::new(Vec::new()));

        let recorded = Arc::clone(&events);
        self.webview.app_handle().listen_any(DATA_EVENT, move |event| {
            recorded
                .lock()
                .unwrap()
                .push(serde_json::from_str(event.payload()).unwrap());
        });

        events
    }
}

/// Note files as the frontend sees them after handling the data events: file path and status by file id.
///
/// The frontend updates notes and their files the same way (see `dataans/src/backend/sync/mod.rs`).
fn files_from_events(events: &[DataEvent]) -> BTreeMap<FileId, (PathBuf, FileStatus)> {
    let mut files = BTreeMap::new();

    for event in events {
        match event {
            DataEvent::NoteAdded(note) | DataEvent::NoteUpdated(note) => {
                for file in &note.files {
                    files.insert(file.id, (file.path.clone(), file.status));
                }
            }
            DataEvent::FileStatusUpdated(file_id, status) => {
                if let Some((_, file_status)) = files.get_mut(file_id) {
                    *file_status = *status;
                }
            }
            _ => {}
        }
    }

    files
}

/// Returns the group operations history stored on the sync server.
fn server_history(server: &TestServer, group: &Group) -> BTreeMap<Uuid, bool> {
    server.operations(group.id.inner()).into_iter().collect()
}

/// Checks that all devices and the sync server have the same group operations history,
/// and all devices have the same data.
fn assert_converged(server: &TestServer, group: &Group, devices: &[&TestApp]) {
    let server_history = server_history(server, group);
    let data = devices[0].data();

    for device in devices {
        assert_eq!(device.history(group), server_history);
        assert_eq!(device.data(), data);
    }
}

/// Signs in two devices: the first one has the `group`, and the second one joins it.
fn two_devices(server: &TestServer) -> (TestApp, TestApp, Group) {
    let a = TestApp::new();
    let b = TestApp::new();
    a.sign_in(server);
    b.sign_in(server);

    let group = a.add_group("shared");
    a.sync();
    b.join_group(&a, &group);
    b.sync();

    (a, b, group)
}

#[test]
fn joined_device_downloads_group_data() {
    let server = TestServer::spawn();
    let a = TestApp::new();
    a.sign_in(&server);
    let group = a.add_group("shared");
    let space = a.create_space(&group, "space");
    let file = a.upload_file_with(&space, "hello.txt", b"hello");
    let note = a.create_note(&space, "note", &[&file]);
    let avatar: common::note::File = a.call("gen_random_avatar", json!({ "spaceId": space.id }));
    a.call::<OwnedSpace>(
        "set_space_avatar",
        json!({ "spaceId": space.id, "avatarId": avatar.id }),
    );

    // The first sync registers the group and uploads all its data.
    a.sync();
    assert_eq!(server_history(&server, &group), a.history(&group));
    assert!(server.file_exists(group.id.inner(), file.id.inner()));
    assert!(server.file_exists(group.id.inner(), avatar.id.inner()));

    let b = TestApp::new();
    b.sign_in(&server);
    let joined = b.join_group(&a, &group);
    assert_eq!(joined.id, group.id);
    assert_eq!(joined.name, group.name);
    b.sync();

    assert_converged(&server, &group, &[&a, &b]);
    assert_eq!(b.data()[0].notes[0].id, note.id.inner());
    assert_eq!(b.read_file(&file), b"hello");
    assert_eq!(b.read_file(&avatar), a.read_file(&avatar));

    // Nothing changes when there is nothing to synchronize.
    let history = server_history(&server, &group);
    a.sync();
    b.sync();
    assert_eq!(server_history(&server, &group), history);
    assert_converged(&server, &group, &[&a, &b]);
}

#[test]
fn offline_changes_are_merged() {
    let server = TestServer::spawn();
    let (a, b, group) = two_devices(&server);
    let space = a.create_space(&group, "space");
    a.sync();
    b.sync();

    // Both devices change the data without synchronization.
    let a_file = a.upload_file_with(&space, "a.txt", b"a");
    a.create_note(&space, "from a", &[&a_file]);
    let b_space = b.create_space(&group, "space from b");
    let b_file = b.upload_file_with(&b_space, "b.txt", b"b");
    b.create_note(&b_space, "from b", &[&b_file]);
    b.create_note(&space, "from b in a's space", &[]);

    a.sync();
    b.sync();
    a.sync();

    assert_converged(&server, &group, &[&a, &b]);
    assert_eq!(a.data().len(), 2);
    assert_eq!(a.read_file(&b_file), b"b");
    assert_eq!(b.read_file(&a_file), b"a");
}

#[test]
fn group_color_is_synchronized() {
    let server = TestServer::spawn();
    let a = TestApp::new();
    a.sign_in(&server);
    let group = a.add_group("shared");
    a.set_group_color(&group, "#111111");
    a.sync();

    // The color is changed before the device joins the group.
    let b = TestApp::new();
    b.sign_in(&server);
    b.join_group(&a, &group);
    let events = b.record_events();
    b.sync();
    assert_converged(&server, &group, &[&a, &b]);
    assert_eq!(b.group_color(&group), "#111111");
    // The frontend updates the group by the event.
    assert!(events.lock().unwrap().iter().any(|event| matches!(
        event,
        DataEvent::GroupUpdated(updated) if updated.id == group.id && updated.color.as_ref() == "#111111"
    )));

    // Both devices change the color without synchronization: the latest change wins.
    b.set_group_color(&group, "#222222");
    a.set_group_color(&group, "#333333");
    b.sync();
    a.sync();
    b.sync();

    assert_converged(&server, &group, &[&a, &b]);
    assert_eq!(a.group_color(&group), "#333333");
    assert_eq!(b.group_color(&group), "#333333");
}

#[test]
fn last_write_wins() {
    let server = TestServer::spawn();
    let (a, b, group) = two_devices(&server);
    let space = a.create_space(&group, "space");
    let first = a.create_note(&space, "first", &[]);
    let second = a.create_note(&space, "second", &[]);
    a.sync();
    b.sync();

    // The first note: the latest update is synchronized last.
    a.update_note(&first, "first: a");
    b.update_note(&first, "first: b");
    // The second note: the latest update is synchronized first.
    b.update_note(&second, "second: b");
    a.update_note(&second, "second: a");

    a.sync();
    b.sync();
    a.sync();

    assert_converged(&server, &group, &[&a, &b]);
    let notes = a.list_notes(&space);
    let text = |id| {
        notes
            .iter()
            .find(|note| note.id == id)
            .map(|note| note.text.as_ref().to_owned())
            .unwrap()
    };
    assert_eq!(text(first.id), "first: b");
    assert_eq!(text(second.id), "second: a");

    // The overwritten text is available in the note history on every device.
    for device in [&a, &b] {
        assert_eq!(
            device.note_history(first.id),
            [
                NoteOperationKind::Create(note_version("first", &[])),
                NoteOperationKind::Update(note_version("first: a", &[])),
                NoteOperationKind::Update(note_version("first: b", &[])),
            ]
        );
    }
}

#[test]
fn deletions_are_synchronized() {
    let server = TestServer::spawn();
    let (a, b, group) = two_devices(&server);
    let space = a.create_space(&group, "space");
    let other_space = a.create_space(&group, "other space");
    let file = a.upload_file(&space, "file.txt");
    let note = a.create_note(&space, "note", &[&file]);
    a.create_note(&other_space, "other note", &[]);
    a.sync();
    b.sync();

    b.call::<OwnedNote>("remove_note_file", json!({ "noteId": note.id, "fileId": file.id }));
    b.call::<()>("delete_note", json!({ "noteId": note.id }));
    b.call::<()>("delete_space", json!({ "spaceData": { "id": other_space.id } }));
    b.sync();
    a.sync();

    assert_converged(&server, &group, &[&a, &b]);
    assert_eq!(a.list_spaces().len(), 1);
    assert!(a.list_notes(&space).is_empty());
}

#[test]
fn same_change_on_two_devices() {
    let server = TestServer::spawn();
    let (a, b, group) = two_devices(&server);
    let space = a.create_space(&group, "space");
    let note = a.create_note(&space, "note", &[]);
    a.sync();
    b.sync();

    // Operations with the same body are different operations: both of them are synchronized.
    a.call::<()>("delete_note", json!({ "noteId": note.id }));
    b.call::<()>("delete_note", json!({ "noteId": note.id }));
    a.sync();
    b.sync();
    a.sync();

    assert_converged(&server, &group, &[&a, &b]);
    let history = server_history(&server, &group);
    assert_eq!(history.len(), 4);
}

#[test]
fn purged_note_is_purged_everywhere() {
    let server = TestServer::spawn();
    let (a, b, group) = two_devices(&server);
    let space = a.create_space(&group, "space");
    let file = a.upload_file_with(&space, "secret.txt", b"secret");
    let note = a.create_note(&space, "secret", &[&file]);
    a.update_note(&note, "secret: updated");
    a.create_note(&space, "public", &[]);
    a.sync();
    b.sync();
    assert!(b.file_exists(&file));

    a.call::<()>("purge_note", json!({ "noteId": note.id }));
    a.sync();

    // The note operations are purged on the sync server, and the note file is deleted.
    let history = server_history(&server, &group);
    assert_eq!(history, a.history(&group));
    assert!(!server.file_exists(group.id.inner(), file.id.inner()));

    b.sync();
    b.sync();
    a.sync();

    assert_converged(&server, &group, &[&a, &b]);
    assert!(!b.file_exists(&file));
    assert_eq!(b.list_notes(&space).len(), 1);
    // CreateSpace, CreateFile, CreateNote, AddNoteFile, UpdateNote, CreateNote, PurgeNote.
    assert_eq!(history.len(), 7);
    assert_eq!(history.values().filter(|is_purged| **is_purged).count(), 4);
}

#[test]
fn offline_changes_of_purged_space_are_purged() {
    let server = TestServer::spawn();
    let (a, b, group) = two_devices(&server);
    let space = a.create_space(&group, "space");
    let kept_space = a.create_space(&group, "kept space");
    let note = a.create_note(&space, "note", &[]);
    a.sync();
    b.sync();

    // The second device changes the space before it learns about the purging.
    b.update_note(&note, "updated");
    let file = b.upload_file_with(&space, "file.txt", b"file");
    let new_note = b.create_note(&space, "new note", &[&file]);
    b.update_note(&new_note, "new note: updated");
    b.create_note(&kept_space, "kept note", &[]);

    a.call::<()>("purge_space", json!({ "spaceId": space.id }));
    a.sync();

    // The second device uploads its changes and purges them locally at the same time.
    b.sync();
    assert_eq!(b.list_spaces().len(), 1);
    assert!(!b.file_exists(&file));
    assert!(!server.file_exists(group.id.inner(), file.id.inner()));

    // The first device receives operations of the purged space and purges them too.
    a.sync();
    b.sync();
    a.sync();

    assert_converged(&server, &group, &[&a, &b]);
    assert_eq!(a.list_spaces().len(), 1);
    assert_eq!(a.list_notes(&kept_space).len(), 1);
    // Only the purge operation and the kept space operations are not purged.
    assert_eq!(
        server_history(&server, &group)
            .values()
            .filter(|is_purged| !**is_purged)
            .count(),
        3
    );
}

#[test]
fn data_purged_before_sync_is_never_uploaded() {
    let server = TestServer::spawn();
    let a = TestApp::new();
    a.sign_in(&server);
    let group = a.add_group("shared");
    let space = a.create_space(&group, "space");
    let file = a.upload_file(&space, "secret.txt");
    let note = a.create_note(&space, "secret", &[&file]);
    a.call::<()>("purge_note", json!({ "noteId": note.id }));

    a.sync();

    // The purged operations are uploaded as stubs.
    let history = server_history(&server, &group);
    assert_eq!(history, a.history(&group));
    assert_eq!(history.values().filter(|is_purged| **is_purged).count(), 3);
    assert!(!server.file_exists(group.id.inner(), file.id.inner()));

    let b = TestApp::new();
    b.sign_in(&server);
    b.join_group(&a, &group);
    b.sync();

    assert_converged(&server, &group, &[&a, &b]);
    assert!(b.list_notes(&space).is_empty());
}

#[test]
fn groups_are_synchronized_independently() {
    let server = TestServer::spawn();
    let a = TestApp::new();
    a.sign_in(&server);
    let work = a.add_group("work");
    let personal = a.add_group("personal");
    let work_space = a.create_space(&work, "work space");
    let personal_space = a.create_space(&personal, "personal space");

    // Only one group is synchronized.
    a.sync_group(&personal);
    assert_eq!(server_history(&server, &personal).len(), 1);
    assert!(server_history(&server, &work).is_empty());

    a.sync();
    assert_eq!(server_history(&server, &work).len(), 1);

    // The second device joins only one group and does not receive other groups data.
    let b = TestApp::new();
    b.sign_in(&server);
    b.join_group(&a, &personal);
    b.sync();
    assert_converged(&server, &personal, &[&b]);
    assert_eq!(
        b.list_spaces().into_iter().map(|space| space.id).collect::<Vec<_>>(),
        [personal_space.id]
    );

    a.create_note(&work_space, "work note", &[]);
    a.create_note(&personal_space, "personal note", &[]);
    a.sync();
    b.sync();

    assert_eq!(a.history(&personal), b.history(&personal));
    assert!(b.history(&work).is_empty());
    assert_eq!(b.list_notes(&personal_space).len(), 1);
}

#[test]
fn group_name_collision_fails_only_this_group() {
    let server = TestServer::spawn();
    let a = TestApp::new();
    a.sign_in(&server);
    a.add_group("shared");
    a.sync();

    // Another device created a group with the same name independently.
    let b = TestApp::new();
    b.sign_in(&server);
    let duplicate = b.add_group("shared");
    let other = b.add_group("other");
    b.create_space(&duplicate, "space");
    b.create_space(&other, "space");

    let error = b.sync_err();
    assert!(error.contains("'shared'"), "{error}");
    assert!(error.contains("must be renamed"), "{error}");
    assert!(!error.contains("'other'"), "{error}");

    // The other group is synchronized.
    assert_eq!(server_history(&server, &other).len(), 1);
    assert!(server_history(&server, &duplicate).is_empty());
}

#[test]
fn join_group_with_invalid_credentials_fails() {
    let server = TestServer::spawn();
    let a = TestApp::new();
    a.sign_in(&server);
    let group = a.add_group("shared");
    a.sync();

    let b = TestApp::new();
    b.sign_in(&server);
    let state = b.state();
    let client = state.web_service.client().unwrap();

    let wrong_key = MasterKey::from_slice(&[7; 32]).unwrap();
    let error = block_on(
        state
            .group_service
            .join_group_with_key(&client, group.name.clone(), wrong_key),
    )
    .unwrap_err();
    assert_eq!(error.to_string(), "invalid group name or password");

    // The group is not registered on the sync server.
    let error = block_on(state.group_service.join_group_with_key(
        &client,
        "unknown".to_owned().into(),
        MasterKey::from_slice(&[7; 32]).unwrap(),
    ))
    .unwrap_err();
    assert_eq!(error.to_string(), "invalid group name or password");

    // The device cannot join the same group twice.
    b.join_group(&a, &group);
    let master_key = block_on(a.state().group_service.master_key(group.id));
    let error = block_on(
        state
            .group_service
            .join_group_with_key(&client, group.name.clone(), master_key),
    )
    .unwrap_err();
    assert_eq!(error.to_string(), "the device is already in the group");
}

#[test]
fn deleted_group_is_not_synchronized() {
    let server = TestServer::spawn();
    let a = TestApp::new();
    a.sign_in(&server);
    let group = a.add_group("shared");
    a.create_space(&group, "space");
    a.sync();

    // Another device purges the group on the sync server.
    let client = a.state().web_service.client().unwrap();
    let master_key = block_on(a.state().group_service.master_key(group.id));
    let keys = std::sync::Arc::new(GroupKeys::from_master_key(group.name.as_ref(), &master_key));
    block_on(async { client.join_group(keys).await.unwrap().delete().await.unwrap() });

    let error = a.sync_err();
    assert!(error.contains("deleted on the sync server"), "{error}");
    // The local data is kept.
    assert_eq!(a.list_spaces().len(), 1);
}

#[test]
fn delete_group_purges_it_on_sync_server() {
    let server = TestServer::spawn();
    let (a, b, group) = two_devices(&server);
    let space = a.create_space(&group, "space");
    let file = a.upload_file(&space, "file.txt");
    a.create_note(&space, "note", &[&file]);
    a.sync();
    b.sync();

    a.call::<()>("delete_group", json!({ "groupId": group.id }));

    assert!(a.call::<Vec<Group>>("list_groups", json!({})).is_empty());
    assert!(a.list_spaces().is_empty());
    assert!(!a.file_exists(&file));

    // Other devices can not synchronize the deleted group, but keep their local data.
    let error = b.sync_err();
    assert!(error.contains("deleted on the sync server"), "{error}");
    assert_eq!(b.list_spaces().len(), 1);
    assert!(!server.file_exists(group.id.inner(), file.id.inner()));

    // The group is already deleted on the sync server, so another device only removes it locally.
    b.call::<()>("delete_group", json!({ "groupId": group.id }));
    assert!(b.call::<Vec<Group>>("list_groups", json!({})).is_empty());
}

#[test]
fn delete_unsynchronized_group_removes_it_locally() {
    let server = TestServer::spawn();
    let a = TestApp::new();
    a.sign_in(&server);
    let group = a.add_group("local");
    a.create_space(&group, "space");

    a.call::<()>("delete_group", json!({ "groupId": group.id }));

    assert!(a.call::<Vec<Group>>("list_groups", json!({})).is_empty());
    assert!(a.list_spaces().is_empty());
}

#[test]
fn long_history_is_synchronized() {
    let server = TestServer::spawn();
    let (a, b, group) = two_devices(&server);
    let space = a.create_space(&group, "space");

    // More operations than one upload request holds, and operations larger than one upload request size.
    for index in 0..300 {
        a.create_note(&space, &format!("note {index}"), &[]);
    }
    for index in 0..3 {
        a.create_note(&space, &format!("{index}: {}", "large ".repeat(10_000)), &[]);
    }
    a.sync();
    b.sync();
    assert_converged(&server, &group, &[&a, &b]);

    // Both devices continue changing the data: only the last blocks differ.
    let notes = a.list_notes(&space);
    a.update_note(&notes[0], "updated by a");
    b.update_note(&notes[100], "updated by b");
    b.create_note(&space, "new note", &[]);
    a.sync();
    b.sync();
    a.sync();

    assert_converged(&server, &group, &[&a, &b]);
    assert_eq!(b.list_notes(&space).len(), 304);
}

#[test]
fn sync_is_retried_after_sign_in() {
    let server = TestServer::spawn();
    let a = TestApp::new();
    a.sign_in_with(&server, server.expired_auth_token());
    let group = a.add_group("shared");
    a.create_space(&group, "space");

    std::thread::scope(|scope| {
        let webview = a.webview.clone();
        let sync = scope.spawn(move || invoke(&webview, "full_sync", json!({})));

        // The expired session opens the sign-in window.
        let window = (0..100)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(50));
                a.webview.get_webview_window(CF_WINDOW_TITLE)
            })
            .expect("sign-in window is not opened");

        // The `sign_in` command saves the new profile and closes the sign-in window.
        a.sign_in(&server);
        window.destroy().unwrap();

        sync.join().unwrap().unwrap();
    });

    assert_eq!(server_history(&server, &group), a.history(&group));
}

/// Note events emitted during the synchronization contain the same files as the reloaded notes.
#[test]
fn note_events_have_actual_file_statuses() {
    let server = TestServer::spawn();
    let (a, b, group) = two_devices(&server);
    let space = a.create_space(&group, "space");
    let downloaded = a.upload_file(&space, "downloaded.txt");
    let note = a.create_note(&space, "note", &[&downloaded]);
    a.sync();
    b.sync();
    assert!(b.file_exists(&downloaded));

    // The note is changed on another device: a new file is attached, and the note text is updated.
    let new = a.upload_file(&space, "new.txt");
    a.call::<OwnedNote>("add_note_file", json!({ "noteId": note.id, "fileId": new.id }));
    a.update_note(&note, "updated");
    a.sync();

    let events = b.record_events();
    b.sync();

    let notes = b.list_notes(&space);
    let expected = notes[0]
        .files
        .iter()
        .map(|file| (file.id, (file.path.clone(), file.status)))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(expected.len(), 2);
    assert!(
        expected
            .values()
            .all(|(_, status)| *status == FileStatus::ExistAndUploaded)
    );
    assert_eq!(files_from_events(&events.lock().unwrap()), expected);
}

#[test]
fn space_stats_are_synchronized() {
    let server = TestServer::spawn();
    let (a, b, group) = two_devices(&server);
    let space = a.create_space(&group, "space");
    let file_1 = a.upload_file_with(&space, "1.txt", b"1");
    let file_2 = a.upload_file_with(&space, "2.txt", b"2");
    let note = a.create_note(&space, "note", &[&file_1]);
    let deleted_note = a.create_note(&space, "deleted note", &[&file_2]);
    a.sync();
    b.sync();
    assert_eq!(b.space_file_ids(&space), a.space_file_ids(&space));
    assert_eq!(b.list_space_files(&space).len(), 2);

    // The deleted note keeps its files on both devices.
    a.call::<()>("delete_note", json!({ "noteId": deleted_note.id }));
    a.sync();
    b.sync();
    for device in [&a, &b] {
        assert_eq!(device.space_file_ids(&space), [(file_1.id, note.id)]);

        let deleted = device.list_deleted_notes(&space);
        assert_eq!(
            deleted.iter().map(|note| note.id).collect::<Vec<_>>(),
            [deleted_note.id]
        );
        assert_eq!(deleted[0].files[0].id, file_2.id);
        assert_eq!(device.read_file(&file_2), b"2");
    }

    // The frontend updates the list of deleted notes by the event.
    let events = b.record_events();
    a.call::<()>("purge_note", json!({ "noteId": deleted_note.id }));
    a.sync();
    b.sync();
    assert!(
        events
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event, DataEvent::NoteDeleted { note_id, .. } if *note_id == deleted_note.id))
    );
    assert!(b.list_deleted_notes(&space).is_empty());
    assert!(!b.file_exists(&file_2));
    assert_converged(&server, &group, &[&a, &b]);
}
