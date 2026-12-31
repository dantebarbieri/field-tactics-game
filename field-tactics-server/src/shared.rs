//! The public copy of a finished game, for anyone who has a link to it.
//!
//! The stored replay is read into the types below and written out again field
//! by field, so anything else in it (the room code, the seed, how the players
//! were matched) stays behind. Structs are taken apart without `..`: a field
//! added to one later does not compile here until someone decides about it.
//!
//! A game may have been played in a browser and submitted afterwards, so no text
//! is taken from a replay as it is: every string is one of an enum's names, a seat's
//! name as this server stored it, or made here.

use field_tactics_core::{
    AnyRecord, AnyView, Difficulty, GameRecord, GameResult, PerPlayer, Phase, Player, PlayerView,
    Variant, stratego,
};
use game_accounts::share::{SharedSeat, shared_names};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::store::{REPLAY_FORMAT, StoredSeat};

#[derive(Debug, Serialize)]
pub struct PublicSeat {
    pub seat: Player,
    pub display_name: String,
    pub symbol: &'static str,
    /// The computer player in this seat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot: Option<Difficulty>,
}

#[derive(Debug, Serialize)]
pub struct PublicHeader {
    pub seats: [PublicSeat; 2],
    pub outcome: GameResult,
}

#[derive(Debug, Serialize)]
pub struct PublicStep {
    pub idx: usize,
    pub actor_seat: Option<Player>,
    pub label: String,
    pub view_after: AnyView,
}

/// Laid out like the replay bundle, so that the same viewer plays both.
#[derive(Debug, Serialize)]
pub struct PublicReplay {
    pub replay_format: u32,
    pub game: &'static str,
    pub variant: Variant,
    pub rules_rev: u32,
    pub engine_build: String,
    /// The seat of whoever made the link.
    pub shared_by: Player,
    pub header: PublicHeader,
    pub record: AnyRecord,
    pub steps: Vec<PublicStep>,
}

/// What to read a stored replay as.
#[derive(Deserialize)]
struct Kind {
    replay_format: u32,
    variant: Variant,
}

/// The parts of a stored replay that may be shown. The names are not among
/// them: those come from the seats.
#[derive(Deserialize)]
struct Stored<R, V> {
    rules_rev: u32,
    engine_build: String,
    header: StoredHeader,
    record: R,
    steps: Vec<StoredStep<V>>,
}

#[derive(Deserialize)]
struct StoredHeader {
    outcome: Option<GameResult>,
}

#[derive(Deserialize)]
struct StoredStep<V> {
    actor_seat: Option<Player>,
    view_after: V,
}

/// `None` if `sharer` was not a person in this game, or if this version
/// cannot read the stored replay as one of a game that is over.
pub fn build(
    bundle: &[u8],
    seats: &PerPlayer<Option<StoredSeat>>,
    sharer: Uuid,
) -> Option<PublicReplay> {
    let Kind {
        replay_format,
        variant,
    } = serde_json::from_slice(bundle).ok()?;
    if replay_format != REPLAY_FORMAT {
        return None;
    }
    match variant {
        Variant::FieldTactics => publish(bundle, variant, seats, sharer, ds_record, ds_view),
        Variant::Stratego => publish(bundle, variant, seats, sharer, st_record, st_view),
    }
}

