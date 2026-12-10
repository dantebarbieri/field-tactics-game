//! Shared accounts (accounts.danteb.com): sign-in, rated matches and the
//! accounts queue. Everything here is off unless `ACCOUNTS_INTERNAL_URL` is
//! set; without it the server behaves exactly as it did before accounts.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use axum::http::{HeaderMap, StatusCode, header};
use game_accounts::Player;
use game_accounts::auth::AuthError;
use game_accounts::client::{AccountsClient, BackgroundTasks, ClientConfig, ClientError};

use crate::http::ApiError;
use crate::room::PenaltyGate;

/// The accounts connection of a running server.
pub struct Accounts {
    client: AccountsClient,
    public_url: String,
    tasks: Mutex<Option<BackgroundTasks>>,
}

impl Accounts {
    /// Connects using the `ACCOUNTS_*` environment. `Ok(None)` when
    /// `ACCOUNTS_INTERNAL_URL` is unset or empty: accounts stay off.
    pub async fn from_env(state_dir: Option<&Path>) -> Result<Option<Arc<Accounts>>, ClientError> {
        let internal_url = std::env::var("ACCOUNTS_INTERNAL_URL").unwrap_or_default();
        if internal_url.trim().is_empty() {
            return Ok(None);
        }
        let required = |key: &str| {
            std::env::var(key)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .ok_or_else(|| ClientError::Config(format!("{key} must be set")))
        };
        let state_dir = state_dir.ok_or_else(|| {
            ClientError::Config("accounts need STATE_DIR (the match ledger lives there)".into())
        })?;
        let credential_file = required("ACCOUNTS_CREDENTIAL_FILE")?;
        let credential = std::fs::read_to_string(&credential_file)
            .map_err(|e| ClientError::Config(format!("{credential_file}: {e}")))?
            .trim()
            .to_owned();
        let public_url = required("ACCOUNTS_PUBLIC_URL")?;
        let client = AccountsClient::connect(ClientConfig {
            internal_url,
            public_url: public_url.clone(),
            game_id: std::env::var("ACCOUNTS_GAME_ID")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| "stratego".to_string()),
            credential,
            state_dir: state_dir.to_path_buf(),
        })
        .await?;
        Ok(Some(Accounts::new(client, &public_url)))
    }

    pub fn new(client: AccountsClient, public_url: &str) -> Arc<Accounts> {
        Arc::new(Accounts {
            client,
            public_url: public_url.trim_end_matches('/').to_string(),
            tasks: Mutex::new(None),
        })
    }

    pub fn client(&self) -> &AccountsClient {
        &self.client
    }

    /// Where browsers sign in.
    pub fn public_url(&self) -> &str {
        &self.public_url
    }

    /// Whether forfeits may be applied: only while accounts is reachable.
    pub fn penalty_gate(&self) -> PenaltyGate {
        let client = self.client.clone();
        Arc::new(move || client.penalties_allowed())
    }

    /// Starts delivery, health polling and the event stream.
    pub(crate) fn start(&self) {
        let tasks = self.client.start();
        *self.tasks.lock().unwrap_or_else(PoisonError::into_inner) = Some(tasks);
    }

    /// Records a clean shutdown (so the downtime is credited back to
    /// clocks) and stops the background tasks.
    pub async fn shutdown(&self) {
        if let Err(error) = self
            .client
            .store()
            .record_shutdown(game_accounts::client::unix_now())
            .await
        {
            tracing::error!(%error, "could not record the shutdown with accounts");
        }
        self.tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }

    /// The signed-in player behind an `Authorization: Bearer` header.
    pub fn player(&self, headers: &HeaderMap) -> Result<Player, ApiError> {
        let token = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| {
                v.strip_prefix("Bearer ")
                    .or_else(|| v.strip_prefix("bearer "))
            })
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or_else(sign_in_required)?;
        self.client.verify(token).map_err(auth_error)
    }
}

pub fn sign_in_required() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "sign_in_required",
        "sign in to play online",
    )
}

fn auth_error(error: AuthError) -> ApiError {
    match error {
        AuthError::NeedsSnapshot => ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "accounts_unavailable",
            "sign-in is briefly unavailable; try again in a moment",
        ),
        _ => sign_in_required(),
    }
}
