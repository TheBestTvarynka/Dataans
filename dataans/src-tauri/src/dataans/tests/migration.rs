//! Legacy data migration tests.
//!
//! Every test fills legacy tables as the app did before sync device groups: it records operations and changes tables.

#![allow(deprecated)]

use common::migration::{LegacySpaceAction, MigrationReport, MigrationStatus};
use dataans_crypto::legacy::LegacyEncryptionKey;
use sqlx::SqlitePool;
use time::{Duration, OffsetDateTime};

use super::*;
use crate::dataans::db::{Operation, OperationDb, StoredOperation};
use crate::window::MIGRATION_WINDOW_TITLE;

const SECRET_KEY: [u8; 32] = [9; 32];

/// The app with legacy data.
struct LegacyApp {
    app: TestApp,
    webview: WebviewWindow<MockRuntime>,
    pool: SqlitePool,
    /// The creation time of the next operation.
    now: OffsetDateTime,
}

impl LegacyApp {
    fn new() -> Self {
        let app = TestApp::new();
        // The `migration` capability allows migration commands only for the migration window.
        let webview = WebviewWindowBuilder::new(&app._app, MIGRATION_WINDOW_TITLE, Default::default())
            .build()
            .unwrap();
        let db = app.app_data.path().join("db").join("dataans.sqlite");
        let pool = block_on(SqlitePool::connect(&format!("sqlite://{}", db.display()))).unwrap();

        Self {
            app,
            webview,
            pool,
            // Nanoseconds are truncated by the migration.
            now: OffsetDateTime::from_unix_timestamp_nanos(1_750_000_000_123_456_789).unwrap(),
        }
    }

    fn call<T: DeserializeOwned>(&self, command: &str, args: Value) -> T {
        match invoke(&self.webview, command, args) {
            Ok(value) => serde_json::from_value(value).unwrap(),
            Err(error) => panic!("command `{command}` failed: {error}"),
        }
    }

    fn call_err(&self, command: &str, args: Value) -> String {
        match invoke(&self.webview, command, args) {
            Ok(value) => panic!("command `{command}` should fail, but returned: {value}"),
            Err(error) => error.to_string(),
        }
    }

    fn status(&self) -> Option<MigrationStatus> {
        self.call("migration_status", json!({}))
    }

    fn set_action(&self, spaces: &[Uuid], action: Option<LegacySpaceAction>) {
        self.call::<()>(
            "set_legacy_space_actions",
            json!({ "spaceIds": spaces, "action": action }),
        );
    }

    fn move_to(&self, spaces: &[Uuid], group: &Group) {
        self.set_action(spaces, Some(LegacySpaceAction::MoveToGroup(group.id)));
    }

    fn migrate(&self) -> MigrationReport {
        self.call("migrate_legacy_data", json!({}))
    }

    fn operations(&self, group: &Group) -> Vec<StoredOperation> {
        block_on(self.app.state().sync_service.operation_logger().operations(group.id)).unwrap()
    }

    fn execute(&self, query: &'static str, ids: &[Uuid], text: &[&str]) {
        let mut query = sqlx::query(query);
        for id in ids {
            query = query.bind(*id);
        }
        for text in text {
            query = query.bind((*text).to_owned());
        }
        block_on(query.bind(self.now).execute(&self.pool)).unwrap();
    }

    /// Records the legacy operation. Returns its id and creation time.
    fn log(&mut self, operation: Value) -> (Uuid, OffsetDateTime) {
        self.now += Duration::seconds(1);
        let id = Uuid::new_v4();
        self.execute(
            "INSERT INTO legacy_operations (id, operation, created_at) VALUES (?1, ?2, ?3)",
            &[id],
            &[&operation.to_string()],
        );

        (id, self.now)
    }

    fn time(&self) -> String {
        self.now.format(&time::format_description::well_known::Rfc3339).unwrap()
    }

