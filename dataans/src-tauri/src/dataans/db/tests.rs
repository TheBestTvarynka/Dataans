//! Database-layer tests.
//!
//! Every test runs on a fresh SQLite database with all migrations applied (see [sqlx::test]).

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;

use common::group::{Color, DEFAULT_GROUP_COLOR, Id as GroupId};
use common::note::Id as NoteId;
use common::space::Id as SpaceId;
use dataans_crypto::secrecy::ExposeSecret;
use dataans_crypto::{MasterKey, PlaintextChecksum};
use sqlx::SqlitePool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::sqlite::SqliteDb;
use super::*;
use crate::dataans::keyring::Keyring;

/// Files directory of the test database: tests do not create files.
const FILES_DIR: &str = "files";

struct TestDb {
    pool: SqlitePool,
    keyring: Arc<Keyring>,
    logger: Arc<OperationLogger>,
    db: SqliteDb,
}

impl TestDb {
    fn new(pool: SqlitePool) -> Self {
        let keyring = Arc::new(Keyring::default());
        let logger = Arc::new(OperationLogger::new(pool.clone(), Arc::clone(&keyring)));
        let db = SqliteDb::new(Arc::clone(&logger));

        Self {
            pool,
            keyring,
            logger,
            db,
        }
    }

    /// Creates a group with a random master key.
    ///
    /// The master key derivation from the password is slow, so tests use random keys.
    async fn add_group(&self, name: &str) -> GroupId {
        let group = new_group(name);

        self.db.create_group(&group).await.unwrap();
        self.keyring.add(group.id.into(), &group.name, &group.master_key);

        group.id.into()
    }

    async fn add_space(&self, group_id: GroupId) -> Space {
        let now = OffsetDateTime::now_utc();
        let space = Space::new(Uuid::new_v4(), group_id.inner(), "space".to_owned(), None, now, now);

        self.db.create_space(&space).await.unwrap();

        space
    }

    async fn add_file(&self, space_id: Uuid) -> File {
        let now = OffsetDateTime::now_utc();
        let id = Uuid::new_v4();
        let file = File::new(id, space_id, "file.png".to_owned(), format!("{id}.png"), now, now);

        self.db.add_file(&file).await.unwrap();

        file
    }

    /// Creates the note and attaches files to it (every file attachment is a separate operation).
    async fn add_note(&self, space_id: Uuid, files: &[Uuid]) -> Note {
        let now = OffsetDateTime::now_utc();
        let note = Note::new(Uuid::new_v4(), "text".to_owned(), now, now, space_id);

        self.db.create_note(&note).await.unwrap();
        for file_id in files {
            self.db.add_note_file(note.id.into(), (*file_id).into()).await.unwrap();
        }

        note
    }

    async fn operations(&self, group_id: GroupId) -> Vec<StoredOperation> {
        self.logger.operations(group_id).await.unwrap()
    }

    /// Returns the last group operation.
    async fn last_operation(&self, group_id: GroupId) -> StoredOperation {
        self.operations(group_id).await.pop().expect("group has operations")
    }

    async fn entities(&self, operation_id: Uuid) -> Vec<Uuid> {
        let entities: Vec<(Uuid,)> = sqlx::query_as("SELECT entity_id FROM entities WHERE operation_id = ?1")
            .bind(operation_id)
            .fetch_all(&self.pool)
            .await
            .unwrap();

        let mut entities = entities.into_iter().map(|(id,)| id).collect::<Vec<_>>();
        entities.sort();

        entities
    }

    async fn count(&self, query: &'static str, id: Uuid) -> i64 {
        let (count,): (i64,) = sqlx::query_as(query).bind(id).fetch_one(&self.pool).await.unwrap();

        count
    }

    async fn is_purged(&self, entity_id: Uuid) -> bool {
        0 < self
            .count("SELECT COUNT(id) FROM purged WHERE id = ?1", entity_id)
            .await
    }

    /// Applies the operation as if it came from the sync server.
    async fn apply(
        &self,
        group_id: GroupId,
        operation: Operation<'static>,
        created_at: OffsetDateTime,
    ) -> AppliedOperation {
        self.logger
            .apply_operation(
                group_id,
                &self.remote(group_id, operation, created_at),
                Path::new(FILES_DIR),
            )
            .await
            .unwrap()
    }

