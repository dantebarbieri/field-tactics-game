//! Rules of the classic 40-piece Stratego mode (Hasbro 1999 instructions).

use field_tactics_core::stratego::{
    self, Game, Kind, Move, Pos, RuleSet, SETUP_ROWS, resolve, roster_total,
};
use field_tactics_core::{EndReason, GameError, Outcome, Phase, Player};

use Kind::*;
use Player::{North, South};

fn p(row: u8, col: u8) -> Pos {
    Pos::new(row, col).unwrap()
}

fn mv(from: Pos, to: Pos) -> Move {
    Move { from, to }
}

/// A position with both Flags parked out of the way, plus `pieces`.
fn position(first: Player, pieces: &[(Player, Kind, Pos)]) -> Game {
    let mut all = vec![(South, Flag, p(9, 9)), (North, Flag, p(0, 9))];
    all.extend_from_slice(pieces);
    Game::custom(RuleSet::default(), first, &all).unwrap()
}

fn has_move(game: &Game, player: Player, from: Pos, to: Pos) -> bool {
    game.legal_moves(player).contains(&mv(from, to))
}

#[test]
fn a_full_setup_is_forty_pieces_on_your_own_four_rows() {
    let mut game = Game::new(RuleSet::default(), 11);
    assert_eq!(roster_total(), 40);
    // A square outside your four rows is refused.
    assert_eq!(
        game.setup_place(South, Scout, p(5, 0)),
        Err(GameError::OutsideYourHalf)
    );
    assert_eq!(
        game.setup_place(North, Scout, p(6, 0)),
        Err(GameError::OutsideYourHalf)
    );
    game.setup_place(South, Scout, p(6, 0)).unwrap();
    assert_eq!(
        game.setup_place(South, Spy, p(6, 0)),
        Err(GameError::CellOccupied)
    );
    assert_eq!(game.setup_ready(South), Err(GameError::SetupIncomplete));
    game.setup_random_fill(South).unwrap();
    game.setup_random_fill(North).unwrap();
    for player in [South, North] {
        let view = game.view(Some(player));
        let yours = view.setup.unwrap().yours.unwrap();
        assert_eq!(yours.placements.len(), 40);
        assert!(yours.pool.iter().all(|entry| entry.remaining == 0));
        for placement in &yours.placements {
            let rows = match player {
                South => 10 - SETUP_ROWS..10,
                North => 0..SETUP_ROWS,
            };
            assert!(rows.contains(&placement.pos.row()));
        }
        let flag = yours
            .placements
            .iter()
            .find(|placement| placement.kind == Flag)
            .unwrap();
        let back = if player == South { 9 } else { 0 };
        assert_eq!(
            flag.pos.row(),
            back,
            "random fill keeps the Flag at the back"
        );
    }
    assert_eq!(game.phase(), Phase::Setup);
    game.setup_ready(North).unwrap();
    game.setup_ready(South).unwrap();
    assert_eq!(game.phase(), Phase::Play);
    // Red (south) always moves first.
    assert_eq!(game.turn(), South);
    assert_eq!(game.first(), Some(South));
    assert_eq!(game.pieces(South).count(), 40);
    assert_eq!(game.pieces(North).count(), 40);
}

#[test]
fn piece_ids_do_not_hint_at_piece_types() {
    let game = Game::new_random(RuleSet::default(), 3);
    let view = game.view_revealed();
    let mut by_id: Vec<_> = view
        .pieces
        .iter()
        .filter(|piece| piece.piece.owner == South)
        .map(|piece| (piece.piece.id, piece.piece.kind.unwrap()))
        .collect();
    by_id.sort();
    let kinds: Vec<Kind> = by_id.into_iter().map(|(_, kind)| kind).collect();
    let mut sorted = kinds.clone();
    sorted.sort();
    assert_ne!(kinds, sorted, "ids follow the roster order");
}

