//! Conversion of the legacy operations history into the new one.
//!
//! The conversion has two passes:
//!
//! 1. [FileUses::collect] finds the place of every file: a note or a space avatar.
//!    `CreateFile` operations are recorded before the file is used, so the place is unknown at that moment.
//! 2. [convert] converts operations one by one.
//!
//! The conversion is a pure function: the same legacy data and user's choices always produce the same operations with the same ids.
//! So, the interrupted migration can be resumed.

use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use common::group::{Id as GroupId, Name as GroupName};
use common::note::{FileId, Id as NoteId};
use common::space::Id as SpaceId;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::model::{self, LegacyData, file_name};
use crate::dataans::db::{File, Note, Operation, OperationOwned, Space};
use crate::dataans::service::file::space_dir;

/// The group the space is migrated into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetGroup {
    pub id: GroupId,
    pub name: GroupName,
}

/// Converted operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertedOperation {
    pub id: Uuid,
    pub group_id: GroupId,
    pub created_at: OffsetDateTime,
    pub operation: OperationOwned,
}

/// Migrated file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigratedFile {
    pub legacy_id: FileId,
    pub legacy_path: String,
    pub path: String,
}

/// The new operations history.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Conversion {
    /// INVARIANT: Creation times are strictly increasing, so all devices apply operations in this order.
    pub operations: Vec<ConvertedOperation>,
    pub files: Vec<MigratedFile>,
}

/// The entity that uses the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Owner {
    /// The file is attached to the note or embedded in its text.
    Note(NoteId),
    /// The file is the space avatar.
    Space(SpaceId),
}

#[derive(Debug)]
struct FileUse {
    /// The space of the owner.
    space_id: SpaceId,
    /// The file is embedded in the note text.
    is_embedded: bool,
    /// The file is already used by another owner.
    ///
    /// The file can belong to only one owner, so every next owner gets its own copy.
    is_copy: bool,
}

/// Places where legacy files are used.
#[derive(Debug, Default)]
pub struct FileUses {
    /// All uses of all files.
    ///
    /// Several owners can use the same legacy file, so the file id alone does not identify the use.
    uses: HashMap<(FileId, Owner), FileUse>,
    /// The first owner of every used file. It keeps the file, and all other owners get copies.
    first_owners: HashMap<FileId, Owner>,
    /// The index of the last `SetNoteFiles` operation that attaches the file to the note.
    last_attached: HashMap<(NoteId, FileId), usize>,
}

impl FileUses {
    /// Finds all files used in the selected spaces.
    pub fn collect(data: &LegacyData, is_selected: impl Fn(SpaceId) -> bool) -> Self {
        let mut uses = Self::default();
        let file_names = file_names(data);
        let mut notes: HashMap<NoteId, SpaceId> = HashMap::new();
        let mut spaces = HashSet::new();

        for (index, record) in data.operations.iter().enumerate() {
            match &record.operation {
                model::Operation::CreateSpace(space) | model::Operation::UpdateSpace(space)
                    if is_selected(space.id) =>
                {
                    spaces.insert(space.id);
                    uses.add_avatar(data, space);
                }
                model::Operation::CreateNote(note) | model::Operation::UpdateNote(note)
                    if is_selected(note.space_id) =>
                {
                    let space_id = *notes.entry(note.id).or_insert(note.space_id);
                    if spaces.insert(space_id)
                        && let Some(space) = data.spaces.get(&space_id)
                    {
                        uses.add_avatar(data, space);
                    }
                    for (_, file_id) in embedded_images(&note.text, &file_names) {
                        uses.add(file_id, Owner::Note(note.id), space_id).is_embedded = true;
                    }
                }
                model::Operation::SetNoteFiles(note_id, files) => {
                    let Some(space_id) = notes.get(note_id) else {
                        continue;
                    };
                    for file_id in files.iter().filter(|id| data.files.contains_key(id)) {
                        uses.add(*file_id, Owner::Note(*note_id), *space_id);
                        uses.last_attached.insert((*note_id, *file_id), index);
                    }
                }
                _ => {}
            }
        }

        uses
    }

