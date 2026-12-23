use serde::{Deserialize, Serialize};

use crate::group::Id as GroupId;
use crate::space::{Avatar, Id as SpaceId, Name as SpaceName};

/// An event name for the [MigrationProgress].
pub const MIGRATION_PROGRESS_EVENT: &str = "migration-progress";

/// What the migration does with the legacy space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LegacySpaceAction {
    /// Migrate the space into the group.
    MoveToGroup(GroupId),
    /// Delete the space permanently, including its files on the sync server.
    Delete,
}

/// The space created before sync device groups were introduced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacySpace {
    /// Space ID.
    pub id: SpaceId,
    /// Space name.
    pub name: SpaceName<'static>,
    /// Space avatar.
    pub avatar: Avatar<'static>,
    /// The user has deleted the space, but its history is kept.
    pub is_deleted: bool,
    /// Amount of non-deleted space notes.
    pub notes: usize,
    /// Amount of files used in the space: note files, pasted images, and avatars.
    pub files: usize,
    /// The group that already has this space.
    ///
    /// It means that the space was migrated on another device, so the legacy copy can only be deleted.
    pub existing_group: Option<GroupId>,
    /// The action chosen by the user.
    pub action: Option<LegacySpaceAction>,
}

/// The legacy data that must be migrated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationStatus {
    /// Legacy spaces.
    pub spaces: Vec<LegacySpace>,
    /// Amount of files that are not used in any space. The migration deletes them.
    pub unused_files: usize,
    /// The migration was started but not finished. Chosen actions cannot be changed.
    pub is_started: bool,
}

/// The migration step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MigrationStage {
    /// Placing files.
    Files,
    /// Converting operations.
    Operations,
}

/// The migration progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationProgress {
    /// Current step.
    pub stage: MigrationStage,
    /// Amount of processed items.
    pub done: usize,
    /// Total amount of items.
    pub total: usize,
}

/// The result of the finished migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationReport {
    /// Amount of migrated files.
    pub files: usize,
    /// Amount of migrated files that do not exist on this device.
    ///
    /// They are downloaded from the sync server during the next synchronization.
    pub missing_files: usize,
}