    /// Creates the operation as if another device created it.
    fn remote(&self, group_id: GroupId, operation: Operation<'static>, created_at: OffsetDateTime) -> RemoteOperation {
        let record = OperationRecord {
            id: Uuid::new_v4(),
            created_at,
            operation,
        };
        let payload = serde_json::to_string(&record).unwrap();
        let checksum = self
            .keyring
            .get(group_id)
            .unwrap()
            .checksum_key()
            .checksum(payload.as_bytes());

        RemoteOperation {
            record,
            payload,
            checksum,
        }
    }

    /// Returns ids of purged operations that are not reported to the sync server.
    async fn unreported_purges(&self, group_id: GroupId) -> Vec<Uuid> {
        self.operations(group_id)
            .await
            .into_iter()
            .filter(|operation| operation.is_purged && !operation.purge_reported)
            .map(|operation| operation.id)
            .collect()
    }
}

fn checksum(byte: u8) -> PlaintextChecksum {
    PlaintextChecksum::try_from([byte; 32].as_slice()).unwrap()
}

/// Returns a new group with the default color and a random master key.
fn new_group(name: &str) -> Group {
    let now = OffsetDateTime::now_utc();

    Group {
        id: Uuid::new_v4(),
        name: name.to_owned(),
        master_key: random_master_key(),
        color: DEFAULT_GROUP_COLOR.to_owned(),
        created_at: now,
        updated_at: now,
    }
}

fn random_master_key() -> MasterKey {
    let key = [Uuid::new_v4().into_bytes(), Uuid::new_v4().into_bytes()].concat();

    MasterKey::from_slice(&key).unwrap()
}

fn sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids
}

fn operation_names(operations: &[StoredOperation]) -> Vec<&str> {
    operations
        .iter()
        .map(|operation| operation.operation.as_ref().map(Operation::name).unwrap_or("<purged>"))
        .collect()
}

#[sqlx::test]
async fn group_create_query_remove(pool: SqlitePool) {
    let db = TestDb::new(pool);

    let group = new_group("work");
    db.db.create_group(&group).await.unwrap();

    let stored = db.db.group_by_id(group.id.into()).await.unwrap();
    assert_eq!(stored.name, "work");
    assert_eq!(stored.master_key.expose_secret(), group.master_key.expose_secret());
    assert_eq!(db.db.groups().await.unwrap().len(), 1);

    // Group creation is not an operation.
    let group_id = GroupId::from(group.id);
    db.keyring.add(group_id, &group.name, &group.master_key);
    assert!(db.operations(group_id).await.is_empty());

    let space = db.add_space(group_id).await;
    let file = db.add_file(space.id).await;
    let note = db.add_note(space.id, &[file.id]).await;
    db.db.purge_note(note.id.into()).await.unwrap();
    let file = db.add_file(space.id).await;

    let files = db.db.remove_group(group_id).await.unwrap();

    // All group data is removed by foreign key cascades.
    assert_eq!(files, [file.path]);
    assert!(db.db.groups().await.unwrap().is_empty());
    for query in [
        "SELECT COUNT(*) FROM spaces",
        "SELECT COUNT(*) FROM notes",
        "SELECT COUNT(*) FROM files",
        "SELECT COUNT(*) FROM notes_files",
        "SELECT COUNT(*) FROM operations",
        "SELECT COUNT(*) FROM entities",
        "SELECT COUNT(*) FROM purged",
    ] {
        let (count,): (i64,) = sqlx::query_as(query).fetch_one(&db.pool).await.unwrap();
        assert_eq!(count, 0, "{query}");
    }
}

#[sqlx::test]
async fn group_name_is_unique(pool: SqlitePool) {
    let db = TestDb::new(pool);
    db.add_group("work").await;

    let group = new_group("work");

    assert!(matches!(
        db.db.create_group(&group).await,
        Err(DbError::SqlxError(sqlx::Error::Database(error))) if error.is_unique_violation()
    ));
}

#[sqlx::test]
async fn remove_unknown_group(pool: SqlitePool) {
    let db = TestDb::new(pool);

    assert!(matches!(
        db.db.remove_group(Uuid::new_v4().into()).await,
        Err(DbError::SqlxError(sqlx::Error::RowNotFound))
    ));
}

