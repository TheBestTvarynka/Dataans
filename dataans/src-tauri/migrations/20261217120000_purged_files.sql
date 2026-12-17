-- Purged files that are not deleted from the sync server yet.
--
-- Purging wipes out the file locally. The sync process deletes the file from the sync server
-- after the purge operation is uploaded, and then removes the row.
-- Read more: `doc/sync_groups.md`, section "Purging".
CREATE TABLE purged_files (
    id BLOB NOT NULL PRIMARY KEY,
    group_id BLOB NOT NULL REFERENCES groups(id) ON DELETE CASCADE
);
