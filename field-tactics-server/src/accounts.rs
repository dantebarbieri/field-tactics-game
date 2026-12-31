//! Shared accounts (games.danteb.com/accounts): sign-in, rated matches and the
//! accounts queue. Everything here is off unless `ACCOUNTS_INTERNAL_URL` is
//! set; without it the server behaves exactly as it did before accounts.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode, header};
use game_accounts::Player;
use game_accounts::auth::AuthError;
use game_accounts::client::{AccountsClient, BackgroundTasks, ClientConfig, ClientError};
use game_accounts::protocol::BotProfile;
use uuid::Uuid;

use crate::bots;

use crate::http::ApiError;
use crate::room::PenaltyGate;

/// The accounts connection of a running server.
pub struct Accounts {
    client: AccountsClient,
    public_url: String,
    tasks: Mutex<Option<BackgroundTasks>>,
    /// The game's bot accounts, by strategy (`GET /internal/v1/bots`).
    bots: RwLock<Vec<BotProfile>>,
    bot_refresh: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

/// How often the bot accounts are fetched again.
const BOT_REFRESH: Duration = Duration::from_secs(300);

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
            bots: RwLock::new(Vec::new()),
            bot_refresh: Mutex::new(None),
        })
    }

    /// Fetches the game's bot accounts, falling back to the last copy
    /// cached in `STATE_DIR` when accounts cannot be reached.
    pub async fn load_bots(&self) {
        let bots = match self.client.refresh_bots().await {
            Ok(bots) => bots,
            Err(error) => {
                tracing::warn!(%error, "could not fetch the bot accounts; using the cached ones");
                match self.client.bots().await {
                    Ok(bots) => bots,
                    Err(error) => {
                        tracing::error!(%error, "could not read the cached bot accounts");
                        return;
                    }
                }
            }
        };
        tracing::info!(bots = bots.len(), "bot accounts loaded");
        *self.bots.write().unwrap_or_else(PoisonError::into_inner) = bots;
    }

    /// The account (and name) of a bot strategy at this server's version.
    pub fn bot_account(&self, strategy: &str) -> Option<(Uuid, String)> {
        self.bots
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|b| b.strategy == strategy && b.strategy_version == bots::STRATEGY_VERSION)
            .map(|b| (b.account_id, b.name.clone()))
    }

    /// The strategy behind a bot account.
    pub fn bot_strategy(&self, account: Uuid) -> Option<String> {
        self.bots
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|b| b.account_id == account && b.strategy_version == bots::STRATEGY_VERSION)
            .map(|b| b.strategy.clone())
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

    /// Starts delivery, health polling, the event stream and the bot
    /// account refresh.
    pub(crate) fn start(self: &Arc<Self>) {
        let tasks = self.client.start();
        *self.tasks.lock().unwrap_or_else(PoisonError::into_inner) = Some(tasks);
        let weak = Arc::downgrade(self);
        let refresh = tokio::spawn(async move {
            loop {
                tokio::time::sleep(BOT_REFRESH).await;
                let Some(accounts) = weak.upgrade() else {
                    break;
                };
                accounts.load_bots().await;
            }
        });
        *self
            .bot_refresh
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(refresh);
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
        if let Some(refresh) = self
            .bot_refresh
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            refresh.abort();
        }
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

pub const UNAVAILABLE: (&str, &str) = (
    "accounts_unavailable",
    "sign-in is briefly unavailable; try again in a moment",
);

/// The token could not be checked: this server is reconnecting to accounts or
/// does not have the signing key yet. That says nothing about the player.
pub fn is_unchecked(error: &AuthError) -> bool {
    matches!(error, AuthError::NeedsSnapshot | AuthError::UnknownKey)
}

fn auth_error(error: AuthError) -> ApiError {
    if is_unchecked(&error) {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            UNAVAILABLE.0,
            UNAVAILABLE.1,
        )
    } else {
        sign_in_required()
    }
}