#[sqlx::test]
async fn removing_group_keeps_other_groups(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let work = db.add_group("work").await;
    let personal = db.add_group("personal").await;

    db.add_space(work).await;
    let personal_space = db.add_space(personal).await;

    db.db.remove_group(work).await.unwrap();

    let spaces = db.db.spaces().await.unwrap();
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0].id, personal_space.id);
    assert_eq!(db.operations(personal).await.len(), 1);
}

#[sqlx::test]
async fn operation_has_group_checksum_and_entities(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;

    let space = db.add_space(group_id).await;

    let operation = db.last_operation(group_id).await;
    let payload = operation.payload.as_ref().unwrap();
    let record = serde_json::from_str::<OperationRecordOwned>(payload).unwrap();

    // The checksummed payload contains the operation id and creation time.
    assert_eq!(record.id, operation.id);
    assert_eq!(record.created_at, operation.created_at);
    assert_eq!(record.created_at.nanosecond() % 1_000, 0);
    assert_eq!(operation.group_id, group_id);
    assert!(matches!(operation.operation, Some(Operation::CreateSpace(_))));
    assert!(!operation.is_purged);
    assert!(!operation.purge_reported);
    assert_eq!(
        operation.checksum,
        db.keyring
            .get(group_id)
            .unwrap()
            .checksum_key()
            .checksum(payload.as_bytes())
    );
    assert_eq!(db.entities(operation.id).await, [space.id]);
}

#[sqlx::test]
async fn operation_of_unknown_group_fails(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    // The group keys are not loaded.
    db.keyring.remove(group_id);

    let now = OffsetDateTime::now_utc();
    let space = Space::new(Uuid::new_v4(), group_id.inner(), "space".to_owned(), None, now, now);

    assert!(matches!(
        db.db.create_space(&space).await,
        Err(DbError::UnknownGroup(id)) if id == group_id
    ));
    assert!(db.db.spaces().await.unwrap().is_empty());
}

#[sqlx::test]
async fn space_is_created_with_default_avatar(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;

    let space = db.add_space(group_id).await;

    let stored = db.db.space_by_id(space.id.into()).await.unwrap();
    assert_eq!(stored.avatar_id, None);
    assert_eq!(stored.group_id, group_id.inner());
}

#[sqlx::test]
async fn space_name_and_avatar_are_separate_operations(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;
    let avatar = db.add_file(space.id).await;

    let renamed = Space {
        name: "renamed".to_owned(),
        ..space.clone()
    };
    db.db.update_space(&renamed).await.unwrap();
    db.db
        .set_space_avatar(space.id.into(), Some(avatar.id.into()))
        .await
        .unwrap();

    let stored = db.db.space_by_id(space.id.into()).await.unwrap();
    assert_eq!(stored.name, "renamed");
    assert_eq!(stored.avatar_id, Some(avatar.id));

    let operations = db.operations(group_id).await;
    assert_eq!(
        operation_names(&operations),
        ["CreateSpace", "CreateFile", "UpdateSpace", "SetSpaceAvatar"]
    );

    // The space avatar is not a part of the `UpdateSpace` operation.
    let update_space = operations[2].operation.as_ref().unwrap();
    assert!(
        !serde_json::to_string(update_space)
            .unwrap()
            .contains(&avatar.id.to_string())
    );
    assert_eq!(db.entities(operations[2].id).await, [space.id]);
    assert_eq!(db.entities(operations[3].id).await, sorted(vec![space.id, avatar.id]));

    // The space name update does not change the avatar.
    db.db
        .update_space(&Space {
            name: "renamed again".to_owned(),
            ..stored
        })
        .await
        .unwrap();
    assert_eq!(
        db.db.space_by_id(space.id.into()).await.unwrap().avatar_id,
        Some(avatar.id)
    );
}

#[sqlx::test]
async fn note_update_changes_only_text(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;
    let file = db.add_file(space.id).await;
    let note = db.add_note(space.id, &[file.id]).await;

    db.db
        .update_note(&Note {
            text: "updated".to_owned(),
            ..note.clone()
        })
        .await
        .unwrap();

    assert_eq!(db.db.note_by_id(note.id.into()).await.unwrap().text, "updated");
    let files = db.db.note_files(note.id.into()).await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].id, file.id);

    let operation = db.last_operation(group_id).await;
    assert!(matches!(operation.operation, Some(Operation::UpdateNote(_))));
    assert_eq!(db.entities(operation.id).await, sorted(vec![note.id, space.id]));
}