    fn add_avatar(&mut self, data: &LegacyData, space: &model::Space) {
        if let Some(file_id) = custom_avatar(data, space.avatar_id) {
            self.add(file_id, Owner::Space(space.id), space.id);
        }
    }

    fn add(&mut self, file_id: FileId, owner: Owner, space_id: SpaceId) -> &mut FileUse {
        let is_copy = *self.first_owners.entry(file_id).or_insert(owner) != owner;

        self.uses.entry((file_id, owner)).or_insert(FileUse {
            space_id,
            is_embedded: false,
            is_copy,
        })
    }

    /// Returns `true` if the file is used in at least one space.
    pub fn is_used(&self, file_id: FileId) -> bool {
        self.first_owners.contains_key(&file_id)
    }

    /// Returns the amount of different files used in every space.
    pub fn space_files(&self) -> HashMap<SpaceId, usize> {
        let files = self
            .uses
            .iter()
            .map(|((file_id, _), file_use)| (file_use.space_id, *file_id))
            .collect::<HashSet<_>>();

        let mut spaces = HashMap::new();
        for (space_id, _) in files {
            *spaces.entry(space_id).or_default() += 1;
        }

        spaces
    }
}

/// Converts the history of spaces that have a target group. All other spaces are skipped.
pub fn convert(data: &LegacyData, groups: &HashMap<SpaceId, TargetGroup>) -> Conversion {
    let mut converter = Converter {
        data,
        groups,
        file_names: file_names(data),
        uses: FileUses::collect(data, |space_id| groups.contains_key(&space_id)),
        spaces: HashMap::new(),
        notes: HashMap::new(),
        files: HashMap::new(),
        now: OffsetDateTime::UNIX_EPOCH,
        conversion: Conversion::default(),
    };

    for (index, record) in data.operations.iter().enumerate() {
        converter.convert(index, record);
    }

    converter.conversion
}

/// The current state of the converted space.
struct SpaceState {
    name: String,
    /// The legacy avatar file id. `None` means the default avatar.
    avatar_id: Option<FileId>,
    is_deleted: bool,
}

struct NoteState {
    space_id: SpaceId,
    /// Legacy ids of files that were attached to the note.
    ///
    /// The value is `true` if the file is already removed from the note.
    files: HashMap<FileId, bool>,
}

struct Converter<'a> {
    data: &'a LegacyData,
    groups: &'a HashMap<SpaceId, TargetGroup>,
    file_names: HashMap<&'a str, FileId>,
    uses: FileUses,
    /// Already created spaces.
    spaces: HashMap<SpaceId, SpaceState>,
    /// Already created notes.
    notes: HashMap<NoteId, NoteState>,
    /// New ids of already created files.
    files: HashMap<(FileId, Owner), FileId>,
    /// The creation time of the last converted operation.
    now: OffsetDateTime,
    conversion: Conversion,
}