    /// Adds the file without writing it to the disk.
    fn add_missing_file(&mut self, id: Uuid, path: &str) {
        let time = self.time();
        self.log(json!({ "CreateFile": {
            "id": id, "name": path, "path": path, "created_at": time, "updated_at": time, "is_deleted": false,
        }}));
        self.execute(
            "INSERT INTO legacy_files (id, name, path, created_at, updated_at) VALUES (?1, ?2, ?2, ?3, ?3)",
            &[id],
            &[path],
        );
    }

    fn add_file(&mut self, name: &str) -> (Uuid, String) {
        let id = Uuid::new_v4();
        let path = format!("{id}{name}");
        self.add_missing_file(id, &path);
        std::fs::write(self.app.files_path().join(&path), id.as_bytes()).unwrap();

        (id, path)
    }

    fn space(&self, id: Uuid, name: &str, avatar_id: Uuid) -> Value {
        let time = self.time();
        json!({
            "id": id, "name": name, "avatar_id": avatar_id,
            "created_at": time, "updated_at": time, "is_deleted": false,
        })
    }

    fn add_space_with(&mut self, name: &str, avatar_id: Uuid) -> Uuid {
        let id = Uuid::new_v4();
        let space = self.space(id, name, avatar_id);
        self.log(json!({ "CreateSpace": space }));
        self.execute(
            "INSERT INTO legacy_spaces (id, avatar_id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            &[id, avatar_id],
            &[name],
        );

        id
    }

    /// Adds the space with the default avatar. Such spaces had their own file records without a real file.
    fn add_space(&mut self, name: &str) -> Uuid {
        let avatar_id = Uuid::new_v4();
        self.add_missing_file(avatar_id, "/public/default_space_avatar.png");

        self.add_space_with(name, avatar_id)
    }

    fn update_space(&mut self, id: Uuid, name: &str, avatar_id: Uuid) -> (Uuid, OffsetDateTime) {
        let space = self.space(id, name, avatar_id);
        self.log(json!({ "UpdateSpace": space }))
    }

    fn note(&self, id: Uuid, space_id: Uuid, text: &str) -> Value {
        let time = self.time();
        json!({
            "id": id, "space_id": space_id, "text": text,
            "created_at": time, "updated_at": time, "is_deleted": false,
        })
    }

    fn add_note(&mut self, space_id: Uuid, text: &str, files: &[Uuid]) -> Uuid {
        let id = Uuid::new_v4();
        let note = self.note(id, space_id, text);
        self.log(json!({ "CreateNote": note }));
        self.execute(
            "INSERT INTO legacy_notes (id, space_id, text, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            &[id, space_id],
            &[text],
        );
        self.set_note_files(id, files);

        id
    }

    fn update_note(&mut self, id: Uuid, space_id: Uuid, text: &str) -> (Uuid, OffsetDateTime) {
        let note = self.note(id, space_id, text);
        self.log(json!({ "UpdateNote": note }))
    }

    fn set_note_files(&mut self, note_id: Uuid, files: &[Uuid]) {
        self.log(json!({ "SetNoteFiles": [note_id, files] }));
    }

    fn space_notes(&self, space_id: Uuid) -> Vec<OwnedNote> {
        self.app.call("list_notes", json!({ "spaceId": space_id }))
    }

    fn list_files(&self) -> Vec<String> {
        let mut files = std::fs::read_dir(self.app.files_path())
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_type().unwrap().is_file())
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect::<Vec<_>>();
        files.sort();

        files
    }
}

/// Truncates the time to the sync server precision.
fn micros(time: OffsetDateTime) -> OffsetDateTime {
    time.replace_microsecond(time.microsecond()).unwrap()
}

#[test]
fn nothing_to_migrate_in_new_installation() {
    let app = LegacyApp::new();

    assert_eq!(app.status(), None);
    let error = app.call_err("migrate_legacy_data", json!({}));
    assert!(error.contains("no legacy data"), "{error}");
}