#[test]
fn ordinary_pieces_step_one_square_and_never_into_a_lake() {
    let game = position(
        South,
        &[(South, Captain, p(6, 2)), (North, Sergeant, p(1, 0))],
    );
    let moves: Vec<Move> = game.legal_moves(South);
    // From (6,2): up is the lake at (5,2); down, left and right are free.
    assert!(!has_move(&game, South, p(6, 2), p(5, 2)));
    assert!(has_move(&game, South, p(6, 2), p(7, 2)));
    assert!(has_move(&game, South, p(6, 2), p(6, 1)));
    assert!(has_move(&game, South, p(6, 2), p(6, 3)));
    // Never two squares, never diagonally.
    assert!(!has_move(&game, South, p(6, 2), p(6, 4)));
    assert!(!has_move(&game, South, p(6, 2), p(7, 3)));
    assert_eq!(moves.len(), 3);
}

#[test]
fn bombs_and_the_flag_never_move() {
    let game = position(
        South,
        &[
            (South, Bomb, p(6, 0)),
            (South, Sergeant, p(6, 5)),
            (North, Sergeant, p(1, 0)),
        ],
    );
    assert!(
        game.legal_moves(South)
            .iter()
            .all(|m| m.from != p(6, 0) && m.from != p(9, 9))
    );
}

#[test]
fn the_scout_slides_over_empty_squares_and_stops_at_blockers() {
    let game = position(
        South,
        &[
            (South, Scout, p(6, 0)),
            (South, Sergeant, p(6, 4)),
            (North, Sergeant, p(1, 0)),
        ],
    );
    // Along row 6 it can reach columns 1-3 but not jump its own Sergeant.
    for col in 1..=3 {
        assert!(has_move(&game, South, p(6, 0), p(6, col)), "col {col}");
    }
    assert!(!has_move(&game, South, p(6, 0), p(6, 5)));
    assert!(!has_move(&game, South, p(6, 0), p(6, 4)));
    // Up the open column it runs to the lake's edge... column 0 has no lake.
    assert!(has_move(&game, South, p(6, 0), p(2, 0)));
    // And it cannot pass an enemy: the first enemy piece is the last square.
    assert!(has_move(&game, South, p(6, 0), p(1, 0)));
    assert!(!has_move(&game, South, p(6, 0), p(0, 0)));
}

#[test]
fn the_scout_cannot_cross_a_lake() {
    let game = position(
        South,
        &[(South, Scout, p(8, 2)), (North, Sergeant, p(1, 0))],
    );
    // Column 2 is blocked by the lake at rows 4-5, so the Scout stops at row 6.
    assert!(has_move(&game, South, p(8, 2), p(6, 2)));
    assert!(!has_move(&game, South, p(8, 2), p(5, 2)));
    assert!(!has_move(&game, South, p(8, 2), p(3, 2)));
}

#[test]
fn a_long_scout_move_is_revealed_but_a_single_step_is_not() {
    let mut game = position(
        South,
        &[(South, Scout, p(6, 0)), (North, Sergeant, p(1, 0))],
    );
    let step = game.play(South, mv(p(6, 0), p(6, 1))).unwrap();
    assert!(step.revealed.is_empty());
    game.play(North, mv(p(1, 0), p(1, 1))).unwrap();
    let slide = game.play(South, mv(p(6, 1), p(6, 9))).unwrap();
    assert_eq!(slide.revealed.len(), 1);
    assert_eq!(slide.revealed[0].kind, Scout);
    assert_eq!(slide.revealed[0].owner, South);
}

#[test]
fn a_scout_may_move_and_attack_in_one_turn() {
    let mut game = position(
        South,
        &[
            (South, Scout, p(6, 0)),
            (North, Spy, p(2, 0)),
            (North, Miner, p(1, 5)),
        ],
    );
    let report = game.play(South, mv(p(6, 0), p(2, 0))).unwrap();
    let combat = report.combat.unwrap();
    assert_eq!(combat.outcome, Outcome::AttackerWins);
    // Both fighters are shown, and the winner now stands on the Spy's square.
    assert_eq!(report.revealed.len(), 2);
    assert_eq!(game.piece_at(p(2, 0)).unwrap().kind, Scout);
    assert!(game.piece_at(p(6, 0)).is_none());
}

