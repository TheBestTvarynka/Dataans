-- Sync Device Groups support.
--
-- Foreign keys cascade deletions, so removing a group (or purging a space, note, or file) removes all dependent rows.
--
-- The new schema cannot be filled from the old one: spaces need a group, files need a space, and the operations history must be rebuilt.
-- The old tables are kept with the `legacy_` prefix, so no user data is lost.
-- The data migration rebuilds the new tables from them.
-- Read more: `doc/sync_groups.md`, section "Migration".

ALTER TABLE operations RENAME TO legacy_operations;
ALTER TABLE notes_files RENAME TO legacy_notes_files;
ALTER TABLE notes RENAME TO legacy_notes;
ALTER TABLE spaces RENAME TO legacy_spaces;
ALTER TABLE files RENAME TO legacy_files;

-- Sync device groups.
--
-- The group password is never stored: the group master key derived from it is stored instead.
CREATE TABLE groups (
    id BLOB NOT NULL PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    master_key BLOB NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE spaces (
    id BLOB NOT NULL PRIMARY KEY,
    group_id BLOB NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    -- `NULL` means the default avatar. The default avatar is not a file.
    avatar_id BLOB REFERENCES files(id) ON DELETE SET NULL,
    -- The space avatar is changed by its own operation, so it has its own last-write-wins timestamp.
    avatar_updated_at TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    is_deleted INTEGER NOT NULL DEFAULT FALSE
);

CREATE INDEX spaces_group_id ON spaces(group_id);

-- Every file belongs to a space, so the app never has files with unknown relations.
CREATE TABLE files (
    id BLOB NOT NULL PRIMARY KEY,
    space_id BLOB NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    path TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    is_deleted INTEGER NOT NULL DEFAULT FALSE,
    is_uploaded INTEGER NOT NULL DEFAULT FALSE
);

CREATE INDEX files_space_id ON files(space_id);

CREATE TABLE notes (
    id BLOB NOT NULL PRIMARY KEY,
    space_id BLOB NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    is_deleted INTEGER NOT NULL DEFAULT FALSE
);

CREATE INDEX notes_space_id ON notes(space_id);

-- One file can be attached to at most one note.
-- A file removed from a note keeps its row with `is_removed = TRUE`, because it is never reattached.
CREATE TABLE notes_files (
    file_id BLOB NOT NULL PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    note_id BLOB NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
    is_removed INTEGER NOT NULL DEFAULT FALSE
);

CREATE INDEX notes_files_note_id ON notes_files(note_id);

CREATE TABLE operations (
    id BLOB NOT NULL PRIMARY KEY,
    group_id BLOB NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    -- JSON-serialized operation. `NULL` when the operation is purged.
    operation TEXT,
    -- HMAC-SHA256 of the operation body computed with the group checksum key.
    checksum BLOB NOT NULL,
    -- The operation body is wiped out.
    is_purged INTEGER NOT NULL DEFAULT FALSE,
    -- The operation is purged and the sync server is informed about it.
    purge_reported INTEGER NOT NULL DEFAULT FALSE
);

CREATE INDEX operations_group_id ON operations(group_id);

-- Entities (spaces, notes, files) involved in operations.
CREATE TABLE entities (
    operation_id BLOB NOT NULL REFERENCES operations(id) ON DELETE CASCADE,
    entity_id BLOB NOT NULL,
    PRIMARY KEY(operation_id, entity_id)
);

CREATE INDEX entities_entity_id ON entities(entity_id);

-- Purged entities (spaces, notes, files).
CREATE TABLE purged (
    id BLOB NOT NULL PRIMARY KEY,
    group_id BLOB NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    purged_at TEXT NOT NULL
);