#[test]
fn status_lists_legacy_spaces() {
    let mut app = LegacyApp::new();
    let (avatar, avatar_path) = app.add_file(".png");
    let work = app.add_space_with("work", avatar);
    let deleted = app.add_space("deleted");
    let (attached, _) = app.add_file("_a.txt");
    let (_, image_path) = app.add_file(".png");
    app.add_file("_unused.txt");
    app.add_note(work, &format!("![]({image_path})"), &[attached]);
    app.add_note(deleted, &format!("![]({image_path})"), &[]);
    app.log(json!({ "DeleteSpace": deleted }));
    app.execute(
        "UPDATE legacy_spaces SET is_deleted = TRUE, updated_at = ?2 WHERE id = ?1",
        &[deleted],
        &[],
    );
    let group = app.app.add_group("group");

    app.move_to(&[work], &group);
    let status = app.status().unwrap();

    assert_eq!(status.unused_files, 1);
    assert!(!status.is_started);
    let [first, second] = status.spaces.as_slice() else {
        panic!("two spaces are expected: {status:?}");
    };
    assert_eq!((first.id.inner(), first.name.as_ref()), (work, "work"));
    assert_eq!((first.notes, first.files, first.is_deleted), (1, 3, false));
    assert_eq!((first.avatar.id(), first.avatar.path()), (avatar, avatar_path.as_str()));
    assert_eq!(first.action, Some(LegacySpaceAction::MoveToGroup(group.id)));
    assert_eq!((second.id.inner(), second.is_deleted), (deleted, true));
    assert_eq!((second.files, second.action), (1, None));
    assert_eq!(second.avatar.id(), DEFAULT_SPACE_AVATAR_ID);

    // The choice can be cleared.
    app.set_action(&[work], None);
    assert_eq!(app.status().unwrap().spaces[0].action, None);
}

#[test]
fn migration_requires_valid_actions() {
    let mut app = LegacyApp::new();
    let space = app.add_space("space");
    app.add_space("other");
    let group = app.app.add_group("group");

    let error = app.call_err(
        "set_legacy_space_actions",
        json!({ "spaceIds": [space], "action": { "MoveToGroup": Uuid::new_v4() } }),
    );
    assert!(error.contains("does not exist"), "{error}");
    let error = app.call_err(
        "set_legacy_space_actions",
        json!({ "spaceIds": [Uuid::new_v4()], "action": "Delete" }),
    );
    assert!(error.contains("does not exist"), "{error}");

    app.move_to(&[space], &group);
    let error = app.call_err("migrate_legacy_data", json!({}));
    assert!(error.contains("1 spaces left"), "{error}");
    assert!(!app.status().unwrap().is_started);

    // The choice is forgotten together with the group.
    app.app.call::<()>("leave_group", json!({ "groupId": group.id }));
    assert_eq!(app.status().unwrap().spaces[0].action, None);
}

