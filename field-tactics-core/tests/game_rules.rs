use PieceKind::*;
use Player::*;
use field_tactics_core::rng::Rng;
use field_tactics_core::*;

fn p(row: u8, col: u8) -> Pos {
    Pos::new(row, col).unwrap()
}

fn mv(from: Pos, to: Pos) -> Move {
    Move { from, to }
}

fn game_with(rules: RuleSet, first: Player, pieces: &[(Player, PieceKind, Pos)]) -> Game {
    Game::custom(rules, first, pieces).unwrap()
}

fn game(first: Player, pieces: &[(Player, PieceKind, Pos)]) -> Game {
    game_with(RuleSet::default(), first, pieces)
}

fn kinds(bank: &[Piece]) -> Vec<PieceKind> {
    bank.iter().map(|piece| piece.kind).collect()
}

// ---- setup ---------------------------------------------------------------

#[test]
fn setup_enforces_halves_pool_and_bridge_restriction() {
    let mut g = Game::new(RuleSet::default(), 1);
    assert_eq!(
        g.setup_place(South, Spy, p(3, 0)),
        Err(GameError::OutsideYourHalf)
    );
    assert_eq!(
        g.setup_place(North, Spy, p(4, 0)),
        Err(GameError::OutsideYourHalf)
    );
    g.setup_place(South, General, p(5, 0)).unwrap();
    assert_eq!(
        g.setup_place(South, Spy, p(5, 0)),
        Err(GameError::CellOccupied)
    );
    assert_eq!(
        g.setup_place(South, General, p(5, 1)),
        Err(GameError::PoolEmpty)
    );
    assert_eq!(
        g.setup_place(South, Mine, p(4, 1)),
        Err(GameError::ImmovableOnBridgeFront)
    );
    assert_eq!(
        g.setup_place(North, Flag, p(3, 4)),
        Err(GameError::ImmovableOnBridgeFront)
    );
    g.setup_place(South, Flag, p(4, 2)).unwrap();
    assert_eq!(g.setup_ready(South), Err(GameError::SetupIncomplete));
    assert_eq!(g.setup_remove(South, p(5, 0)), Ok(General));
    assert_eq!(g.setup_remove(South, p(5, 0)), Err(GameError::NoPieceThere));
}

#[test]
fn bridge_restriction_can_be_switched_off() {
    let rules = RuleSet {
        immovables_may_start_on_bridge_fronts: true,
        ..RuleSet::default()
    };
    let mut g = Game::new(rules, 1);
    g.setup_place(South, Mine, p(4, 1)).unwrap();
}

#[test]
fn setup_keeps_enough_movable_pieces_for_the_bridge_cells() {
    let mut g = Game::new(RuleSet::default(), 1);
    let mut mobile = Vec::new();
    for kind in PieceKind::ALL.into_iter().filter(|k| !k.is_immobile()) {
        mobile.extend(std::iter::repeat_n(kind, kind.roster_count() as usize));
    }
    assert_eq!(mobile.len(), 20);
    let free_cells: Vec<Pos> = Pos::all()
        .into_iter()
        .filter(|cell| South.owns_row(cell.row()) && ![p(4, 1), p(4, 4)].contains(cell))
        .collect();
    assert_eq!(free_cells.len(), 21);
    for (kind, cell) in mobile.iter().zip(&free_cells).take(18) {
        g.setup_place(South, *kind, *cell).unwrap();
    }
    assert_eq!(
        g.setup_place(South, mobile[18], free_cells[18]),
        Err(GameError::NeedsMobilePiece)
    );
    // The bridge cells themselves are fine.
    g.setup_place(South, mobile[18], p(4, 1)).unwrap();
}