fn publish<R: DeserializeOwned, V: DeserializeOwned>(
    bundle: &[u8],
    variant: Variant,
    seats: &PerPlayer<Option<StoredSeat>>,
    sharer: Uuid,
    record: fn(R) -> Option<AnyRecord>,
    view: fn(V) -> Option<AnyView>,
) -> Option<PublicReplay> {
    let Stored {
        rules_rev,
        engine_build,
        header: StoredHeader { outcome },
        record: stored_record,
        steps,
    } = serde_json::from_slice::<Stored<R, V>>(bundle).ok()?;
    let outcome = outcome?;
    let shared_by = Player::BOTH.into_iter().find(|p| {
        seats[*p]
            .as_ref()
            .is_some_and(|s| s.bot.is_none() && s.account_id == Some(sharer))
    })?;

    let record = record(stored_record)?;
    let mut labels = vec!["Start".to_string()];
    labels.extend(record.action_labels());
    if labels.len() != steps.len() {
        return None;
    }
    let steps = steps
        .into_iter()
        .zip(labels)
        .enumerate()
        .map(|(idx, (step, label))| {
            let StoredStep {
                actor_seat,
                view_after,
            } = step;
            Some(PublicStep {
                idx,
                actor_seat,
                label,
                view_after: view(view_after)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    if steps.last()?.view_after.phase() != Phase::Over {
        return None;
    }

    let visible = Player::BOTH.map(|p| match &seats[p] {
        Some(seat) => SharedSeat {
            name: &seat.name,
            public: p == shared_by || seat.bot.is_some(),
        },
        None => SharedSeat {
            name: "",
            public: false,
        },
    });
    let mut names = shared_names(&visible).into_iter();
    let mut seat = |player: Player, symbol| {
        Some(PublicSeat {
            seat: player,
            display_name: names.next()?,
            symbol,
            bot: seats[player].as_ref().and_then(|s| s.bot),
        })
    };
    Some(PublicReplay {
        replay_format: REPLAY_FORMAT,
        game: "stratego",
        variant,
        rules_rev,
        engine_build: build_name(engine_build),
        shared_by,
        header: PublicHeader {
            seats: [seat(Player::South, "S")?, seat(Player::North, "N")?],
            outcome,
        },
        record,
        steps,
    })
}

/// A commit, or whatever else a server was built as, but never prose or markup.
fn build_name(name: String) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-._+".contains(&b);
    if (1..=64).contains(&name.len()) && name.bytes().all(plain) {
        name
    } else {
        "unknown".into()
    }
}

fn ds_record(record: GameRecord) -> Option<AnyRecord> {
    let GameRecord {
        variant,
        rules,
        first,
        layouts,
        actions,
    } = record;
    (variant == Variant::FieldTactics).then_some(AnyRecord::Ds(GameRecord {
        variant,
        rules,
        first,
        layouts,
        actions,
    }))
}

fn st_record(record: stratego::GameRecord) -> Option<AnyRecord> {
    let stratego::GameRecord {
        variant,
        rules,
        first,
        layouts,
        actions,
    } = record;
    (variant == Variant::Stratego).then_some(AnyRecord::Stratego(stratego::GameRecord {
        variant,
        rules,
        first,
        layouts,
        actions,
    }))
}

/// A replay's views belong to nobody. What only a player or a game in setup
/// has is written as absent, whatever was stored.
fn ds_view(view: PlayerView) -> Option<AnyView> {
    let PlayerView {
        variant,
        viewer,
        phase,
        rules,
        turn,
        first,
        ply,
        idle_plies,
        pieces,
        captured,
        legal_moves: _,
        last_move,
        prior_move,
        your_flag: _,
        result,
        setup: _,
    } = view;
    (viewer.is_none() && phase != Phase::Setup).then_some(AnyView::Ds(PlayerView {
        variant,
        viewer: None,
        phase,
        rules,
        turn,
        first,
        ply,
        idle_plies,
        pieces,
        captured,
        legal_moves: vec![],
        last_move,
        prior_move,
        your_flag: None,
        result,
        setup: None,
    }))
}

fn st_view(view: stratego::PlayerView) -> Option<AnyView> {
    let stratego::PlayerView {
        variant,
        viewer,
        phase,
        rules,
        turn,
        first,
        ply,
        idle_plies,
        pieces,
        captured,
        legal_moves: _,
        repeat_banned: _,
        last_move,
        prior_move,
        result,
        setup: _,
    } = view;
    (viewer.is_none() && phase != Phase::Setup).then_some(AnyView::Stratego(stratego::PlayerView {
        variant,
        viewer: None,
        phase,
        rules,
        turn,
        first,
        ply,
        idle_plies,
        pieces,
        captured,
        legal_moves: vec![],
        repeat_banned: vec![],
        last_move,
        prior_move,
        result,
        setup: None,
    }))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use field_tactics_core::stratego::RuleSet as StrategoRules;
    use field_tactics_core::{AnyGame, RuleSet};
    use serde_json::Value;

    use super::*;
    use crate::replay;
    use crate::store::{GameConfig, Matching};

    const ANN: Uuid = Uuid::from_u128(0xA11);
    const BEN: Uuid = Uuid::from_u128(0xBE1);
    const BOT: Uuid = Uuid::from_u128(0xB07);
    const REQUEST: Uuid = Uuid::from_u128(0x4E4);
    const PARTY: Uuid = Uuid::from_u128(0x9A4);

    fn seat(name: &str, account_id: Option<Uuid>, bot: Option<Difficulty>) -> Option<StoredSeat> {
        Some(StoredSeat {
            name: name.into(),
            token_hash: "feedface".into(),
            account_id,
            bot,
            guest: false,
        })
    }

    /// A game as the server stores it, with every private thing it can hold.
    fn stored(variant: Variant, seats: &PerPlayer<Option<StoredSeat>>, over: bool) -> Vec<u8> {
        let mut game = match variant {
            Variant::FieldTactics => AnyGame::new_ds(RuleSet::default(), 5),
            Variant::Stratego => AnyGame::new_stratego(StrategoRules::default(), 5),
        };
        for player in Player::BOTH {
            game.setup_random_fill(player).unwrap();
            game.setup_ready(player).unwrap();
        }
        for ply in 0..60 {
            let turn = game.turn();
            if game.phase() != Phase::Play {
                break;
            }
            let moves = game.view(Some(turn)).legal_cells();
            let (from, to) = moves[(ply * 7) % moves.len()];
            game.play_cells(turn, from, to).unwrap();
        }
        if over && game.phase() == Phase::Play {
            game.resign(game.turn()).unwrap();
        }
        let config = GameConfig {
            variant,
            rules: serde_json::to_value(game.rules()).unwrap(),
            seed: 987_654_321,
            timer_seconds: Some(60),
            game_no: 3,
            matching: Some(Matching {
                pool: "stratego:1v1".into(),
                rated: true,
                request_id: Some(REQUEST),
            }),
            hints: true,
            party: Some(PARTY),
        };
        let names = PerPlayer {
            south: seats.south.as_ref().map(|s| s.name.clone()),
            north: seats.north.as_ref().map(|s| s.name.clone()),
        };
        let record = game.record().unwrap();
        replay::bundle(&record, &names, &config, "K7QXD", game.result()).unwrap()
    }

    fn keys(value: &Value, found: &mut BTreeSet<String>) {
        match value {
            Value::Object(map) => map.iter().for_each(|(key, value)| {
                found.insert(key.clone());
                keys(value, found);
            }),
            Value::Array(list) => list.iter().for_each(|value| keys(value, found)),
            _ => {}
        }
    }

    /// Everything a public copy can say, at any depth. A name added here is
    /// something new that strangers can read.
    const PUBLIC_KEYS: &str = "actions actor_seat attacker bot captured \
        captured_enemy_visible col combat defender display_name engine_build \
        engineer_long_move first from game header hq_entry id idle_plies idx \
        idle_plies_draw immovables_may_start_on_bridge_fronts kind label \
        last_move lateral_movement layouts legal_moves mover mv north outcome \
        owner phase piece_id pieces player ply pos prior_move reason record \
        repeat_banned replay_format result revealed row rules rules_rev seat seats \
        setup shared_by south steps symbol to turn type variant victory \
        view_after viewer winner your_flag";

    #[test]
    fn only_the_named_fields_are_public_and_every_piece_is_shown() {
        let seats = PerPlayer {
            south: seat("Benedict", Some(BEN), None),
            north: seat("Ann", Some(ANN), None),
        };
        let allowed: BTreeSet<&str> = PUBLIC_KEYS.split_whitespace().collect();
        for variant in Variant::ALL {
            let bundle = stored(variant, &seats, true);
            let copy = build(&bundle, &seats, ANN).unwrap();
            assert_eq!(copy.shared_by, Player::North);
            assert_eq!(copy.header.seats[0].display_name, "Player 1");
            assert_eq!(copy.header.seats[1].display_name, "Ann");
            let text = serde_json::to_string(&copy).unwrap();
            let value: Value = serde_json::from_str(&text).unwrap();
            let mut found = BTreeSet::new();
            keys(&value, &mut found);
            let extra: Vec<_> = found
                .iter()
                .filter(|k| !allowed.contains(k.as_str()))
                .collect();
            assert!(extra.is_empty(), "{variant:?}: {extra:?}");

            for secret in [
                "Benedict",
                "K7QXD",
                "987654321",
                "feedface",
                "account",
                "rated",
                "1v1",
                "seed",
                "party",
                "matching",
                "request",
            ] {
                assert!(!text.contains(secret), "{secret}");
            }
            for id in [ANN, BEN, REQUEST, PARTY] {
                assert!(!text.contains(&id.to_string()));
                assert!(!text.contains(&id.simple().to_string()));
            }

            // It plays exactly as it was stored.
            let was: Value = serde_json::from_slice(&bundle).unwrap();
            assert_eq!(value["record"], was["record"]);
            let steps = value["steps"].as_array().unwrap();
            assert_eq!(steps.len(), was["steps"].as_array().unwrap().len());
            for (step, was) in steps.iter().zip(was["steps"].as_array().unwrap()) {
                for part in ["idx", "actor_seat", "label", "view_after"] {
                    assert_eq!(step[part], was[part], "{part}");
                }
                for piece in step["view_after"]["pieces"].as_array().unwrap() {
                    assert!(piece["kind"].is_string());
                }
            }
        }
    }

    #[test]
    fn bots_keep_their_names_and_nobody_else_is_confused_with_one() {
        let seats = PerPlayer {
            south: seat("Player 2", Some(BOT), Some(Difficulty::General)),
            north: seat("Ann", Some(ANN), None),
        };
        let bundle = stored(Variant::Stratego, &seats, true);
        let copy = build(&bundle, &seats, ANN).unwrap();
        assert_eq!(copy.header.seats[0].display_name, "Player 2");
        assert_eq!(copy.header.seats[0].bot, Some(Difficulty::General));
        assert_eq!(copy.header.seats[1].bot, None);
        assert!(
            build(&bundle, &seats, BOT).is_none(),
            "a bot shares nothing"
        );

        let seats = PerPlayer {
            south: seat("player 2", Some(ANN), None),
            north: seat("Zebulon", None, None),
        };
        let copy = build(&stored(Variant::Stratego, &seats, true), &seats, ANN).unwrap();
        assert_eq!(copy.header.seats[1].display_name, "Player 2 (1)");
    }

    #[test]
    fn a_game_that_is_not_over_has_no_public_copy() {
        let seats = PerPlayer {
            south: seat("Ann", Some(ANN), None),
            north: seat("Ben", Some(BEN), None),
        };
        for variant in Variant::ALL {
            let live = stored(variant, &seats, false);
            assert!(build(&live, &seats, ANN).is_none());
            // Not even when the header says that it is.
            let mut claimed: Value = serde_json::from_slice(&live).unwrap();
            claimed["header"]["outcome"] =
                serde_json::json!({"winner": null, "reason": "no_moves"});
            let claimed = serde_json::to_vec(&claimed).unwrap();
            assert!(build(&claimed, &seats, ANN).is_none());
        }
    }

    /// The layout has not changed since replays were first stored. What a
    /// later server may add is left out, and other rules play as stored.
    #[test]
    fn replays_of_other_versions_are_copied_or_refused() {
        let seats = PerPlayer {
            south: seat("Ann", Some(ANN), None),
            north: seat("Ben", Some(BEN), None),
        };
        let bundle: Value =
            serde_json::from_slice(&stored(Variant::FieldTactics, &seats, true)).unwrap();
        let build = |value: &Value| build(&serde_json::to_vec(value).unwrap(), &seats, ANN);

        let mut other_rules = bundle.clone();
        other_rules["rules_rev"] = 1.into();
        other_rules["chat"] = "secret".into();
        other_rules["engine_build"] = "<b>secret</b>".into();
        other_rules["steps"][1]["view_after"]["note"] = "secret".into();
        other_rules["steps"][1]["label"] = "Ben moves".into();
        let copy = build(&other_rules).unwrap();
        assert_eq!(copy.rules_rev, 1);
        assert_eq!(copy.engine_build, "unknown");
        let text = serde_json::to_string(&copy).unwrap();
        assert!(!text.contains("secret") && !text.contains("Ben"));

        let mut newer = bundle.clone();
        newer["replay_format"] = 2.into();
        assert!(build(&newer).is_none());
        let mut short = bundle.clone();
        short["steps"].as_array_mut().unwrap().pop();
        assert!(build(&short).is_none());
        let mut players = bundle;
        players["steps"][1]["view_after"]["viewer"] = "south".into();
        assert!(build(&players).is_none());
    }
}