#[sqlx::test]
async fn file_belongs_to_space(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;

    let file = db.add_file(space.id).await;

    assert_eq!(db.db.file_by_id(file.id.into()).await.unwrap().space_id, space.id);
    assert_eq!(
        db.entities(db.last_operation(group_id).await.id).await,
        sorted(vec![space.id, file.id])
    );

    // A file cannot be created without a space.
    let now = OffsetDateTime::now_utc();
    let orphan = File::new(
        Uuid::new_v4(),
        Uuid::new_v4(),
        "file".to_owned(),
        "file".to_owned(),
        now,
        now,
    );
    assert!(matches!(
        db.db.add_file(&orphan).await,
        Err(DbError::SqlxError(sqlx::Error::RowNotFound))
    ));
}

#[sqlx::test]
async fn note_files_are_separate_operations(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;
    let file_1 = db.add_file(space.id).await;
    let file_2 = db.add_file(space.id).await;

    let note = db.add_note(space.id, &[file_1.id]).await;

    let operations = db.operations(group_id).await;
    assert_eq!(
        operation_names(&operations),
        ["CreateSpace", "CreateFile", "CreateFile", "CreateNote", "AddNoteFile"]
    );
    assert_eq!(db.entities(operations[3].id).await, sorted(vec![note.id, space.id]));
    assert_eq!(
        db.entities(operations[4].id).await,
        sorted(vec![note.id, file_1.id, space.id])
    );

    db.db.remove_note_file(note.id.into(), file_1.id.into()).await.unwrap();
    db.db.add_note_file(note.id.into(), file_2.id.into()).await.unwrap();

    let operations = db.operations(group_id).await;
    assert_eq!(operation_names(&operations[5..]), ["RemoveNoteFile", "AddNoteFile"]);

    let files = db.db.note_files(note.id.into()).await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].id, file_2.id);
    assert_eq!(
        db.db.file_note(file_1.id.into()).await.unwrap(),
        Some(NoteFile {
            note_id: note.id,
            file_id: file_1.id,
            is_removed: true,
        })
    );
}

#[sqlx::test]
async fn removed_file_is_never_reattached(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;
    let file = db.add_file(space.id).await;
    let note = db.add_note(space.id, &[]).await;

    // `RemoveNoteFile` arrives before `AddNoteFile` (device clocks are not synchronized).
    let now = OffsetDateTime::now_utc();
    db.apply(
        group_id,
        Operation::RemoveNoteFile {
            note_id: note.id.into(),
            file_id: file.id.into(),
        },
        now,
    )
    .await;
    db.apply(
        group_id,
        Operation::AddNoteFile {
            note_id: note.id.into(),
            file_id: file.id.into(),
        },
        now - Duration::seconds(1),
    )
    .await;

    assert!(db.db.note_files(note.id.into()).await.unwrap().is_empty());
    assert!(db.db.file_note(file.id.into()).await.unwrap().unwrap().is_removed);
}

#[sqlx::test]
async fn remote_operations_are_applied_and_logged(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let now = OffsetDateTime::now_utc();

    let space = Space::new(Uuid::new_v4(), group_id.inner(), "remote".to_owned(), None, now, now);
    let applied = db
        .apply(group_id, Operation::CreateSpace(Cow::Owned(space.clone())), now)
        .await;
    assert!(matches!(&applied.events[..], [common::event::DataEvent::SpaceAdded(_)]));

    let file = File::new(Uuid::new_v4(), space.id, "a".to_owned(), "a".to_owned(), now, now);
    db.apply(
        group_id,
        Operation::CreateFile(Cow::Owned(file.clone())),
        now + Duration::seconds(1),
    )
    .await;
    let applied = db
        .apply(
            group_id,
            Operation::SetSpaceAvatar {
                space_id: space.id.into(),
                avatar_id: Some(file.id.into()),
            },
            now + Duration::seconds(2),
        )
        .await;
    assert!(matches!(
        &applied.events[..],
        [common::event::DataEvent::SpaceUpdated(_)]
    ));

    // The older avatar change loses (last write wins).
    let applied = db
        .apply(
            group_id,
            Operation::SetSpaceAvatar {
                space_id: space.id.into(),
                avatar_id: None,
            },
            now + Duration::milliseconds(1500),
        )
        .await;
    assert!(applied.events.is_empty());
    assert_eq!(
        db.db.space_by_id(space.id.into()).await.unwrap().avatar_id,
        Some(file.id)
    );

    let operations = db.operations(group_id).await;
    assert_eq!(operations.len(), 4);
    assert_eq!(
        operation_names(&operations),
        ["CreateSpace", "CreateFile", "SetSpaceAvatar", "SetSpaceAvatar"]
    );
    assert_eq!(db.entities(operations[3].id).await, sorted(vec![space.id, file.id]));
    assert_eq!(db.entities(operations[2].id).await, [space.id]);
}

