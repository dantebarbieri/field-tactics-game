//! Which game is being played, and one handle that works for either.
//!
//! The two modes keep separate boards, rosters and rules. Everything that has
//! to hold a game without caring which mode it is (a server room, the WASM
//! bridge) goes through `AnyGame`, so the mode is chosen in exactly one place
//! and a view or record always says which mode it belongs to.

use serde::de::IntoDeserializer;
use serde::{Deserialize, Serialize};

use crate::bot::{Bot as DsBot, Difficulty};
use crate::game::{
    self as ds, Game as DsGame, GameError, GameRecord as DsRecord, GameResult, Phase,
};
use crate::stratego::{self, Game as StGame};
use crate::types::{Move as DsMove, PieceKind, Player, Pos as DsPos};
use crate::view::PlayerView as DsView;

/// The playable modes. `FieldTactics` is the DS rule set and the default for
/// anything saved before Stratego existed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Variant {
    #[default]
    FieldTactics,
    Stratego,
}

impl Variant {
    pub const ALL: [Variant; 2] = [Variant::FieldTactics, Variant::Stratego];

    pub fn name(self) -> &'static str {
        match self {
            Variant::FieldTactics => "field_tactics",
            Variant::Stratego => "stratego",
        }
    }

    pub fn from_name(name: &str) -> Option<Variant> {
        Variant::ALL.into_iter().find(|v| v.name() == name)
    }
}

fn parse_kind<K: for<'de> Deserialize<'de>>(name: &str) -> Result<K, GameError> {
    K::deserialize(IntoDeserializer::<serde::de::value::Error>::into_deserializer(name))
        .map_err(|_| GameError::UnknownPiece)
}

