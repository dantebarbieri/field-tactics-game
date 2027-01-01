//! Field Tactics rules core.

pub mod board;
pub mod bot;
pub mod combat;
pub mod game;
pub mod hints;
pub mod movegen;
pub mod review;
pub mod rng;
pub mod sim;
pub mod stratego;
pub mod types;
pub mod variant;
pub mod view;

pub use bot::{Bot, Difficulty};
pub use combat::Outcome;
pub use game::{
    Action, CombatReport, EndReason, Game, GameError, GameRecord, GameResult, HqEntry, LayoutEntry,
    MoveReport, Phase, Piece, PieceRef, RuleSet, VictoryRules,
};
pub use movegen::LateralMovement;
pub use types::{Move, PerPlayer, PieceKind, Player, Pos};
pub use variant::{AnyBot, AnyGame, AnyRecord, AnyReport, AnyRules, AnyView, Variant};
pub use view::{PlayerView, YourFlag};

use serde::Serialize;

/// How settled the rules are. `Confirmed` means every rule follows the DS
/// game's own in-game rules text; the few remaining assumptions are listed in
/// docs/RULES-DECISIONS.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RulesStatus {
    Unconfirmed,
    Confirmed,
}

pub const RULES_STATUS: RulesStatus = RulesStatus::Confirmed;

/// The engine revision a stored game log was written by. Bump it whenever a
/// change could make an old log replay differently (rules, move generation,
/// combat, or the bots' choices from the same seed), so a server never
/// resumes a game under different rules than it started with.
///
/// 1: the original engine. 2: bots draw from a fresh generator per decision
/// and rebuild their memory from their own views.
pub const RULES_REV: u32 = 2;

#[derive(Debug, Clone, Serialize)]
pub struct BuildInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub rules_status: RulesStatus,
}

pub fn build_info() -> BuildInfo {
    BuildInfo {
        name: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        rules_status: RULES_STATUS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_info_reports_confirmed_rules() {
        let json = serde_json::to_string(&build_info()).unwrap();
        assert!(json.contains("\"rules_status\":\"confirmed\""));
        assert!(json.contains("field-tactics-core"));
    }
}