#[test]
fn the_miner_defuses_bombs_and_everyone_else_is_lost() {
    // A Miner removes the Bomb and takes its square.
    let mut game = position(
        South,
        &[
            (South, Miner, p(6, 0)),
            (North, Bomb, p(5, 0)),
            (North, Sergeant, p(1, 5)),
        ],
    );
    let report = game.play(South, mv(p(6, 0), p(5, 0))).unwrap();
    assert_eq!(report.combat.unwrap().outcome, Outcome::AttackerWins);
    assert_eq!(game.piece_at(p(5, 0)).unwrap().kind, Miner);
    assert_eq!(game.captured(North).len(), 1);

    // A Marshal striking a Bomb is removed and the Bomb stays put.
    let mut game = position(
        South,
        &[
            (South, Marshal, p(6, 0)),
            (North, Bomb, p(5, 0)),
            (North, Sergeant, p(1, 5)),
        ],
    );
    let report = game.play(South, mv(p(6, 0), p(5, 0))).unwrap();
    assert_eq!(report.combat.unwrap().outcome, Outcome::DefenderWins);
    assert_eq!(game.piece_at(p(5, 0)).unwrap().kind, Bomb);
    assert!(game.piece_at(p(6, 0)).is_none());
    assert_eq!(game.captured(South).len(), 1);
}

#[test]
fn the_spy_beats_the_marshal_only_when_it_attacks() {
    let mut game = position(
        South,
        &[
            (South, Spy, p(6, 0)),
            (North, Marshal, p(5, 0)),
            (North, Sergeant, p(1, 5)),
        ],
    );
    let report = game.play(South, mv(p(6, 0), p(5, 0))).unwrap();
    assert_eq!(report.combat.unwrap().outcome, Outcome::AttackerWins);
    assert_eq!(game.piece_at(p(5, 0)).unwrap().kind, Spy);

    // The Marshal attacking the Spy wins like any higher rank.
    let mut game = position(
        North,
        &[
            (South, Spy, p(6, 0)),
            (North, Marshal, p(5, 0)),
            (South, Sergeant, p(8, 5)),
        ],
    );
    let report = game.play(North, mv(p(5, 0), p(6, 0))).unwrap();
    assert_eq!(report.combat.unwrap().outcome, Outcome::AttackerWins);
    assert_eq!(game.piece_at(p(6, 0)).unwrap().kind, Marshal);
    assert_eq!(resolve(Spy, Spy), Outcome::BothRemoved);
}

#[test]
fn equal_ranks_remove_each_other() {
    let mut game = position(
        South,
        &[
            (South, Colonel, p(6, 0)),
            (North, Colonel, p(5, 0)),
            (South, Sergeant, p(8, 5)),
            (North, Sergeant, p(1, 5)),
        ],
    );
    let report = game.play(South, mv(p(6, 0), p(5, 0))).unwrap();
    assert_eq!(report.combat.unwrap().outcome, Outcome::BothRemoved);
    assert!(game.piece_at(p(5, 0)).is_none());
    assert!(game.piece_at(p(6, 0)).is_none());
    assert_eq!(game.captured(South).len(), 1);
    assert_eq!(game.captured(North).len(), 1);
}

#[test]
fn attacking_the_flag_wins_the_game() {
    let mut game = position(
        South,
        &[
            (South, Scout, p(1, 9)),
            (North, Sergeant, p(5, 0)),
            (South, Sergeant, p(8, 0)),
        ],
    );
    // North's Flag stands at (0, 9); the Scout steps up and takes it.
    let report = game.play(South, mv(p(1, 9), p(0, 9))).unwrap();
    assert_eq!(report.combat.unwrap().outcome, Outcome::AttackerWins);
    assert_eq!(game.phase(), Phase::Over);
    let result = game.result().unwrap();
    assert_eq!(result.winner, Some(South));
    assert_eq!(result.reason, EndReason::FlagCaptured);
}

#[test]
fn a_player_with_no_movable_piece_loses() {
    // South captures North's last mobile piece; only a Bomb and the Flag remain.
    let mut game = position(
        South,
        &[
            (South, Captain, p(5, 0)),
            (North, Scout, p(4, 0)),
            (North, Bomb, p(1, 0)),
        ],
    );
    game.play(South, mv(p(5, 0), p(4, 0))).unwrap();
    assert_eq!(game.phase(), Phase::Over);
    let result = game.result().unwrap();
    assert_eq!(result.winner, Some(South));
    assert_eq!(result.reason, EndReason::NoMoves);
}