#[test]
fn converts_operations_and_files() {
    let mut app = LegacyApp::new();
    let (avatar, avatar_path) = app.add_file(".png");
    let work = app.add_space_with("work", avatar);
    let personal = app.add_space("personal");
    let trash = app.add_space("trash");
    let (attached, _) = app.add_file("_a b.txt");
    let (removed, _) = app.add_file("_removed.txt");
    let (image, image_path) = app.add_file(".png");
    let (trash_file, _) = app.add_file("_trash.txt");
    app.add_file("_unused.txt");
    app.add_note(trash, "trash", &[trash_file]);

    let text = format!("before ![=20%]({image_path}) after");
    let note = app.add_note(work, &text, &[attached, removed]);
    app.set_note_files(note, &[attached]);
    // The same image in another space.
    let copy_note = app.add_note(personal, &text, &[]);
    let (update_id, update_time) = app.update_note(note, work, &format!("updated {text}"));
    let (rename_id, rename_time) = app.update_space(work, "renamed", avatar);
    let deleted_note = app.add_note(work, "deleted", &[]);
    app.log(json!({ "DeleteNote": deleted_note }));

    let work_group = app.app.add_group("Work");
    let personal_group = app.app.add_group("Personal");
    app.move_to(&[work], &work_group);
    app.move_to(&[personal], &personal_group);
    app.set_action(&[trash], Some(LegacySpaceAction::Delete));

    let report = app.migrate();

    // The avatar, two attached files, the image, and its copy.
    assert_eq!((report.files, report.missing_files), (5, 0));
    assert_eq!(app.status(), None);
    assert!(
        app.app
            .app_data
            .path()
            .join("backups/dataans.before-groups.sqlite")
            .exists()
    );

    let spaces = app.app.list_spaces();
    assert_eq!(spaces.len(), 2);
    let space = spaces.iter().find(|space| space.id.inner() == work).unwrap();
    assert_eq!((space.name.as_ref(), space.group_id), ("renamed", work_group.id));
    assert_eq!(
        (space.avatar.id(), space.avatar.path()),
        (avatar, format!("Work/{work}/{avatar_path}").as_str())
    );
    let space = spaces.iter().find(|space| space.id.inner() == personal).unwrap();
    assert_eq!(space.group_id, personal_group.id);
    assert_eq!(space.avatar.id(), DEFAULT_SPACE_AVATAR_ID);

    let [work_note] = app.space_notes(work).try_into().unwrap();
    assert_eq!(work_note.text.as_ref(), format!("updated {text}"));
    let mut files = work_note.files.clone();
    files.sort_by_key(|file| file.id != attached.into());
    let [attached_file, image_file] = files.as_slice() else {
        panic!("two files are expected: {files:?}");
    };
    assert_eq!(attached_file.id, attached.into());
    assert!(attached_file.path.ends_with(format!("Work/{work}/{attached}_a b.txt")));
    assert_eq!(app.app.read_file(attached_file), attached.as_bytes());
    // The pasted image stays where it was.
    assert_eq!(image_file.id, image.into());
    assert_eq!(image_file.path, app.app.files_path().join(&image_path));

    // The second note has its own copy of the image.
    let [personal_note] = app.space_notes(personal).try_into().unwrap();
    assert_eq!(personal_note.id.inner(), copy_note);
    let [copy] = personal_note.files.as_slice() else {
        panic!("one file is expected: {personal_note:?}");
    };
    assert_ne!(copy.id, image.into());
    assert_eq!(app.app.read_file(copy), image.as_bytes());
    let copy_id = Uuid::from(copy.id);
    assert_eq!(
        personal_note.text.as_ref(),
        format!("before ![=20%](<Personal/{personal}/{copy_id}.png>) after")
    );

    // Old files, unused files, and files of deleted spaces are removed.
    assert_eq!(app.list_files(), [image_path]);

    let operations = app.operations(&work_group);
    assert!(
        operations
            .windows(2)
            .all(|pair| pair[0].created_at < pair[1].created_at)
    );
    let names = operations
        .iter()
        .map(|operation| operation.operation.as_ref().unwrap().name().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            // The avatar is created before the space in the old history.
            "CreateSpace",
            "CreateFile",
            "SetSpaceAvatar",
            "CreateFile",
            "CreateFile",
            "CreateFile",
            "CreateNote",
            "AddNoteFile",
            "AddNoteFile",
            "AddNoteFile",
            "RemoveNoteFile",
            "UpdateNote",
            "UpdateSpace",
            "CreateNote",
            "DeleteNote",
        ]
    );
    // Original ids and times are kept.
    for (id, time) in [(update_id, update_time), (rename_id, rename_time)] {
        let operation = operations.iter().find(|operation| operation.id == id).unwrap();
        assert_eq!(operation.created_at, micros(time));
    }
}

#[test]
fn reattached_file_is_kept() {
    let mut app = LegacyApp::new();
    let space = app.add_space("space");
    let (file, _) = app.add_file("_file.txt");
    let note = app.add_note(space, "note", &[file]);
    app.set_note_files(note, &[]);
    app.set_note_files(note, &[file]);
    let group = app.app.add_group("group");
    app.move_to(&[space], &group);

    app.migrate();

    let [note] = app.space_notes(space).try_into().unwrap();
    assert_eq!(note.files.len(), 1);
}