#[test]
fn random_fill_completes_a_legal_setup_deterministically() {
    for seed in 0..300 {
        let g = Game::new_random(RuleSet::default(), seed);
        assert_eq!(
            g.phase(),
            Phase::Play,
            "seed {seed}: the first mover must have a move"
        );
        for player in Player::BOTH {
            let on_board: Vec<_> = g.pieces(player).map(|(_, piece)| piece.kind).collect();
            assert_eq!(on_board.len(), 23);
            for kind in PieceKind::ALL {
                let count = on_board.iter().filter(|k| **k == kind).count();
                assert_eq!(count, kind.roster_count() as usize);
            }
            for (pos, piece) in g.pieces(player) {
                assert!(player.owns_row(pos.row()));
                if piece.kind.is_immobile() {
                    assert!(
                        ![p(3, 1), p(3, 4), p(4, 1), p(4, 4)].contains(&pos),
                        "seed {seed}"
                    );
                }
            }
        }
        assert_eq!(
            g.view(None),
            Game::new_random(RuleSet::default(), seed).view(None)
        );
    }
    let first = Game::new_random(RuleSet::default(), 1).view(Some(South));
    assert_ne!(
        first,
        Game::new_random(RuleSet::default(), 2).view(Some(South))
    );
}

#[test]
fn partial_setup_is_completed_around_the_placed_pieces() {
    let mut g = Game::new(RuleSet::default(), 9);
    g.setup_place(South, General, p(7, 0)).unwrap();
    g.setup_place(South, Flag, p(7, 2)).unwrap();
    g.setup_random_fill(South).unwrap();
    g.setup_ready(South).unwrap();
    assert_eq!(g.piece_at(p(7, 0)), None); // not in play yet
    assert_eq!(
        g.setup_place(South, Spy, p(5, 5)),
        Err(GameError::AlreadyReady)
    );
    g.setup_unready(South).unwrap();
    assert_eq!(g.setup_remove(South, p(7, 0)), Ok(General));
    g.setup_place(South, General, p(7, 0)).unwrap();
    g.setup_ready(South).unwrap();
    g.setup_random_fill(North).unwrap();
    g.setup_ready(North).unwrap();
    assert_eq!(g.piece_at(p(7, 0)).map(|piece| piece.kind), Some(General));
    assert_eq!(g.piece_at(p(7, 2)).map(|piece| piece.kind), Some(Flag));
    assert_eq!(g.turn(), g.first().unwrap());
    let mut ids: Vec<u8> = Player::BOTH
        .iter()
        .flat_map(|player| g.pieces(*player).map(|(_, piece)| piece.id))
        .collect();
    ids.sort();
    assert_eq!(ids, (0..46).collect::<Vec<u8>>());
}

// ---- moving and fighting --------------------------------------------------

/// Each side keeps a Spy tucked in the corner so neither runs out of moves.
fn base(extra: &[(Player, PieceKind, Pos)]) -> Vec<(Player, PieceKind, Pos)> {
    let mut pieces = vec![(South, Spy, p(7, 5)), (North, Spy, p(0, 5))];
    pieces.extend_from_slice(extra);
    pieces
}

#[test]
fn rejects_bad_moves() {
    let mut g = game(
        South,
        &base(&[(South, Colonel, p(5, 2)), (South, Major, p(5, 3))]),
    );
    assert_eq!(
        g.play(North, mv(p(0, 5), p(0, 4))),
        Err(GameError::NotYourTurn)
    );
    assert_eq!(
        g.play(South, mv(p(2, 2), p(2, 3))),
        Err(GameError::NoPieceThere)
    );
    assert_eq!(
        g.play(South, mv(p(0, 5), p(0, 4))),
        Err(GameError::NotYourPiece)
    );
    assert_eq!(
        g.play(South, mv(p(5, 2), p(5, 3))),
        Err(GameError::IllegalMove)
    ); // friend
    assert_eq!(
        g.play(South, mv(p(5, 2), p(3, 2))),
        Err(GameError::IllegalMove)
    ); // too far
    let report = g.play(South, mv(p(5, 2), p(4, 2))).unwrap();
    assert_eq!(report.combat, None);
    assert_eq!(g.turn(), North);
    assert_eq!(
        g.play(South, mv(p(4, 2), p(5, 2))),
        Err(GameError::NotYourTurn)
    );
}

