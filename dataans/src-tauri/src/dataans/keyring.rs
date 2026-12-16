//! In-memory storage of sync device group keys.
//!
//! All groups are loaded into memory on the app start.
//! Group keys are derived from the group master key stored in the local database, so the user does not need to type the group password again.
//!
//! Read more: [Sync Device Groups][1], section "Encryption key derivation".
//!
//! [1]: ../../../../doc/sync_groups.md#encryption-key-derivation

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use common::group::Id as GroupId;
use dataans_crypto::{GroupKeys, MasterKey};

/// Keys of all known sync device groups.
#[derive(Default)]
pub struct Keyring {
    groups: RwLock<HashMap<GroupId, Arc<GroupKeys>>>,
}

impl Keyring {
    /// Derives the group keys from the master key and adds them to the keyring.
    pub fn add(&self, group_id: GroupId, group_name: &str, master_key: &MasterKey) {
        let keys = Arc::new(GroupKeys::from_master_key(group_name, master_key));

        self.groups
            .write()
            .expect("keyring lock should not be poisoned")
            .insert(group_id, keys);
    }

    /// Removes the group keys from the keyring.
    pub fn remove(&self, group_id: GroupId) {
        self.groups
            .write()
            .expect("keyring lock should not be poisoned")
            .remove(&group_id);
    }

    /// Returns the group keys.
    pub fn get(&self, group_id: GroupId) -> Option<Arc<GroupKeys>> {
        self.groups
            .read()
            .expect("keyring lock should not be poisoned")
            .get(&group_id)
            .cloned()
    }
}
