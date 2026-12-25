use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::profile::{Sync, UserContext, UserProfile};
use futures::channel::oneshot;
use tokio::fs;
use url::Url;
use web_client::Client;

use crate::dataans::DataansError;

// TODO: Introduce `WebServiceError`.

pub const PROFILE_FILE_NAME: &str = "profile.json";

pub struct WebService {
    profile_path: PathBuf,
    user_profile: Mutex<Option<UserProfile>>,
    /// Notified on the next sign-in.
    sign_in_listeners: Mutex<Vec<oneshot::Sender<()>>>,
}

impl WebService {
    pub async fn new(base_path: &Path) -> Result<Self, DataansError> {
        let profile_path = base_path.join(PROFILE_FILE_NAME);

        let user_profile = if profile_path.exists() {
            Some(serde_json::from_slice(&fs::read(&profile_path).await?)?)
        } else {
            None
        };

        Ok(Self {
            profile_path,
            user_profile: Mutex::new(user_profile),
            sign_in_listeners: Mutex::new(Vec::new()),
        })
    }

    pub async fn authorize(&self, profile: UserProfile) -> Result<(), DataansError> {
        fs::write(&self.profile_path, serde_json::to_vec(&profile)?).await?;

        *self.user_profile.lock().unwrap() = Some(profile);

        for listener in self.sign_in_listeners.lock().unwrap().drain(..) {
            // The listener may be gone: nobody waits for the sign-in anymore.
            let _ = listener.send(());
        }

        Ok(())
    }

    /// Returns a receiver that is notified on the next sign-in.
    pub fn next_sign_in(&self) -> oneshot::Receiver<()> {
        let (sender, receiver) = oneshot::channel();
        self.sign_in_listeners.lock().unwrap().push(sender);

        receiver
    }

    pub async fn sign_out(&self) -> Result<(), DataansError> {
        if !self.profile_path.exists() {
            return Err(DataansError::UserNotSignedIn);
        }

        fs::remove_file(&self.profile_path).await?;
        *self.user_profile.lock().unwrap() = None;

        Ok(())
    }

    pub fn user_profile(&self) -> Option<UserProfile> {
        self.user_profile.lock().unwrap().clone()
    }

    /// Creates the sync server client for the signed-in user.
    pub fn client(&self) -> Result<Arc<Client>, DataansError> {
        let UserProfile {
            auth_token,
            sync_config,
        } = self.user_profile().ok_or(DataansError::UserNotSignedIn)?;

        Ok(Arc::new(Client::new(
            Url::from(sync_config.url),
            String::from(auth_token).into(),
        )?))
    }

    pub async fn user_context(&self) -> Result<Option<UserContext>, DataansError> {
        if self.profile_path.exists() {
            let UserProfile {
                sync_config,
                auth_token: _,
            } = serde_json::from_slice(&fs::read(&self.profile_path).await?)?;

            Ok(Some(UserContext { sync_config }))
        } else {
            Ok(None)
        }
    }

    pub async fn set_sync_options(&self, sync_config: Sync) -> Result<UserContext, DataansError> {
        let mut user_profile: UserProfile = serde_json::from_slice(&fs::read(&self.profile_path).await?)?;
        user_profile.sync_config = sync_config;

        fs::write(&self.profile_path, serde_json::to_vec(&user_profile)?).await?;

        let user_context = UserContext {
            sync_config: user_profile.sync_config.clone(),
        };

        *self.user_profile.lock().unwrap() = Some(user_profile);

        Ok(user_context)
    }
}