#[test]
fn a_side_that_cannot_move_when_play_starts_loses_at_once() {
    let game = position(North, &[(South, Bomb, p(6, 0))]);
    // North, on the move, has only its Flag, so it loses before a move is made.
    assert_eq!(game.phase(), Phase::Over);
    assert_eq!(game.result().unwrap().winner, Some(South));
    assert_eq!(game.result().unwrap().reason, EndReason::NoMoves);
}

#[test]
fn a_piece_may_not_shuffle_between_two_squares_three_turns_running() {
    let mut game = position(
        South,
        &[
            (South, Sergeant, p(6, 0)),
            (North, Sergeant, p(1, 0)),
            (North, Captain, p(1, 5)),
        ],
    );
    let a = p(6, 0);
    let b = p(6, 1);
    game.play(South, mv(a, b)).unwrap();
    game.play(North, mv(p(1, 0), p(1, 1))).unwrap();
    game.play(South, mv(b, a)).unwrap();
    game.play(North, mv(p(1, 1), p(1, 0))).unwrap();
    // Third A to B in a row.
    assert!(!has_move(&game, South, a, b));
    let view = game.view(Some(South));
    assert!(view.repeat_banned.contains(&mv(a, b)));
    assert!(!view.legal_moves.contains(&mv(a, b)));
    assert_eq!(game.play(South, mv(a, b)), Err(GameError::RepeatedMove));
    // Another square is fine, and so is the same square after another piece moved.
    game.play(South, mv(a, p(5, 0))).unwrap();
}

#[test]
fn moving_a_different_piece_in_between_lifts_the_ban() {
    let mut game = position(
        South,
        &[
            (South, Sergeant, p(6, 0)),
            (South, Captain, p(7, 5)),
            (North, Sergeant, p(1, 0)),
            (North, Captain, p(1, 5)),
        ],
    );
    let a = p(6, 0);
    let b = p(6, 1);
    game.play(South, mv(a, b)).unwrap();
    game.play(North, mv(p(1, 0), p(1, 1))).unwrap();
    game.play(South, mv(b, a)).unwrap();
    game.play(North, mv(p(1, 5), p(1, 4))).unwrap();
    // The Captain moves instead, so the Sergeant's moves were not three in a row.
    game.play(South, mv(p(7, 5), p(7, 4))).unwrap();
    game.play(North, mv(p(1, 1), p(1, 0))).unwrap();
    assert!(has_move(&game, South, a, b));
}

#[test]
fn the_scout_is_bound_by_the_repeat_rule_too() {
    let mut game = position(
        South,
        &[
            (South, Scout, p(6, 0)),
            (North, Sergeant, p(1, 0)),
            (North, Captain, p(1, 5)),
        ],
    );
    game.play(South, mv(p(6, 0), p(6, 5))).unwrap();
    game.play(North, mv(p(1, 0), p(1, 1))).unwrap();
    game.play(South, mv(p(6, 5), p(6, 0))).unwrap();
    game.play(North, mv(p(1, 1), p(1, 0))).unwrap();
    assert_eq!(
        game.play(South, mv(p(6, 0), p(6, 5))),
        Err(GameError::RepeatedMove)
    );
    // A different distance is a different move.
    game.play(South, mv(p(6, 0), p(6, 4))).unwrap();
}

#[test]
fn an_attack_is_never_a_repeat() {
    let mut game = position(
        South,
        &[
            (South, Sergeant, p(6, 0)),
            (North, Captain, p(5, 1)),
            (North, Miner, p(1, 5)),
        ],
    );
    let a = p(6, 0);
    let b = p(6, 1);
    game.play(South, mv(a, b)).unwrap();
    game.play(North, mv(p(1, 5), p(1, 4))).unwrap();
    game.play(South, mv(b, a)).unwrap();
    // North's Captain steps onto B, which South would otherwise be barred from
    // entering a third time. Taking it on is an attack, not a shuffle.
    game.play(North, mv(p(5, 1), b)).unwrap();
    assert!(has_move(&game, South, a, b));
    let fight = game.play(South, mv(a, b)).unwrap();
    assert_eq!(fight.combat.unwrap().outcome, Outcome::DefenderWins);
}