#[sqlx::test]
async fn remote_operation_of_another_group_fails(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let work = db.add_group("work").await;
    let personal = db.add_group("personal").await;
    let space = db.add_space(work).await;

    let result = db
        .logger
        .apply_operation(
            personal,
            &db.remote(
                personal,
                Operation::DeleteSpace(space.id.into()),
                OffsetDateTime::now_utc(),
            ),
            Path::new(FILES_DIR),
        )
        .await;

    assert!(matches!(result, Err(DbError::GroupMismatch { .. })));
    assert_eq!(db.db.spaces().await.unwrap().len(), 1);
}

#[sqlx::test]
async fn group_is_created_with_default_color(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;

    let group = db.db.group_by_id(group_id).await.unwrap();

    assert_eq!(group.color, DEFAULT_GROUP_COLOR);
}

#[sqlx::test]
async fn group_color_is_operation(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let color = Color::from("#123abc".to_owned());

    db.db.set_group_color(group_id, &color).await.unwrap();

    let group = db.db.group_by_id(group_id).await.unwrap();
    assert_eq!(group.color, "#123abc");
    let operation = db.last_operation(group_id).await;
    assert_eq!(operation_names(std::slice::from_ref(&operation)), ["SetGroupColor"]);
    assert_eq!(operation.created_at, group.updated_at);
    // The group is not purgeable, so the operation involves no entities.
    assert!(db.entities(operation.id).await.is_empty());
}

#[sqlx::test]
async fn set_color_of_unknown_group_fails(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = GroupId::from(Uuid::new_v4());

    let result = db.db.set_group_color(group_id, &Color::default()).await;

    assert!(matches!(result, Err(DbError::SqlxError(sqlx::Error::RowNotFound))));
}

#[sqlx::test]
async fn remote_group_color_last_write_wins(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let now = OffsetDateTime::now_utc() + Duration::seconds(1);
    let set_color = |color: &str| Operation::SetGroupColor {
        group_id,
        color: Cow::Owned(Color::from(color.to_owned())),
    };

    let applied = db.apply(group_id, set_color("#111111"), now).await;
    let [common::event::DataEvent::GroupUpdated(group)] = &applied.events[..] else {
        panic!("unexpected events: {:?}", applied.events);
    };
    assert_eq!(group.id, group_id);
    assert_eq!(group.color.as_ref(), "#111111");

    // The older color change loses.
    let applied = db
        .apply(group_id, set_color("#222222"), now - Duration::milliseconds(500))
        .await;
    assert!(applied.events.is_empty());
    assert_eq!(db.db.group_by_id(group_id).await.unwrap().color, "#111111");

    let operations = db.operations(group_id).await;
    assert_eq!(operation_names(&operations), ["SetGroupColor", "SetGroupColor"]);
    for operation in &operations {
        assert!(db.entities(operation.id).await.is_empty());
    }
}

#[sqlx::test]
async fn remote_group_color_of_another_group_fails(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let work = db.add_group("work").await;
    let personal = db.add_group("personal").await;
    let operation = Operation::SetGroupColor {
        group_id: work,
        color: Cow::Owned(Color::from("#111111".to_owned())),
    };

    let result = db
        .logger
        .apply_operation(
            personal,
            &db.remote(personal, operation, OffsetDateTime::now_utc()),
            Path::new(FILES_DIR),
        )
        .await;

    assert!(matches!(result, Err(DbError::GroupMismatch { .. })));
    assert_eq!(db.db.group_by_id(work).await.unwrap().color, DEFAULT_GROUP_COLOR);
}