#[test]
fn attacker_wins_and_slides_into_the_cell() {
    let mut g = game(
        South,
        &base(&[(South, Colonel, p(4, 1)), (North, Major, p(3, 1))]),
    );
    let report = g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    let combat = report.combat.unwrap();
    assert_eq!(combat.outcome, Outcome::AttackerWins);
    assert_eq!(
        (combat.attacker.kind, combat.defender.kind),
        (Colonel, Major)
    );
    assert_eq!(g.piece_at(p(4, 1)), None);
    let winner = g.piece_at(p(3, 1)).unwrap();
    assert_eq!(
        (winner.kind, winner.owner, winner.revealed),
        (Colonel, South, true)
    );
    assert_eq!(kinds(g.captured(North)), vec![Major]);
    assert!(g.captured(South).is_empty());
}

#[test]
fn defender_wins_and_stays_put() {
    let mut g = game(
        South,
        &base(&[(South, Major, p(4, 1)), (North, Colonel, p(3, 1))]),
    );
    let report = g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    assert_eq!(report.combat.unwrap().outcome, Outcome::DefenderWins);
    assert_eq!(g.piece_at(p(4, 1)), None);
    assert_eq!(g.piece_at(p(3, 1)).map(|piece| piece.kind), Some(Colonel));
    assert_eq!(kinds(g.captured(South)), vec![Major]);
}

#[test]
fn equal_pieces_remove_each_other() {
    let mut g = game(
        South,
        &base(&[(South, Colonel, p(4, 1)), (North, Colonel, p(3, 1))]),
    );
    let report = g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    assert_eq!(report.combat.unwrap().outcome, Outcome::BothRemoved);
    assert_eq!((g.piece_at(p(4, 1)), g.piece_at(p(3, 1))), (None, None));
    assert_eq!(g.captured(South).len(), 1);
    assert_eq!(g.captured(North).len(), 1);
}

#[test]
fn winner_is_hidden_again_when_the_rule_says_so() {
    let rules = RuleSet {
        winner_stays_revealed: false,
        ..RuleSet::default()
    };
    let mut g = game_with(
        rules,
        South,
        &base(&[(South, Colonel, p(4, 1)), (North, Major, p(3, 1))]),
    );
    g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    assert!(!g.piece_at(p(3, 1)).unwrap().revealed);
    let view = g.view(Some(North));
    let shown = view.pieces.iter().find(|b| b.pos == p(3, 1)).unwrap();
    assert_eq!(shown.piece.kind, None);
    // The fight itself is still reported to both sides.
    assert_eq!(
        view.last_move.unwrap().combat.unwrap().attacker.kind,
        Colonel
    );
}

// ---- end of game ------------------------------------------------------------

#[test]
fn top_officers_win_by_entering_the_enemy_headquarters() {
    let mut g = game(South, &base(&[(South, General, p(1, 2))]));
    g.play(South, mv(p(1, 2), p(0, 2))).unwrap();
    assert_eq!(
        g.result(),
        Some(GameResult {
            winner: Some(South),
            reason: EndReason::HeadquartersEntered
        })
    );
    assert_eq!(g.phase(), Phase::Over);
    assert_eq!(
        g.play(North, mv(p(0, 5), p(0, 4))),
        Err(GameError::WrongPhase)
    );
}

#[test]
fn other_pieces_can_stand_in_the_headquarters_without_winning() {
    for kind in [
        Captain,
        SecondLieutenant,
        Airplane,
        Tank,
        Cavalry,
        Engineer,
        Spy,
    ] {
        let mut g = game(South, &base(&[(South, kind, p(1, 3))]));
        g.play(South, mv(p(1, 3), p(0, 2))).unwrap();
        assert_eq!(g.phase(), Phase::Play, "{kind:?}");
    }
}

#[test]
fn headquarters_rule_variants() {
    let off = RuleSet {
        victory: VictoryRules {
            hq_entry: HqEntry::Off,
            ..VictoryRules::default()
        },
        ..RuleSet::default()
    };
    let mut g = game_with(off, South, &base(&[(South, General, p(1, 2))]));
    g.play(South, mv(p(1, 2), p(0, 2))).unwrap();
    assert_eq!(g.phase(), Phase::Play);

    let any = RuleSet {
        victory: VictoryRules {
            hq_entry: HqEntry::AnyMovablePiece,
            ..VictoryRules::default()
        },
        ..RuleSet::default()
    };
    let mut g = game_with(any, South, &base(&[(South, Spy, p(1, 2))]));
    g.play(South, mv(p(1, 2), p(0, 2))).unwrap();
    assert_eq!(g.result().unwrap().reason, EndReason::HeadquartersEntered);
}