#[test]
fn a_fight_by_another_piece_breaks_the_streak() {
    let mut game = position(
        South,
        &[
            (South, Sergeant, p(6, 0)),
            (South, Captain, p(7, 5)),
            (North, Scout, p(7, 6)),
            (North, Miner, p(1, 5)),
        ],
    );
    let a = p(6, 0);
    let b = p(6, 1);
    game.play(South, mv(a, b)).unwrap();
    game.play(North, mv(p(1, 5), p(1, 4))).unwrap();
    // The Captain fights, so the Sergeant's moves are no longer consecutive.
    game.play(South, mv(p(7, 5), p(7, 6))).unwrap();
    game.play(North, mv(p(1, 4), p(1, 3))).unwrap();
    game.play(South, mv(b, a)).unwrap();
    game.play(North, mv(p(1, 3), p(1, 2))).unwrap();
    assert!(has_move(&game, South, a, b));
}

#[test]
fn enemy_pieces_stay_hidden_until_the_game_ends() {
    let mut game = Game::new_random(RuleSet::default(), 21);
    // Walk a few plies; whatever happens, a viewer never sees enemy kinds.
    for _ in 0..40 {
        if game.phase() != Phase::Play {
            break;
        }
        let who = game.turn();
        let m = game.legal_moves(who)[0];
        game.play(who, m).unwrap();
        for viewer in [South, North] {
            let view = game.view(Some(viewer));
            for piece in &view.pieces {
                if piece.piece.owner == viewer {
                    assert!(piece.piece.kind.is_some());
                } else if game.phase() == Phase::Play {
                    assert!(
                        piece.piece.kind.is_none(),
                        "enemy kind leaked to {viewer:?}"
                    );
                }
            }
        }
        let spectator = game.view(None);
        if game.phase() == Phase::Play {
            assert!(
                spectator
                    .pieces
                    .iter()
                    .all(|piece| piece.piece.kind.is_none())
            );
        }
    }
}

#[test]
fn captured_pieces_are_face_up_for_everyone_and_a_finished_game_shows_all() {
    let mut game = position(
        South,
        &[
            (South, Captain, p(5, 0)),
            (North, Scout, p(4, 0)),
            (North, Sergeant, p(1, 5)),
        ],
    );
    game.play(South, mv(p(5, 0), p(4, 0))).unwrap();
    for viewer in [Some(South), Some(North), None] {
        let view = game.view(viewer);
        let lost = &view.captured.north;
        assert_eq!(lost.len(), 1);
        assert_eq!(lost[0].kind, Some(Scout));
        // A surviving enemy piece is still hidden to the opposing player.
        for piece in &view.pieces {
            if viewer.is_some() && Some(piece.piece.owner) != viewer {
                assert!(piece.piece.kind.is_none());
            }
        }
    }
    game.resign(North).unwrap();
    let view = game.view(Some(South));
    assert!(view.pieces.iter().all(|piece| piece.piece.kind.is_some()));
}

#[test]
fn the_record_replays_to_the_same_game() {
    let mut game = Game::new_random(RuleSet::default(), 5);
    for _ in 0..60 {
        if game.phase() != Phase::Play {
            break;
        }
        let who = game.turn();
        let moves = game.legal_moves(who);
        let pick = moves[(game.ply() as usize * 7) % moves.len()];
        game.play(who, pick).unwrap();
    }
    let record = game.record().unwrap();
    assert_eq!(record.variant, field_tactics_core::Variant::Stratego);
    let replayed = Game::from_record(&record).unwrap();
    assert_eq!(replayed.view_revealed(), game.view_revealed());
    let partway = Game::from_record_until(&record, 10).unwrap();
    assert_eq!(partway.ply(), 10);
    let json = serde_json_round_trip(&record);
    assert_eq!(json, record);
}

