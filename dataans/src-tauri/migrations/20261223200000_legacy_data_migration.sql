-- The state of the legacy data migration (moving the data created before sync device groups into groups).
--
-- The migration reads `legacy_*` data tables and drops them when it is finished.
-- Read more: `doc/sync_groups.md`, section "Migration".

-- The table always has exactly one row.
CREATE TABLE legacy_migration (
    id INTEGER NOT NULL PRIMARY KEY CHECK (id = 0),
    -- The migration is started, so chosen actions cannot be changed anymore.
    is_started INTEGER NOT NULL DEFAULT FALSE,
    -- The encryption key used before sync device groups.
    -- It is needed only to download files that do not exist on this device.
    secret_key BLOB
);

INSERT INTO legacy_migration (id) VALUES (0);

-- The user's choice for every legacy space.
CREATE TABLE legacy_space_actions (
    space_id BLOB NOT NULL PRIMARY KEY,
    -- The group the space is migrated into. `NULL` means that the space is deleted permanently.
    group_id BLOB REFERENCES groups(id) ON DELETE CASCADE
);

-- Legacy files that must be deleted from the sync server.
CREATE TABLE legacy_server_files (
    id BLOB NOT NULL PRIMARY KEY
);

-- Migrated files that do not exist on this device: they must be downloaded from the sync server.
CREATE TABLE legacy_missing_files (
    -- The legacy file id.
    id BLOB NOT NULL,
    -- The path of the migrated file.
    path TEXT NOT NULL,
    PRIMARY KEY (id, path)
);