#[test]
fn space_avatar_changes_are_split() {
    let mut app = LegacyApp::new();
    let space = app.add_space("space");
    let (avatar, _) = app.add_file(".png");
    app.update_space(space, "space", avatar);
    let (id, _) = app.update_space(space, "renamed", avatar);
    let group = app.app.add_group("group");
    app.move_to(&[space], &group);

    app.migrate();

    let operations = app.operations(&group);
    let operations = operations
        .iter()
        .map(|operation| (operation.id, operation.operation.as_ref().unwrap()))
        .collect::<Vec<_>>();
    assert!(matches!(
        operations.as_slice(),
        [
            (_, Operation::CreateSpace(_)),
            (_, Operation::CreateFile(_)),
            (_, Operation::SetSpaceAvatar { avatar_id: Some(avatar_id), .. }),
            (update_id, Operation::UpdateSpace(space)),
        ] if *avatar_id == avatar.into() && *update_id == id && space.name == "renamed"
    ));
}

#[test]
fn interrupted_migration_is_resumed() {
    let mut app = LegacyApp::new();
    let first = app.add_space("first");
    let second = app.add_space("second");
    let (file, _) = app.add_file("_file.txt");
    app.add_note(first, "first note", &[file]);
    app.add_note(second, "second note", &[]);
    let first_group = app.app.add_group("first");
    let second_group = app.app.add_group("second");
    app.move_to(&[first], &first_group);
    app.move_to(&[second], &second_group);

    // The second space cannot be created, so the migration stops in the middle.
    let query = "CREATE TRIGGER fail BEFORE INSERT ON spaces WHEN NEW.name = 'second'
        BEGIN SELECT RAISE(ABORT, 'test failure'); END";
    block_on(sqlx::raw_sql(query).execute(&app.pool)).unwrap();
    let error = app.call_err("migrate_legacy_data", json!({}));
    assert!(error.contains("test failure"), "{error}");
    assert_eq!(app.app.list_spaces().len(), 1);

    let status = app.status().unwrap();
    assert!(status.is_started);
    let error = app.call_err(
        "set_legacy_space_actions",
        json!({ "spaceIds": [first], "action": "Delete" }),
    );
    assert!(error.contains("already started"), "{error}");

    block_on(sqlx::raw_sql("DROP TRIGGER fail").execute(&app.pool)).unwrap();
    app.migrate();

    assert_eq!(app.status(), None);
    let [note] = app.space_notes(first).try_into().unwrap();
    assert_eq!(app.app.read_file(&note.files[0]), file.as_bytes());
    assert_eq!(app.space_notes(second).len(), 1);
}

#[test]
fn migrated_data_is_synchronized() {
    let server = TestServer::spawn();
    let mut app = LegacyApp::new();
    let (avatar, _) = app.add_file(".png");
    let space = app.add_space_with("space", avatar);
    let trash = app.add_space("trash");
    let (file, _) = app.add_file("_file.txt");
    let (image, image_path) = app.add_file(".png");
    let (trash_file, _) = app.add_file("_trash.txt");
    let (unused, _) = app.add_file("_unused.txt");
    // The file exists only on the sync server.
    let missing = Uuid::new_v4();
    app.add_missing_file(missing, &format!("{missing}_missing.txt"));
    app.add_note(space, &format!("![]({image_path})"), &[file, missing]);
    app.add_note(trash, "trash", &[trash_file]);

    let key = LegacyEncryptionKey::from_slice(&SECRET_KEY).unwrap();
    for id in [avatar, file, image, trash_file, unused, missing] {
        server.add_legacy_file(id, &key.encrypt(id.as_bytes()));
    }
    // The old profile contains the encryption key.
    let profile_dir = app.app.app_data.path().join(crate::PROFILE_DIR);
    std::fs::write(
        profile_dir.join("profile.json"),
        json!({ "secret_key": SECRET_KEY, "salt": "salt" }).to_string(),
    )
    .unwrap();
    block_on(app.app.state().migration_service.save_legacy_key(&profile_dir)).unwrap();
    app.app.sign_in(&server);

    let group = app.app.add_group("group");
    app.move_to(&[space], &group);
    app.set_action(&[trash], Some(LegacySpaceAction::Delete));
    let report = app.migrate();
    assert_eq!((report.files, report.missing_files), (4, 1));
    // Nothing is deleted from the server until files are uploaded to the group.
    assert!(server.legacy_file_exists(file));

    app.app.sync();

    for id in [avatar, file, image, missing] {
        assert!(server.file_exists(group.id.inner(), id), "{id}");
    }
    for id in [avatar, file, image, trash_file, unused, missing] {
        assert!(!server.legacy_file_exists(id), "{id}");
    }

    // Another device gets the same data.
    let other = TestApp::new();
    other.sign_in(&server);
    other.join_group(&app.app, &group);
    other.sync();
    assert_eq!(other.data(), app.app.data());
    let [note] = other.list_notes(&other.list_spaces()[0]).try_into().unwrap();
    assert_eq!(note.files.len(), 3);
    for file in &note.files {
        assert_eq!(other.read_file(file), Uuid::from(file.id).as_bytes());
    }
}