#[sqlx::test]
async fn purge_file(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;
    let file = db.add_file(space.id).await;
    let other_file = db.add_file(space.id).await;
    let note = db.add_note(space.id, &[file.id, other_file.id]).await;
    db.db
        .set_space_avatar(space.id.into(), Some(file.id.into()))
        .await
        .unwrap();

    let purged = db.db.purge_file(file.id.into()).await.unwrap();

    assert_eq!(purged.files.iter().map(|file| file.id).collect::<Vec<_>>(), [file.id]);
    assert_eq!(purged.spaces_with_default_avatar, [SpaceId::from(space.id)]);
    assert_eq!(purged.updated_notes, [NoteId::from(note.id)]);

    // The space avatar is the default one now.
    assert_eq!(db.db.space_by_id(space.id.into()).await.unwrap().avatar_id, None);
    // The file is removed from the database.
    assert_eq!(0, db.count("SELECT COUNT(*) FROM files WHERE id = ?1", file.id).await);
    assert_eq!(
        0,
        db.count("SELECT COUNT(*) FROM notes_files WHERE file_id = ?1", file.id)
            .await
    );
    let note_files = db.db.note_files(note.id.into()).await.unwrap();
    assert_eq!(note_files.len(), 1);
    assert_eq!(note_files[0].id, other_file.id);
    assert!(db.is_purged(file.id).await);
    assert!(!db.is_purged(note.id).await);

    let operations = db.operations(group_id).await;
    assert_eq!(
        operation_names(&operations),
        [
            "CreateSpace",
            "<purged>", // CreateFile
            "CreateFile",
            "CreateNote",
            "<purged>", // AddNoteFile
            "AddNoteFile",
            "<purged>", // SetSpaceAvatar
            "PurgeFile",
        ]
    );
    // Purged operations keep their checksums, but not their payloads.
    assert!(
        operations
            .iter()
            .all(|operation| operation.is_purged == operation.payload.is_none())
    );
    assert!(
        operations
            .iter()
            .filter(|operation| operation.operation.is_none())
            .all(|operation| operation.is_purged && !operation.purge_reported)
    );
    assert_eq!(db.entities(operations[7].id).await, [file.id]);
}

#[sqlx::test]
async fn purge_note(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;
    let file = db.add_file(space.id).await;
    let removed_file = db.add_file(space.id).await;
    let note = db.add_note(space.id, &[file.id, removed_file.id]).await;
    db.db
        .remove_note_file(note.id.into(), removed_file.id.into())
        .await
        .unwrap();
    let other_note = db.add_note(space.id, &[]).await;

    let purged = db.db.purge_note(note.id.into()).await.unwrap();

    // Note files are purged together with the note (including removed ones).
    assert_eq!(
        sorted(purged.files.iter().map(|file| file.id).collect()),
        sorted(vec![file.id, removed_file.id])
    );
    assert!(matches!(
        db.db.note_by_id(note.id.into()).await,
        Err(DbError::SqlxError(sqlx::Error::RowNotFound))
    ));
    assert_eq!(
        0,
        db.count("SELECT COUNT(*) FROM files WHERE space_id = ?1", space.id)
            .await
    );
    assert!(db.is_purged(note.id).await);
    assert!(db.is_purged(file.id).await);
    assert!(db.is_purged(removed_file.id).await);
    assert!(db.db.note_by_id(other_note.id.into()).await.is_ok());

    let operations = db.operations(group_id).await;
    assert_eq!(
        operation_names(&operations),
        [
            "CreateSpace",
            "<purged>", // CreateFile
            "<purged>", // CreateFile
            "<purged>", // CreateNote
            "<purged>", // AddNoteFile
            "<purged>", // AddNoteFile
            "<purged>", // RemoveNoteFile
            "CreateNote",
            "PurgeNote",
        ]
    );
}

