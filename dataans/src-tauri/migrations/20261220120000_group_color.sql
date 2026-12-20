-- Sync device group color.
--
-- The group is created with the default color. The `SetGroupColor` operation changes it later.
-- The color is changed only by this operation, so the group `updated_at` is the color last-write-wins timestamp.
ALTER TABLE groups ADD COLUMN color TEXT NOT NULL DEFAULT '#70628a';
-- SQLite requires a constant default for a new `NOT NULL` column: every existing row is filled below.
ALTER TABLE groups ADD COLUMN updated_at TEXT NOT NULL DEFAULT '';

UPDATE groups SET updated_at = created_at;