#[test]
fn files_that_cannot_be_decrypted_are_kept_on_server() {
    let server = TestServer::spawn();
    let mut app = LegacyApp::new();
    let space = app.add_space("space");
    let missing = Uuid::new_v4();
    app.add_missing_file(missing, &format!("{missing}_missing.txt"));
    app.add_note(space, "note", &[missing]);
    server.add_legacy_file(missing, b"encrypted");
    app.app.sign_in(&server);
    let group = app.app.add_group("group");
    app.move_to(&[space], &group);

    assert_eq!(app.migrate().missing_files, 1);
    app.app.sync();

    assert!(server.legacy_file_exists(missing));
    assert!(!server.file_exists(group.id.inner(), missing));
}

#[test]
fn already_migrated_space_can_only_be_deleted() {
    let server = TestServer::spawn();
    let mut app = LegacyApp::new();
    let space = app.add_space("space");
    let (image, image_path) = app.add_file(".png");
    app.add_note(space, &format!("![]({image_path})"), &[]);
    app.app.sign_in(&server);

    // Another device has the same legacy data and migrates it first.
    let other = LegacyApp::new();
    other.app.sign_in(&server);
    let copy = app.app.app_data.path().join("copy.sqlite").to_str().unwrap().to_owned();
    block_on(async {
        sqlx::query("VACUUM INTO ?1")
            .bind(copy.clone())
            .execute(&app.pool)
            .await
            .unwrap();

        let mut connection = other.pool.acquire().await.unwrap();
        sqlx::query("ATTACH DATABASE ?1 AS other")
            .bind(copy)
            .execute(&mut *connection)
            .await
            .unwrap();
        for query in [
            "INSERT INTO legacy_files SELECT * FROM other.legacy_files",
            "INSERT INTO legacy_spaces SELECT * FROM other.legacy_spaces",
            "INSERT INTO legacy_notes SELECT * FROM other.legacy_notes",
            "INSERT INTO legacy_operations SELECT * FROM other.legacy_operations",
        ] {
            sqlx::query(query).execute(&mut *connection).await.unwrap();
        }
        connection.close().await.unwrap();
    });
    std::fs::write(other.app.files_path().join(&image_path), image.as_bytes()).unwrap();
    let group = other.app.add_group("group");
    other.move_to(&[space], &group);
    other.migrate();
    other.app.sync();

    app.app.join_group(&other.app, &group);
    app.app.sync();

    assert_eq!(app.status().unwrap().spaces[0].existing_group, Some(group.id));
    let error = app.call_err(
        "set_legacy_space_actions",
        json!({ "spaceIds": [space], "action": { "MoveToGroup": group.id } }),
    );
    assert!(error.contains("already exists in a group"), "{error}");

    app.set_action(&[space], Some(LegacySpaceAction::Delete));
    app.migrate();
    app.app.sync();

    // The image is used by the synchronized space, so it is not removed.
    assert_eq!(app.app.data(), other.app.data());
    assert_eq!(app.list_files(), [image_path]);
    assert!(server.file_exists(group.id.inner(), image));
}
