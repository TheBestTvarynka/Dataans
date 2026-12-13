-- Sync Device Groups support.
--
-- The `user` table is replaced by the `groups` table.
-- The old user row cannot be converted into a group because the server never knew the group name hash.
-- The upgraded desktop app migrates the user data: it registers groups, then re-encrypts and re-uploads operations and files.
drop table "user";

create table groups (
    id uuid primary key,
    -- `null` only for deleted groups.
    name_hash bytea unique,
    -- Argon2 hash of the group authentication key in the PHC string format.
    -- `null` only for deleted groups.
    key_hash bytea,
    is_deleted boolean not null default false,
    constraint groups_deleted_check check (
        (is_deleted and name_hash is null and key_hash is null)
        or (not is_deleted and name_hash is not null and key_hash is not null)
    )
);

-- The client rebuilds the operations history and uploads it again.
-- Old operations do not belong to any group, so they are removed.
delete from operation;

alter table operation add column group_id uuid not null references groups (id);

-- The body of a purged operation is `null`.
alter table operation alter column data drop not null;

create index operation_group_id_created_at_idx on operation (group_id, created_at);