#[sqlx::test]
async fn purge_space(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;
    let avatar = db.add_file(space.id).await;
    let file = db.add_file(space.id).await;
    let note = db.add_note(space.id, &[file.id]).await;
    db.db
        .set_space_avatar(space.id.into(), Some(avatar.id.into()))
        .await
        .unwrap();
    let other_space = db.add_space(group_id).await;

    let purged = db.db.purge_space(space.id.into()).await.unwrap();

    assert_eq!(
        sorted(purged.files.iter().map(|file| file.id).collect()),
        sorted(vec![avatar.id, file.id])
    );
    assert_eq!(0, db.count("SELECT COUNT(*) FROM spaces WHERE id = ?1", space.id).await);
    assert_eq!(
        0,
        db.count("SELECT COUNT(*) FROM notes WHERE space_id = ?1", space.id)
            .await
    );
    assert_eq!(
        0,
        db.count("SELECT COUNT(*) FROM files WHERE space_id = ?1", space.id)
            .await
    );
    for id in [space.id, note.id, file.id, avatar.id] {
        assert!(db.is_purged(id).await);
    }
    assert!(db.db.space_by_id(other_space.id.into()).await.is_ok());

    let operations = db.operations(group_id).await;
    assert_eq!(
        operation_names(&operations),
        [
            "<purged>", // CreateSpace
            "<purged>", // CreateFile
            "<purged>", // CreateFile
            "<purged>", // CreateNote
            "<purged>", // AddNoteFile
            "<purged>", // SetSpaceAvatar
            "CreateSpace",
            "PurgeSpace",
        ]
    );

    let unreported = db.unreported_purges(group_id).await;
    assert_eq!(unreported.len(), 6);

    db.logger.mark_purges_reported(&unreported).await.unwrap();
    assert!(db.unreported_purges(group_id).await.is_empty());
    assert!(
        db.operations(group_id)
            .await
            .iter()
            .filter(|operation| operation.is_purged)
            .all(|operation| operation.purge_reported)
    );
}

#[sqlx::test]
async fn purge_missing_entity_fails(pool: SqlitePool) {
    let db = TestDb::new(pool);
    db.add_group("work").await;

    assert!(matches!(
        db.db.purge_note(Uuid::new_v4().into()).await,
        Err(DbError::SqlxError(sqlx::Error::RowNotFound))
    ));
}

#[sqlx::test]
async fn remote_operation_of_purged_entity_is_purged(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;
    let note = db.add_note(space.id, &[]).await;
    db.db.purge_note(note.id.into()).await.unwrap();
    db.logger
        .mark_purges_reported(&db.unreported_purges(group_id).await)
        .await
        .unwrap();

    // Another device updated the note before it learned about the purging.
    let updated_note = Note {
        text: "secret".to_owned(),
        ..note
    };
    let applied = db
        .apply(
            group_id,
            Operation::UpdateNote(Cow::Owned(updated_note)),
            OffsetDateTime::now_utc(),
        )
        .await;

    assert!(applied.events.is_empty());
    let operation = db.last_operation(group_id).await;
    assert!(operation.operation.is_none());
    assert!(operation.is_purged);
    assert!(operation.payload.is_none());
    // The sync server must be informed about the purged operation.
    assert_eq!(db.unreported_purges(group_id).await, [operation.id]);
}

#[sqlx::test]
async fn remote_purge_before_creation(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;
    let now = OffsetDateTime::now_utc();
    let note = Note::new(Uuid::new_v4(), "secret".to_owned(), now, now, space.id);

    // The note is purged on another device before this device received it.
    let applied = db.apply(group_id, Operation::PurgeNote(note.id.into()), now).await;
    assert!(applied.events.is_empty());
    assert!(db.is_purged(note.id).await);

    let applied = db
        .apply(
            group_id,
            Operation::CreateNote(Cow::Owned(note.clone())),
            now - Duration::seconds(1),
        )
        .await;

    assert!(applied.events.is_empty());
    assert!(db.db.note_by_id(note.id.into()).await.is_err());
    assert_eq!(
        operation_names(&db.operations(group_id).await),
        ["<purged>", "CreateSpace", "PurgeNote"]
    );
}

#[sqlx::test]
async fn remote_purge_space(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;
    let file = db.add_file(space.id).await;

    let applied = db
        .apply(
            group_id,
            Operation::PurgeSpace(space.id.into()),
            OffsetDateTime::now_utc(),
        )
        .await;

    assert!(matches!(&applied.events[..], [common::event::DataEvent::SpaceDeleted(id)] if id.inner() == space.id));
    assert_eq!(
        applied.purged_files.iter().map(|file| file.id).collect::<Vec<_>>(),
        [file.id]
    );
    assert!(db.db.spaces().await.unwrap().is_empty());
}