#[test]
fn winning_a_fight_inside_the_headquarters_counts_but_a_tie_does_not() {
    let mut g = game(
        South,
        &base(&[(South, Colonel, p(1, 3)), (North, Captain, p(0, 2))]),
    );
    g.play(South, mv(p(1, 3), p(0, 2))).unwrap();
    assert_eq!(g.result().unwrap().winner, Some(South));

    let mut g = game(
        South,
        &base(&[(South, Colonel, p(1, 3)), (North, Mine, p(0, 2))]),
    );
    g.play(South, mv(p(1, 3), p(0, 2))).unwrap();
    assert_eq!(g.phase(), Phase::Play);
    assert_eq!(g.piece_at(p(0, 2)), None);
}

#[test]
fn a_flag_fights_as_a_general_and_losing_it_loses_the_game() {
    // Spy beats a General, so it takes the Flag.
    let mut g = game(
        South,
        &base(&[(South, Spy, p(4, 1)), (North, Flag, p(3, 1))]),
    );
    let report = g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    assert_eq!(report.combat.unwrap().outcome, Outcome::AttackerWins);
    assert_eq!(
        g.result().unwrap(),
        GameResult {
            winner: Some(South),
            reason: EndReason::FlagCaptured
        }
    );

    // A Colonel loses to it and the game goes on.
    let mut g = game(
        South,
        &base(&[(South, Colonel, p(4, 1)), (North, Flag, p(3, 1))]),
    );
    g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    assert_eq!(g.phase(), Phase::Play);
    assert_eq!(g.piece_at(p(3, 1)).map(|piece| piece.kind), Some(Flag));

    // A General ties with it; the Flag is still lost.
    let mut g = game(
        South,
        &base(&[(South, General, p(4, 1)), (North, Flag, p(3, 1))]),
    );
    g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    assert_eq!(g.result().unwrap().reason, EndReason::FlagCaptured);
}

#[test]
fn flag_capture_can_be_switched_off() {
    let rules = RuleSet {
        victory: VictoryRules {
            flag_capture_wins: false,
            ..VictoryRules::default()
        },
        ..RuleSet::default()
    };
    let mut g = game_with(
        rules,
        South,
        &base(&[(South, Spy, p(4, 1)), (North, Flag, p(3, 1))]),
    );
    g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    assert_eq!(g.phase(), Phase::Play);
    assert_eq!(kinds(g.captured(North)), vec![Flag]);
}

#[test]
fn flag_can_instead_copy_the_piece_behind_it() {
    let copy = RuleSet {
        flag_copies_piece_behind: true,
        ..RuleSet::default()
    };
    let attack = |rules: RuleSet, behind: Option<PieceKind>, attacker: PieceKind| {
        let mut pieces = base(&[(South, attacker, p(4, 1)), (North, Flag, p(3, 1))]);
        pieces.extend(behind.map(|kind| (North, kind, p(2, 1))));
        let mut g = game_with(rules, South, &pieces);
        g.play(South, mv(p(4, 1), p(3, 1)))
            .unwrap()
            .combat
            .unwrap()
            .outcome
    };
    assert_eq!(attack(copy, Some(Engineer), Cavalry), Outcome::AttackerWins);
    assert_eq!(attack(copy, Some(Colonel), Major), Outcome::DefenderWins);
    assert_eq!(attack(copy, Some(Mine), Colonel), Outcome::BothRemoved);
    assert_eq!(attack(copy, Some(Flag), Major), Outcome::DefenderWins); // a Flag behind counts as a General
    assert_eq!(attack(copy, None, Spy), Outcome::AttackerWins);
    // Default rules: always a General.
    assert_eq!(
        attack(RuleSet::default(), Some(Engineer), Cavalry),
        Outcome::DefenderWins
    );
}