fn serde_json_round_trip(record: &stratego::GameRecord) -> stratego::GameRecord {
    let text = serde_json::to_string(record).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn classic_stratego_has_no_automatic_idle_draw() {
    // Hasbro's instructions never draw a game for lack of fights. Each side
    // walks a piece round a 2x2 block, which the repetition rule allows, for
    // far longer than any stall guard would tolerate.
    assert_eq!(RuleSet::default().idle_plies_draw, None);
    let mut game = position(
        South,
        &[(South, Sergeant, p(6, 0)), (North, Sergeant, p(1, 0))],
    );
    let south_loop = [p(6, 1), p(7, 1), p(7, 0), p(6, 0)];
    let north_loop = [p(1, 1), p(2, 1), p(2, 0), p(1, 0)];
    let (mut from_south, mut from_north) = (p(6, 0), p(1, 0));
    for step in 0..1200 {
        let (player, from, to) = if step % 2 == 0 {
            let to = south_loop[(step / 2) % 4];
            (South, std::mem::replace(&mut from_south, to), to)
        } else {
            let to = north_loop[(step / 2) % 4];
            (North, std::mem::replace(&mut from_north, to), to)
        };
        game.play(player, mv(from, to)).unwrap();
        assert_eq!(game.phase(), Phase::Play, "ended after {} plies", step + 1);
    }
    assert!(game.result().is_none());
    // The edition's own limit still applies: the same piece may not go
    // back and forth between two squares three turns running.
    let mut shuffle = position(
        South,
        &[(South, Sergeant, p(6, 0)), (North, Sergeant, p(1, 0))],
    );
    shuffle.play(South, mv(p(6, 0), p(6, 1))).unwrap();
    shuffle.play(North, mv(p(1, 0), p(1, 1))).unwrap();
    shuffle.play(South, mv(p(6, 1), p(6, 0))).unwrap();
    shuffle.play(North, mv(p(1, 1), p(1, 0))).unwrap();
    assert_eq!(
        shuffle.play(South, mv(p(6, 0), p(6, 1))),
        Err(GameError::RepeatedMove)
    );
}

#[test]
fn an_explicit_idle_limit_still_draws_a_stalled_game() {
    let rules = RuleSet {
        idle_plies_draw: Some(4),
    };
    let mut game = Game::custom(
        rules,
        South,
        &[
            (South, Flag, p(9, 9)),
            (North, Flag, p(0, 9)),
            (South, Sergeant, p(6, 0)),
            (North, Sergeant, p(1, 0)),
        ],
    )
    .unwrap();
    game.play(South, mv(p(6, 0), p(6, 1))).unwrap();
    game.play(North, mv(p(1, 0), p(1, 1))).unwrap();
    game.play(South, mv(p(6, 1), p(6, 2))).unwrap();
    game.play(North, mv(p(1, 1), p(1, 2))).unwrap();
    assert_eq!(game.phase(), Phase::Over);
    let result = game.result().unwrap();
    assert_eq!(result.winner, None);
    assert_eq!(result.reason, EndReason::IdleLimit);
}

#[test]
fn only_the_player_on_move_may_play_and_the_rest_is_refused() {
    let mut game = position(
        South,
        &[(South, Sergeant, p(6, 0)), (North, Sergeant, p(1, 0))],
    );
    assert_eq!(
        game.play(North, mv(p(1, 0), p(1, 1))),
        Err(GameError::NotYourTurn)
    );
    assert_eq!(
        game.play(South, mv(p(1, 0), p(1, 1))),
        Err(GameError::NotYourPiece)
    );
    assert_eq!(
        game.play(South, mv(p(7, 7), p(7, 6))),
        Err(GameError::NoPieceThere)
    );
    assert_eq!(
        game.play(South, mv(p(6, 0), p(6, 2))),
        Err(GameError::IllegalMove)
    );
    // Friendly fire is not a move.
    let mut crowded = position(
        South,
        &[
            (South, Sergeant, p(6, 0)),
            (South, Captain, p(6, 1)),
            (North, Sergeant, p(1, 0)),
        ],
    );
    assert_eq!(
        crowded.play(South, mv(p(6, 0), p(6, 1))),
        Err(GameError::IllegalMove)
    );
}