impl Converter<'_> {
    fn convert(&mut self, index: usize, record: &model::OperationRecord) {
        let model::OperationRecord {
            id,
            created_at,
            operation,
        } = record;
        let (id, time) = (*id, *created_at);

        match operation {
            model::Operation::CreateSpace(space) | model::Operation::UpdateSpace(space) => {
                self.set_space(id, time, space);
            }
            model::Operation::DeleteSpace(space_id) => {
                if let Some(space) = self.spaces.get_mut(space_id) {
                    space.is_deleted = true;
                    self.push(id, *space_id, time, Operation::DeleteSpace(*space_id));
                }
            }
            model::Operation::CreateNote(note) | model::Operation::UpdateNote(note) => self.set_note(id, time, note),
            model::Operation::DeleteNote(note_id) => {
                if let Some(note) = self.notes.get(note_id) {
                    self.push(id, note.space_id, time, Operation::DeleteNote(*note_id));
                }
            }
            model::Operation::SetNoteFiles(note_id, files) => self.set_note_files(index, time, *note_id, files),
            model::Operation::CreateFile(file) => {
                // The avatar is created before its space. Such a file is created together with its first use.
                if let Some(owner) = self.uses.first_owners.get(&file.id).copied()
                    && self.spaces.contains_key(&self.uses.uses[&(file.id, owner)].space_id)
                {
                    self.create_file(id, time, file.id, owner);
                }
            }
            model::Operation::DeleteFile(file_id) => {
                let mut copies = self
                    .files
                    .iter()
                    .filter(|((legacy_id, _), _)| legacy_id == file_id)
                    .map(|((_, owner), new_id)| (*new_id, self.uses.uses[&(*file_id, *owner)].space_id))
                    .collect::<Vec<_>>();
                // The order of hash map items is random, but the conversion must be reproducible.
                copies.sort();

                for (new_id, space_id) in copies {
                    let id = if new_id == *file_id {
                        id
                    } else {
                        derive_id(id, &new_id.to_string())
                    };
                    self.push(id, space_id, time, Operation::DeleteFile(new_id));
                }
            }
        }
    }

    /// Splits the legacy space operation into the space and avatar operations.
    fn set_space(&mut self, id: Uuid, time: OffsetDateTime, legacy: &model::Space) {
        let Some(group) = self.groups.get(&legacy.id) else {
            return;
        };
        let avatar_id = custom_avatar(self.data, legacy.avatar_id);
        let space = Cow::Owned(Space {
            id: legacy.id.inner(),
            group_id: group.id.inner(),
            name: legacy.name.clone(),
            avatar_id: None,
            created_at: legacy.created_at,
            updated_at: legacy.updated_at,
            is_deleted: legacy.is_deleted,
        });

        let old = self.spaces.insert(
            legacy.id,
            SpaceState {
                name: legacy.name.clone(),
                avatar_id,
                is_deleted: legacy.is_deleted,
            },
        );
        match &old {
            None => self.push(id, legacy.id, time, Operation::CreateSpace(space)),
            Some(old) if old.name != legacy.name || old.is_deleted != legacy.is_deleted => {
                self.push(id, legacy.id, time, Operation::UpdateSpace(space));
            }
            Some(_) => {}
        }

        if old.and_then(|old| old.avatar_id) != avatar_id {
            let new_avatar_id = avatar_id.map(|avatar_id| self.use_file(time, avatar_id, Owner::Space(legacy.id)));
            self.push(
                derive_id(id, "avatar"),
                legacy.id,
                time,
                Operation::SetSpaceAvatar {
                    space_id: legacy.id,
                    avatar_id: new_avatar_id,
                },
            );
        }
    }

    fn set_note(&mut self, id: Uuid, time: OffsetDateTime, legacy: &model::Note) {
        // The note space never changes.
        let space_id = self.notes.get(&legacy.id).map_or(legacy.space_id, |note| note.space_id);
        if !self.groups.contains_key(&space_id) {
            return;
        }
        // The space is older than the operations history, so its creation was not recorded.
        if !self.spaces.contains_key(&space_id) {
            let Some(space) = self.data.spaces.get(&space_id) else {
                return;
            };
            let space = model::Space {
                is_deleted: false,
                ..space.clone()
            };
            self.set_space(derive_id(space_id.inner(), "create"), time, &space);
        }

        let owner = Owner::Note(legacy.id);
        let images = embedded_images(&legacy.text, &self.file_names);
        let mut text = legacy.text.clone();
        // Links are replaced from the end, so positions of the remaining links stay valid.
        for (range, file_id) in images.iter().rev() {
            let path = self.new_path(*file_id, owner);
            if path != self.data.files[file_id].path {
                text.replace_range(range.clone(), &format!("<{path}>"));
            }
        }
        let note = Cow::Owned(Note {
            id: legacy.id.inner(),
            text,
            created_at: legacy.created_at,
            updated_at: legacy.updated_at,
            space_id: space_id.inner(),
            is_deleted: legacy.is_deleted,
        });

        let operation = match self.notes.entry(legacy.id) {
            Entry::Occupied(_) => Operation::UpdateNote(note),
            Entry::Vacant(entry) => {
                entry.insert(NoteState {
                    space_id,
                    files: HashMap::new(),
                });
                Operation::CreateNote(note)
            }
        };
        self.push(id, space_id, time, operation);

        for (_, file_id) in images {
            self.attach_file(time, legacy.id, file_id);
        }
    }

    fn set_note_files(&mut self, index: usize, time: OffsetDateTime, note_id: NoteId, files: &[FileId]) {
        let Some(note) = self.notes.get(&note_id) else {
            return;
        };
        let space_id = note.space_id;
        let mut removed = note
            .files
            .iter()
            .filter(|(file_id, is_removed)| {
                // A removed file is never reattached. So, if the user attached the file again later, the removal is skipped.
                let is_reattached = self
                    .uses
                    .last_attached
                    .get(&(note_id, **file_id))
                    .is_some_and(|last_attached| index < *last_attached);
                // Pasted images were not listed as note files.
                let is_embedded = self.uses.uses[&(**file_id, Owner::Note(note_id))].is_embedded;

                !**is_removed && !files.contains(file_id) && !is_reattached && !is_embedded
            })
            .map(|(file_id, _)| *file_id)
            .collect::<Vec<_>>();
        removed.sort();

        for file_id in files.iter().filter(|id| self.data.files.contains_key(id)) {
            self.attach_file(time, note_id, *file_id);
        }
        for file_id in removed {
            let new_id = self.files[&(file_id, Owner::Note(note_id))];
            self.push(
                derive_id(new_id.inner(), "remove"),
                space_id,
                time,
                Operation::RemoveNoteFile {
                    note_id,
                    file_id: new_id,
                },
            );
            self.notes
                .get_mut(&note_id)
                .expect("note is created")
                .files
                .insert(file_id, true);
        }
    }

    /// Attaches the file to the note if it is not attached yet.
    fn attach_file(&mut self, time: OffsetDateTime, note_id: NoteId, file_id: FileId) {
        let note = self.notes.get_mut(&note_id).expect("note is created");
        let space_id = note.space_id;
        if note.files.contains_key(&file_id) {
            return;
        }
        note.files.insert(file_id, false);

        let new_id = self.use_file(time, file_id, Owner::Note(note_id));
        self.push(
            derive_id(new_id.inner(), "add"),
            space_id,
            time,
            Operation::AddNoteFile {
                note_id,
                file_id: new_id,
            },
        );
    }

    /// Returns the new file id. Creates the file if it is not created yet.
    fn use_file(&mut self, time: OffsetDateTime, file_id: FileId, owner: Owner) -> FileId {
        match self.files.get(&(file_id, owner)) {
            Some(new_id) => *new_id,
            None => {
                let new_id = self.new_file_id(file_id, owner);
                self.create_file(derive_id(new_id.inner(), "create"), time, file_id, owner)
            }
        }
    }

    fn create_file(&mut self, id: Uuid, time: OffsetDateTime, file_id: FileId, owner: Owner) -> FileId {
        let new_id = self.new_file_id(file_id, owner);
        if self.files.insert((file_id, owner), new_id).is_some() {
            return new_id;
        }

        let data = self.data;
        let legacy = &data.files[&file_id];
        let path = self.new_path(file_id, owner);
        let space_id = self.uses.uses[&(file_id, owner)].space_id;

        self.push(
            id,
            space_id,
            time,
            Operation::CreateFile(Cow::Owned(File::new(
                new_id.inner(),
                space_id.inner(),
                replace_id(&legacy.name, file_id, new_id),
                path.clone(),
                legacy.created_at,
                legacy.updated_at,
            ))),
        );
        self.conversion.files.push(MigratedFile {
            legacy_id: file_id,
            legacy_path: legacy.path.clone(),
            path,
        });

        new_id
    }

    fn new_file_id(&self, file_id: FileId, owner: Owner) -> FileId {
        if !self.uses.uses[&(file_id, owner)].is_copy {
            return file_id;
        }

        let owner_id = match owner {
            Owner::Note(id) => id.inner(),
            Owner::Space(id) => id.inner(),
        };

        derive_id(file_id.inner(), &owner_id.to_string()).into()
    }

    /// Returns the path of the migrated file.
    ///
    /// Files are placed in the `{group name}/{space id}` directory, like all new files.
    /// Images embedded in the note text stay where they are, because the note text contains their paths.
    fn new_path(&self, file_id: FileId, owner: Owner) -> String {
        let legacy_path = &self.data.files[&file_id].path;
        let file_use = &self.uses.uses[&(file_id, owner)];

        if file_use.is_embedded && !file_use.is_copy {
            return legacy_path.clone();
        }

        let new_id = self.new_file_id(file_id, owner);
        let mut name = replace_id(file_name(legacy_path), file_id, new_id);
        if !name.contains(&new_id.to_string()) {
            name = format!("{new_id}_{name}");
        }
        let dir = space_dir(self.groups[&file_use.space_id].name.as_ref(), file_use.space_id);

        format!("{dir}/{name}")
    }

    /// Adds the operation to the new history.
    ///
    /// The creation time is truncated to microseconds (the sync server precision).
    /// It is shifted by microseconds only if it is not greater than the previous one. For example, one legacy operation is split
    /// into several ones, but operations with the same time have no defined order.
    fn push(&mut self, id: Uuid, space_id: SpaceId, time: OffsetDateTime, operation: OperationOwned) {
        let time = time
            .replace_microsecond(time.microsecond())
            .expect("microsecond of the valid time is always valid");
        self.now = time.max(self.now + Duration::MICROSECOND);

        self.conversion.operations.push(ConvertedOperation {
            id,
            group_id: self.groups[&space_id].id,
            created_at: self.now,
            operation,
        });
    }
}