#[test]
fn taking_the_last_piece_wins() {
    let mut g = game(South, &[(South, Colonel, p(4, 1)), (North, Major, p(3, 1))]);
    g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    assert_eq!(
        g.result().unwrap(),
        GameResult {
            winner: Some(South),
            reason: EndReason::NoPieces
        }
    );
}

#[test]
fn losing_your_last_piece_loses() {
    let mut g = game(South, &[(South, Major, p(4, 1)), (North, Colonel, p(3, 1))]);
    g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    assert_eq!(
        g.result().unwrap(),
        GameResult {
            winner: Some(North),
            reason: EndReason::NoPieces
        }
    );
}

#[test]
fn both_sides_losing_everything_is_a_draw() {
    let mut g = game(
        South,
        &[(South, Colonel, p(4, 1)), (North, Colonel, p(3, 1))],
    );
    g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    assert_eq!(
        g.result().unwrap(),
        GameResult {
            winner: None,
            reason: EndReason::MutualAnnihilation
        }
    );
}

#[test]
fn a_side_that_cannot_move_loses() {
    let mut g = game(
        South,
        &[
            (South, Spy, p(5, 2)),
            (North, Mine, p(0, 0)),
            (North, Flag, p(0, 1)),
        ],
    );
    g.play(South, mv(p(5, 2), p(5, 3))).unwrap();
    assert_eq!(
        g.result().unwrap(),
        GameResult {
            winner: Some(South),
            reason: EndReason::NoMoves
        }
    );
}

#[test]
fn the_game_ends_at_once_if_the_first_player_cannot_move() {
    let g = game(South, &[(South, Mine, p(5, 2)), (North, Spy, p(0, 0))]);
    assert_eq!(
        g.result().unwrap(),
        GameResult {
            winner: Some(North),
            reason: EndReason::NoMoves
        }
    );
}

#[test]
fn long_stretches_without_a_fight_are_drawn() {
    let rules = RuleSet {
        idle_plies_draw: Some(4),
        ..RuleSet::default()
    };
    let mut g = game_with(
        rules,
        South,
        &[(South, Spy, p(6, 0)), (North, Spy, p(1, 5))],
    );
    for (player, from, to) in [
        (South, p(6, 0), p(5, 0)),
        (North, p(1, 5), p(2, 5)),
        (South, p(5, 0), p(6, 0)),
    ] {
        g.play(player, mv(from, to)).unwrap();
        assert_eq!(g.phase(), Phase::Play);
    }
    g.play(North, mv(p(2, 5), p(1, 5))).unwrap();
    assert_eq!(
        g.result().unwrap(),
        GameResult {
            winner: None,
            reason: EndReason::IdleLimit
        }
    );
}

#[test]
fn resigning_and_timing_out() {
    let mut g = game(South, &base(&[]));
    g.resign(South).unwrap();
    assert_eq!(
        g.result().unwrap(),
        GameResult {
            winner: Some(North),
            reason: EndReason::Resigned
        }
    );

    let mut g = game(South, &base(&[]));
    g.end_by_timeout(South).unwrap();
    assert_eq!(
        g.result().unwrap(),
        GameResult {
            winner: Some(North),
            reason: EndReason::Timeout
        }
    );
    assert_eq!(g.resign(North), Err(GameError::WrongPhase));
}

// ---- hidden information -------------------------------------------------------

#[test]
fn views_only_show_what_a_player_may_know() {
    let g = Game::new_random(RuleSet::default(), 5);
    let south = g.view(Some(South));
    for board_piece in &south.pieces {
        let own = board_piece.piece.owner == South;
        assert_eq!(
            board_piece.piece.kind.is_some(),
            own,
            "{:?}",
            board_piece.pos
        );
    }
    assert!(g.view(None).pieces.iter().all(|b| b.piece.kind.is_none()));
    // Only the player on the move gets a move list.
    let on_move = g.turn();
    assert!(!g.view(Some(on_move)).legal_moves.is_empty());
    assert!(g.view(Some(on_move.opponent())).legal_moves.is_empty());
    assert!(g.view(None).legal_moves.is_empty());
}