/// The rules of either mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum AnyRules {
    Ds(ds::RuleSet),
    Stratego(stratego::RuleSet),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum AnyView {
    Ds(DsView),
    Stratego(stratego::PlayerView),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum AnyReport {
    Ds(ds::MoveReport),
    Stratego(stratego::MoveReport),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum AnyRecord {
    Ds(DsRecord),
    Stratego(stratego::GameRecord),
}

impl AnyView {
    pub fn variant(&self) -> Variant {
        match self {
            AnyView::Ds(_) => Variant::FieldTactics,
            AnyView::Stratego(_) => Variant::Stratego,
        }
    }

    pub fn phase(&self) -> Phase {
        match self {
            AnyView::Ds(view) => view.phase,
            AnyView::Stratego(view) => view.phase,
        }
    }

    pub fn viewer(&self) -> Option<Player> {
        match self {
            AnyView::Ds(view) => view.viewer,
            AnyView::Stratego(view) => view.viewer,
        }
    }

    pub fn turn(&self) -> Option<Player> {
        match self {
            AnyView::Ds(view) => view.turn,
            AnyView::Stratego(view) => view.turn,
        }
    }

    pub fn result(&self) -> Option<GameResult> {
        match self {
            AnyView::Ds(view) => view.result,
            AnyView::Stratego(view) => view.result,
        }
    }

    /// The legal moves as `(from, to)` row/column pairs.
    pub fn legal_cells(&self) -> Vec<((u8, u8), (u8, u8))> {
        match self {
            AnyView::Ds(view) => view
                .legal_moves
                .iter()
                .map(|m| ((m.from.row(), m.from.col()), (m.to.row(), m.to.col())))
                .collect(),
            AnyView::Stratego(view) => view
                .legal_moves
                .iter()
                .map(|m| ((m.from.row(), m.from.col()), (m.to.row(), m.to.col())))
                .collect(),
        }
    }
}

impl AnyRecord {
    pub fn variant(&self) -> Variant {
        match self {
            AnyRecord::Ds(_) => Variant::FieldTactics,
            AnyRecord::Stratego(_) => Variant::Stratego,
        }
    }

    pub fn action_count(&self) -> usize {
        match self {
            AnyRecord::Ds(record) => record.actions.len(),
            AnyRecord::Stratego(record) => record.actions.len(),
        }
    }

    /// The fully revealed view before the first action and after each one:
    /// `action_count() + 1` frames. Replays of finished games only.
    pub fn replay_frames(&self) -> Result<Vec<AnyView>, GameError> {
        Ok(match self {
            AnyRecord::Ds(record) => {
                let mut game = DsGame::from_record_until(record, 0)?;
                let mut frames = vec![AnyView::Ds(game.view_revealed())];
                for action in &record.actions {
                    game.apply(*action)?;
                    frames.push(AnyView::Ds(game.view_revealed()));
                }
                frames
            }
            AnyRecord::Stratego(record) => {
                let mut game = StGame::from_record_until(record, 0)?;
                let mut frames = vec![AnyView::Stratego(game.view_revealed())];
                for action in &record.actions {
                    game.apply(*action)?;
                    frames.push(AnyView::Stratego(game.view_revealed()));
                }
                frames
            }
        })
    }

    /// The public report of every move, in order. Moves are the only actions
    /// before the last one, so report `i` belongs to action `i`. Reports carry
    /// no hidden piece types (a Stratego fight names both, as it does live).
    pub fn move_reports(&self) -> Result<Vec<AnyReport>, GameError> {
        let mut reports = Vec::new();
        match self {
            AnyRecord::Ds(record) => {
                let mut game = DsGame::from_record_until(record, 0)?;
                for action in &record.actions {
                    if let ds::Action::Move { player, mv } = *action {
                        reports.push(AnyReport::Ds(game.play(player, mv)?));
                    } else {
                        game.apply(*action)?;
                    }
                }
            }
            AnyRecord::Stratego(record) => {
                let mut game = StGame::from_record_until(record, 0)?;
                for action in &record.actions {
                    if let stratego::Action::Move { player, mv } = *action {
                        reports.push(AnyReport::Stratego(game.play(player, mv)?));
                    } else {
                        game.apply(*action)?;
                    }
                }
            }
        }
        Ok(reports)
    }

    /// A short human-readable description of each action, in order.
    pub fn action_labels(&self) -> Vec<String> {
        fn label(player: Player, what: String) -> String {
            let name = match player {
                Player::South => "South",
                Player::North => "North",
            };
            format!("{name} {what}")
        }
        fn cells(from: (u8, u8), to: (u8, u8)) -> String {
            format!("moves {},{} → {},{}", from.0, from.1, to.0, to.1)
        }
        match self {
            AnyRecord::Ds(record) => record
                .actions
                .iter()
                .map(|action| match *action {
                    ds::Action::Move { player, mv } => label(
                        player,
                        cells((mv.from.row(), mv.from.col()), (mv.to.row(), mv.to.col())),
                    ),
                    ds::Action::Resign { player } => label(player, "resigns".into()),
                    ds::Action::Timeout { player } => label(player, "runs out of time".into()),
                })
                .collect(),
            AnyRecord::Stratego(record) => record
                .actions
                .iter()
                .map(|action| match *action {
                    stratego::Action::Move { player, mv } => label(
                        player,
                        cells((mv.from.row(), mv.from.col()), (mv.to.row(), mv.to.col())),
                    ),
                    stratego::Action::Resign { player } => label(player, "resigns".into()),
                    stratego::Action::Timeout { player } => {
                        label(player, "runs out of time".into())
                    }
                })
                .collect(),
        }
    }
}

impl AnyRules {
    pub fn variant(&self) -> Variant {
        match self {
            AnyRules::Ds(_) => Variant::FieldTactics,
            AnyRules::Stratego(_) => Variant::Stratego,
        }
    }
}

/// A game in progress in either mode.
#[derive(Debug, Clone)]
pub enum AnyGame {
    Ds(Box<DsGame>),
    Stratego(Box<StGame>),
}

fn ds_pos(row: u8, col: u8) -> Result<DsPos, GameError> {
    DsPos::new(row, col).ok_or(GameError::OffBoard)
}

fn st_pos(row: u8, col: u8) -> Result<stratego::Pos, GameError> {
    stratego::Pos::new(row, col).ok_or(GameError::OffBoard)
}

impl AnyGame {
    pub fn new_ds(rules: ds::RuleSet, seed: u64) -> AnyGame {
        AnyGame::Ds(Box::new(DsGame::new(rules, seed)))
    }

    pub fn new_stratego(rules: stratego::RuleSet, seed: u64) -> AnyGame {
        AnyGame::Stratego(Box::new(StGame::new(rules, seed)))
    }

    /// A fresh game in the same mode with the same rules (a rematch).
    pub fn rematch(&self, seed: u64) -> AnyGame {
        match self {
            AnyGame::Ds(game) => AnyGame::Ds(Box::new(DsGame::new(*game.rules(), seed))),
            AnyGame::Stratego(game) => {
                AnyGame::Stratego(Box::new(StGame::new(*game.rules(), seed)))
            }
        }
    }

    pub fn from_record(record: &AnyRecord) -> Result<AnyGame, GameError> {
        Ok(match record {
            AnyRecord::Ds(record) => AnyGame::Ds(Box::new(DsGame::from_record(record)?)),
            AnyRecord::Stratego(record) => {
                AnyGame::Stratego(Box::new(StGame::from_record(record)?))
            }
        })
    }

    /// Replays only the first `actions` actions of a record.
    pub fn from_record_until(record: &AnyRecord, actions: usize) -> Result<AnyGame, GameError> {
        Ok(match record {
            AnyRecord::Ds(record) => {
                AnyGame::Ds(Box::new(DsGame::from_record_until(record, actions)?))
            }
            AnyRecord::Stratego(record) => {
                AnyGame::Stratego(Box::new(StGame::from_record_until(record, actions)?))
            }
        })
    }

    pub fn variant(&self) -> Variant {
        match self {
            AnyGame::Ds(_) => Variant::FieldTactics,
            AnyGame::Stratego(_) => Variant::Stratego,
        }
    }

    pub fn rules(&self) -> AnyRules {
        match self {
            AnyGame::Ds(game) => AnyRules::Ds(*game.rules()),
            AnyGame::Stratego(game) => AnyRules::Stratego(*game.rules()),
        }
    }

    pub fn phase(&self) -> Phase {
        match self {
            AnyGame::Ds(game) => game.phase(),
            AnyGame::Stratego(game) => game.phase(),
        }
    }

    pub fn turn(&self) -> Player {
        match self {
            AnyGame::Ds(game) => game.turn(),
            AnyGame::Stratego(game) => game.turn(),
        }
    }

    pub fn first(&self) -> Option<Player> {
        match self {
            AnyGame::Ds(game) => game.first(),
            AnyGame::Stratego(game) => game.first(),
        }
    }

    pub fn ply(&self) -> u32 {
        match self {
            AnyGame::Ds(game) => game.ply(),
            AnyGame::Stratego(game) => game.ply(),
        }
    }

    pub fn result(&self) -> Option<GameResult> {
        match self {
            AnyGame::Ds(game) => game.result(),
            AnyGame::Stratego(game) => game.result(),
        }
    }

    /// What `viewer` may see. This is the only way game state leaves the core
    /// for a player; `None` is a spectator.
    pub fn view(&self, viewer: Option<Player>) -> AnyView {
        match self {
            AnyGame::Ds(game) => AnyView::Ds(game.view(viewer)),
            AnyGame::Stratego(game) => AnyView::Stratego(game.view(viewer)),
        }
    }

    /// Every piece shown. For replays and post-game review only: never send
    /// this to a player mid-game.
    pub fn view_revealed(&self) -> AnyView {
        match self {
            AnyGame::Ds(game) => AnyView::Ds(game.view_revealed()),
            AnyGame::Stratego(game) => AnyView::Stratego(game.view_revealed()),
        }
    }

    pub fn record(&self) -> Option<AnyRecord> {
        match self {
            AnyGame::Ds(game) => game.record().map(AnyRecord::Ds),
            AnyGame::Stratego(game) => game.record().map(AnyRecord::Stratego),
        }
    }

    /// A fingerprint of the complete state, hidden parts and RNG included:
    /// FNV-1a over the debug form. Two games that hash alike are, for every
    /// practical purpose, the same game. It is for detecting a damaged log or
    /// an engine that replays differently, not for security.
    pub fn state_hash(&self) -> u64 {
        let text = format!("{self:?}");
        text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// Plays a move given as row/column pairs, whichever board it is for.
    pub fn play_cells(
        &mut self,
        player: Player,
        from: (u8, u8),
        to: (u8, u8),
    ) -> Result<AnyReport, GameError> {
        match self {
            AnyGame::Ds(game) => {
                let mv = DsMove {
                    from: ds_pos(from.0, from.1)?,
                    to: ds_pos(to.0, to.1)?,
                };
                game.play(player, mv).map(AnyReport::Ds)
            }
            AnyGame::Stratego(game) => {
                let mv = stratego::Move {
                    from: st_pos(from.0, from.1)?,
                    to: st_pos(to.0, to.1)?,
                };
                game.play(player, mv).map(AnyReport::Stratego)
            }
        }
    }

    pub fn resign(&mut self, player: Player) -> Result<(), GameError> {
        match self {
            AnyGame::Ds(game) => game.resign(player),
            AnyGame::Stratego(game) => game.resign(player),
        }
    }

    pub fn end_by_timeout(&mut self, player: Player) -> Result<(), GameError> {
        match self {
            AnyGame::Ds(game) => game.end_by_timeout(player),
            AnyGame::Stratego(game) => game.end_by_timeout(player),
        }
    }

    /// Places one piece. `kind` is the wire name of this mode's piece type.
    pub fn setup_place(
        &mut self,
        player: Player,
        kind: &str,
        row: u8,
        col: u8,
    ) -> Result<(), GameError> {
        match self {
            AnyGame::Ds(game) => {
                let kind: PieceKind = parse_kind(kind)?;
                game.setup_place(player, kind, ds_pos(row, col)?)
            }
            AnyGame::Stratego(game) => {
                let kind: stratego::Kind = parse_kind(kind)?;
                game.setup_place(player, kind, st_pos(row, col)?)
            }
        }
    }

    pub fn setup_remove(&mut self, player: Player, row: u8, col: u8) -> Result<(), GameError> {
        match self {
            AnyGame::Ds(game) => game.setup_remove(player, ds_pos(row, col)?).map(|_| ()),
            AnyGame::Stratego(game) => game.setup_remove(player, st_pos(row, col)?).map(|_| ()),
        }
    }

    pub fn setup_clear(&mut self, player: Player) -> Result<(), GameError> {
        match self {
            AnyGame::Ds(game) => game.setup_clear(player),
            AnyGame::Stratego(game) => game.setup_clear(player),
        }
    }

    pub fn setup_random_fill(&mut self, player: Player) -> Result<(), GameError> {
        match self {
            AnyGame::Ds(game) => game.setup_random_fill(player),
            AnyGame::Stratego(game) => game.setup_random_fill(player),
        }
    }

    pub fn setup_ready(&mut self, player: Player) -> Result<(), GameError> {
        match self {
            AnyGame::Ds(game) => game.setup_ready(player),
            AnyGame::Stratego(game) => game.setup_ready(player),
        }
    }

    pub fn setup_unready(&mut self, player: Player) -> Result<(), GameError> {
        match self {
            AnyGame::Ds(game) => game.setup_unready(player),
            AnyGame::Stratego(game) => game.setup_unready(player),
        }
    }
}

/// A computer player for either mode. Like the bots it wraps, every decision
/// is a pure function of the seed, the ply, the seat and the views it was
/// shown on its own turns, so [`AnyBot::resume`] rebuilds it exactly.
#[derive(Debug, Clone)]
pub enum AnyBot {
    Ds(Box<DsBot>),
    Stratego(Box<stratego::Bot>),
}

impl AnyBot {
    pub fn new(variant: Variant, difficulty: Difficulty, me: Player, seed: u64) -> AnyBot {
        match variant {
            Variant::FieldTactics => AnyBot::Ds(Box::new(DsBot::new(difficulty, me, seed))),
            Variant::Stratego => {
                AnyBot::Stratego(Box::new(stratego::Bot::new(difficulty, me, seed)))
            }
        }
    }

    /// The bot as it would be after the first `actions` actions of `record`.
    pub fn resume(
        difficulty: Difficulty,
        me: Player,
        seed: u64,
        record: &AnyRecord,
        actions: usize,
    ) -> Result<AnyBot, GameError> {
        Ok(match record {
            AnyRecord::Ds(record) => AnyBot::Ds(Box::new(DsBot::resume(
                difficulty, me, seed, record, actions,
            )?)),
            AnyRecord::Stratego(record) => AnyBot::Stratego(Box::new(stratego::Bot::resume(
                difficulty, me, seed, record, actions,
            )?)),
        })
    }

    pub fn variant(&self) -> Variant {
        match self {
            AnyBot::Ds(_) => Variant::FieldTactics,
            AnyBot::Stratego(_) => Variant::Stratego,
        }
    }

    pub fn difficulty(&self) -> Difficulty {
        match self {
            AnyBot::Ds(bot) => bot.difficulty(),
            AnyBot::Stratego(bot) => bot.difficulty(),
        }
    }

    /// The move for `view` as `(from, to)` row/column pairs, or `None` when
    /// it is not this bot's turn or the view is of the other mode.
    pub fn choose_cells(&mut self, view: &AnyView) -> Option<((u8, u8), (u8, u8))> {
        match (self, view) {
            (AnyBot::Ds(bot), AnyView::Ds(view)) => bot
                .choose_move(view)
                .map(|m| ((m.from.row(), m.from.col()), (m.to.row(), m.to.col()))),
            (AnyBot::Stratego(bot), AnyView::Stratego(view)) => bot
                .choose_move(view)
                .map(|m| ((m.from.row(), m.from.col()), (m.to.row(), m.to.col()))),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_serialize_as_snake_case_names() {
        assert_eq!(
            serde_json::to_string(&Variant::FieldTactics).unwrap(),
            "\"field_tactics\""
        );
        assert_eq!(
            serde_json::to_string(&Variant::Stratego).unwrap(),
            "\"stratego\""
        );
        assert_eq!(Variant::from_name("stratego"), Some(Variant::Stratego));
        assert_eq!(Variant::from_name("checkers"), None);
        assert_eq!(Variant::default(), Variant::FieldTactics);
    }

    #[test]
    fn views_and_records_say_which_mode_they_belong_to() {
        let mut ds = AnyGame::new_ds(ds::RuleSet::default(), 1);
        let mut st = AnyGame::new_stratego(stratego::RuleSet::default(), 1);
        for game in [&mut ds, &mut st] {
            for player in Player::BOTH {
                game.setup_random_fill(player).unwrap();
                game.setup_ready(player).unwrap();
            }
        }
        for (game, variant) in [(&ds, "field_tactics"), (&st, "stratego")] {
            let view = serde_json::to_value(game.view(Some(Player::South))).unwrap();
            assert_eq!(view["variant"], variant);
            let record = serde_json::to_value(game.record().unwrap()).unwrap();
            assert_eq!(record["variant"], variant);
        }
    }

    #[test]
    fn records_saved_before_stratego_still_parse_as_field_tactics() {
        let game = DsGame::new_random(ds::RuleSet::default(), 5);
        let mut record = serde_json::to_value(game.record().unwrap()).unwrap();
        record.as_object_mut().unwrap().remove("variant");
        let parsed: DsRecord = serde_json::from_value(record).unwrap();
        assert_eq!(parsed.variant, Variant::FieldTactics);
    }

    #[test]
    fn piece_names_belong_to_one_mode() {
        let mut ds = AnyGame::new_ds(ds::RuleSet::default(), 2);
        let mut st = AnyGame::new_stratego(stratego::RuleSet::default(), 2);
        assert_eq!(
            ds.setup_place(Player::South, "st_scout", 5, 0),
            Err(GameError::UnknownPiece)
        );
        assert_eq!(
            st.setup_place(Player::South, "tank", 9, 0),
            Err(GameError::UnknownPiece)
        );
        assert_eq!(st.setup_place(Player::South, "st_scout", 9, 0), Ok(()));
        assert_eq!(
            st.setup_place(Player::South, "st_scout", 10, 0),
            Err(GameError::OffBoard)
        );
        assert_eq!(ds.setup_place(Player::South, "tank", 5, 0), Ok(()));
    }
}