/// Returns the avatar file id or `None` if the avatar is the default one.
fn custom_avatar(data: &LegacyData, avatar_id: FileId) -> Option<FileId> {
    data.files
        .get(&avatar_id)
        .filter(|file| !file.is_default_avatar())
        .map(|file| file.id)
}

/// Derives the id of the new entity from the legacy one.
///
/// The same legacy id always produces the same new id.
fn derive_id(id: Uuid, name: &str) -> Uuid {
    Uuid::new_v5(&id, name.as_bytes())
}

/// Most file names contain the file id, so the file copy must have its own name.
fn replace_id(name: &str, old_id: FileId, new_id: FileId) -> String {
    name.replace(&old_id.to_string(), &new_id.to_string())
}

fn file_names(data: &LegacyData) -> HashMap<&str, FileId> {
    data.files
        .values()
        .filter(|file| !file.is_default_avatar())
        .map(|file| (file_name(&file.path), file.id))
        .collect()
}

/// Finds user images in the note text: `![alt](path)`.
///
/// Returns positions of image paths and image file ids.
fn embedded_images(text: &str, file_names: &HashMap<&str, FileId>) -> Vec<(Range<usize>, FileId)> {
    let mut images = Vec::new();
    let mut position = 0;

    while let Some(start) = text[position..].find("![") {
        position += start + 2;
        let Some(alt_end) = text[position..].find("](") else {
            break;
        };
        // The nearest image is needed: `![not an image ![](image.png)`.
        if text[position..position + alt_end].contains("![") {
            continue;
        }

        let destination = position + alt_end + 2;
        let rest = &text[destination..];
        let (range, path) = match rest.strip_prefix('<') {
            Some(rest) => {
                let Some(end) = rest.find('>') else { continue };
                (destination..destination + end + 2, &rest[..end])
            }
            None => {
                let Some(end) = rest.find(|c: char| c == ')' || c.is_whitespace()) else {
                    continue;
                };
                (destination..destination + end, &rest[..end])
            }
        };

        if let Some(file_id) = file_names.get(file_name(path)) {
            position = range.end;
            images.push((range, *file_id));
        }
    }

    images
}