#[test]
fn a_fight_reveals_both_pieces_to_everyone_and_the_game_end_reveals_all() {
    let mut g = game(
        South,
        &base(&[
            (South, Colonel, p(4, 1)),
            (North, Major, p(3, 1)),
            (North, Spy, p(2, 2)),
        ]),
    );
    g.play(South, mv(p(4, 1), p(3, 1))).unwrap();
    for viewer in [Some(South), Some(North), None] {
        let view = g.view(viewer);
        let revealed = view.pieces.iter().find(|b| b.pos == p(3, 1)).unwrap();
        assert_eq!(revealed.piece.kind, Some(Colonel));
        assert_eq!(
            view.captured
                .north
                .iter()
                .map(|c| c.kind)
                .collect::<Vec<_>>(),
            vec![Some(Major)]
        );
    }
    // North's unrevealed Spy stays hidden from South.
    let spy = g
        .view(Some(South))
        .pieces
        .into_iter()
        .find(|b| b.pos == p(2, 2))
        .unwrap();
    assert_eq!(spy.piece.kind, None);
    g.resign(North).unwrap();
    let spy = g
        .view(Some(South))
        .pieces
        .into_iter()
        .find(|b| b.pos == p(2, 2))
        .unwrap();
    assert_eq!(spy.piece.kind, Some(Spy));
}

#[test]
fn setup_views_never_leak_the_other_side() {
    let mut g = Game::new(RuleSet::default(), 3);
    g.setup_place(South, General, p(7, 0)).unwrap();
    g.setup_place(North, Spy, p(0, 0)).unwrap();
    let south = g.view(Some(South));
    let setup = south.setup.unwrap();
    assert_eq!(setup.placed, PerPlayer { south: 1, north: 1 });
    assert_eq!(setup.yours.unwrap().placements.len(), 1);
    assert!(south.pieces.is_empty());
    assert!(g.view(None).setup.unwrap().yours.is_none());
}

// ---- records and whole games --------------------------------------------------

fn play_out(seed: u64) -> Game {
    let mut g = Game::new_random(RuleSet::default(), seed);
    let mut rng = Rng::new(seed ^ 0xABCD);
    for _ in 0..30_000 {
        if g.phase() != Phase::Play {
            break;
        }
        let player = g.turn();
        let moves = g.legal_moves(player);
        assert!(
            !moves.is_empty(),
            "seed {seed}: a game in play always has a move"
        );
        let chosen = moves[rng.below(moves.len())];
        g.play(player, chosen).unwrap();
        for side in Player::BOTH {
            let total = g.pieces(side).count() + g.captured(side).len();
            assert_eq!(total, 23, "seed {seed}: pieces must be conserved");
        }
    }
    g
}

#[test]
fn random_games_always_finish_with_a_result() {
    for seed in 0..60 {
        let g = play_out(seed);
        assert!(g.result().is_some(), "seed {seed} did not finish");
    }
}

#[test]
fn a_record_replays_to_the_same_game() {
    for seed in [1, 7, 21] {
        let g = play_out(seed);
        let record = g.record().unwrap();
        let json = serde_json::to_string(&record).unwrap();
        let record: GameRecord = serde_json::from_str(&json).unwrap();
        let replay = Game::from_record(&record).unwrap();
        for viewer in [Some(South), Some(North), None] {
            assert_eq!(replay.view(viewer), g.view(viewer), "seed {seed}");
        }
    }
}

#[test]
fn a_game_that_has_not_started_has_no_record() {
    assert!(Game::new(RuleSet::default(), 1).record().is_none());
}

#[test]
fn rule_sets_fill_in_missing_options_with_defaults() {
    let rules: RuleSet = serde_json::from_str(r#"{"engineer_long_move": false}"#).unwrap();
    assert!(!rules.engineer_long_move);
    assert_eq!(
        RuleSet {
            engineer_long_move: true,
            ..rules
        },
        RuleSet::default()
    );
    assert_eq!(
        serde_json::from_str::<RuleSet>("{}").unwrap(),
        RuleSet::default()
    );
}

#[test]
fn layouts_must_not_overlap() {
    let overlapping = Game::custom(
        RuleSet::default(),
        South,
        &[(South, Spy, p(5, 0)), (North, Spy, p(5, 0))],
    );
    assert!(matches!(overlapping, Err(GameError::InvalidLayout(_))));
}