#[sqlx::test]
async fn store_purged_operation(pool: SqlitePool) {
    let db = TestDb::new(pool);
    let group_id = db.add_group("work").await;
    let space = db.add_space(group_id).await;
    let local_operation = db.last_operation(group_id).await;

    // A remote operation stub.
    let stub_id = Uuid::new_v4();
    db.logger
        .store_purged_operation(group_id, stub_id, OffsetDateTime::now_utc(), &checksum(1))
        .await
        .unwrap();
    // The local operation is purged on the sync server.
    db.logger
        .store_purged_operation(group_id, local_operation.id, local_operation.created_at, &checksum(2))
        .await
        .unwrap();

    let operations = db.operations(group_id).await;
    assert_eq!(operations.len(), 2);
    assert!(
        operations
            .iter()
            .all(|operation| operation.is_purged && operation.purge_reported)
    );
    assert_eq!(
        operations
            .iter()
            .find(|operation| operation.id == stub_id)
            .unwrap()
            .checksum,
        checksum(1)
    );
    // The local checksum is kept.
    assert_eq!(
        operations
            .iter()
            .find(|operation| operation.id == local_operation.id)
            .unwrap()
            .checksum,
        local_operation.checksum
    );
    assert!(db.unreported_purges(group_id).await.is_empty());
    // The space itself is not changed: entities are purged only by `Purge*` operations.
    assert!(db.db.space_by_id(space.id.into()).await.is_ok());
}

#[sqlx::test(migrations = false)]
async fn migration_keeps_legacy_data(pool: SqlitePool) {
    let migrations = [
        include_str!("../../../migrations/20241210221629_init_db_schema.sql"),
        include_str!("../../../migrations/20250622082123_sync_support.sql"),
        include_str!("../../../migrations/20250623181710_files_sync.sql"),
    ];
    for migration in migrations {
        sqlx::raw_sql(migration).execute(&pool).await.unwrap();
    }

    let file_id = Uuid::new_v4();
    let space_id = Uuid::new_v4();
    let note_id = Uuid::new_v4();
    let now = OffsetDateTime::now_utc();
    sqlx::query("INSERT INTO files (id, name, path) VALUES (?1, 'avatar.png', 'avatar.png')")
        .bind(file_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO spaces (id, name, avatar_id, created_at) VALUES (?1, 'space', ?2, ?3)")
        .bind(space_id)
        .bind(file_id)
        .bind(now)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO notes (id, text, created_at, space_id) VALUES (?1, 'note', ?2, ?3)")
        .bind(note_id)
        .bind(now)
        .bind(space_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO operations (id, created_at, operation) VALUES (?1, ?2, '{}')")
        .bind(Uuid::new_v4())
        .bind(now)
        .execute(&pool)
        .await
        .unwrap();

    sqlx::raw_sql(include_str!("../../../migrations/20261215120000_sync_groups.sql"))
        .execute(&pool)
        .await
        .unwrap();

    // The old data is kept in the legacy tables.
    for (query, expected) in [
        ("SELECT COUNT(*) FROM legacy_files", 1),
        ("SELECT COUNT(*) FROM legacy_spaces", 1),
        ("SELECT COUNT(*) FROM legacy_notes", 1),
        ("SELECT COUNT(*) FROM legacy_operations", 1),
        ("SELECT COUNT(*) FROM spaces", 0),
        ("SELECT COUNT(*) FROM notes", 0),
        ("SELECT COUNT(*) FROM files", 0),
        ("SELECT COUNT(*) FROM operations", 0),
    ] {
        let (count,): (i64,) = sqlx::query_as(query).fetch_one(&pool).await.unwrap();
        assert_eq!(count, expected, "{query}");
    }

    // Legacy tables reference each other after renaming.
    let (space_name,): (String,) = sqlx::query_as(
        "SELECT legacy_spaces.name FROM legacy_notes INNER JOIN legacy_spaces ON legacy_notes.space_id = legacy_spaces.id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(space_name, "space");
}
