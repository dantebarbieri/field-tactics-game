import type { AnyRuleSet, DsKind, PieceKind, StKind, Variant } from './engine/types';

export type PieceGroup = 'officer' | 'special' | 'immobile';

export interface PieceInfo {
	kind: PieceKind;
	name: string;
	/** Short label for places that have no room for a name. */
	short: string;
	group: PieceGroup;
	/**
	 * Field Tactics: 0 (General) to 8 (Second Lieutenant) for officers, lower is stronger.
	 * Stratego: 10 (Marshal) to 1 (Spy) for the pieces that have a rank, higher is stronger.
	 */
	rank: number | null;
}

const info = (
	kind: PieceKind,
	name: string,
	short: string,
	group: PieceGroup,
	rank: number | null = null
): PieceInfo => ({ kind, name, short, group, rank });

/** Which game a piece belongs to. Stratego kinds carry an `st_` prefix on the wire. */
export function gameOfKind(kind: PieceKind): Variant {
	return kind.startsWith('st_') ? 'stratego' : 'field_tactics';
}

/** Strongest officer first, then the special pieces, then the immobile ones. */
export const PIECE_ORDER: readonly DsKind[] = [
	'general',
	'lt_general',
	'major_general',
	'colonel',
	'lt_colonel',
	'major',
	'captain',
	'first_lieutenant',
	'second_lieutenant',
	'airplane',
	'tank',
	'cavalry',
	'engineer',
	'spy',
	'mine',
	'flag'
];

export const STRATEGO_ORDER: readonly StKind[] = [
	'st_marshal',
	'st_general',
	'st_colonel',
	'st_major',
	'st_captain',
	'st_lieutenant',
	'st_sergeant',
	'st_miner',
	'st_scout',
	'st_spy',
	'st_bomb',
	'st_flag'
];

export const PIECES: Record<PieceKind, PieceInfo> = {
	general: info('general', 'General', 'G', 'officer', 0),
	lt_general: info('lt_general', 'Lt. General', 'LG', 'officer', 1),
	major_general: info('major_general', 'Major General', 'MG', 'officer', 2),
	colonel: info('colonel', 'Colonel', 'COL', 'officer', 3),
	lt_colonel: info('lt_colonel', 'Lt. Colonel', 'LTC', 'officer', 4),
	major: info('major', 'Major', 'MAJ', 'officer', 5),
	captain: info('captain', 'Captain', 'CPT', 'officer', 6),
	first_lieutenant: info('first_lieutenant', '1st Lieutenant', '1LT', 'officer', 7),
	second_lieutenant: info('second_lieutenant', '2nd Lieutenant', '2LT', 'officer', 8),
	airplane: info('airplane', 'Airplane', 'AIR', 'special'),
	tank: info('tank', 'Tank', 'TNK', 'special'),
	cavalry: info('cavalry', 'Cavalry', 'CAV', 'special'),
	engineer: info('engineer', 'Engineer', 'ENG', 'special'),
	spy: info('spy', 'Spy', 'SPY', 'special'),
	mine: info('mine', 'Mine', 'MINE', 'immobile'),
	// The kind id stays `flag` in the engine and on the wire; players only ever see "Regiment".
	flag: info('flag', 'Regiment', 'REG', 'immobile'),
	st_marshal: info('st_marshal', 'Marshal', 'MSL', 'officer', 10),
	st_general: info('st_general', 'General', 'GEN', 'officer', 9),
	st_colonel: info('st_colonel', 'Colonel', 'COL', 'officer', 8),
	st_major: info('st_major', 'Major', 'MAJ', 'officer', 7),
	st_captain: info('st_captain', 'Captain', 'CPT', 'officer', 6),
	st_lieutenant: info('st_lieutenant', 'Lieutenant', 'LT', 'officer', 5),
	st_sergeant: info('st_sergeant', 'Sergeant', 'SGT', 'officer', 4),
	st_miner: info('st_miner', 'Miner', 'MNR', 'special', 3),
	st_scout: info('st_scout', 'Scout', 'SCT', 'special', 2),
	st_spy: info('st_spy', 'Spy', 'SPY', 'special', 1),
	st_bomb: info('st_bomb', 'Bomb', 'BMB', 'immobile'),
	st_flag: info('st_flag', 'Flag', 'FLG', 'immobile')
};

/** Copies of each Field Tactics piece one side starts with (23 in total, filling a half-board). */
export const ROSTER: Record<DsKind, number> = {
	general: 1,
	lt_general: 1,
	major_general: 1,
	colonel: 1,
	lt_colonel: 1,
	major: 1,
	captain: 2,
	first_lieutenant: 2,
	second_lieutenant: 2,
	airplane: 2,
	tank: 2,
	cavalry: 1,
	engineer: 2,
	spy: 1,
	mine: 2,
	flag: 1
};

/** Copies of each classic Stratego piece one side starts with (40 in total, filling four rows). */
export const STRATEGO_ROSTER: Record<StKind, number> = {
	st_marshal: 1,
	st_general: 1,
	st_colonel: 2,
	st_major: 3,
	st_captain: 4,
	st_lieutenant: 4,
	st_sergeant: 4,
	st_miner: 5,
	st_scout: 8,
	st_spy: 1,
	st_bomb: 6,
	st_flag: 1
};

/** The pieces of one game, in the order the pool and stamp tray list them. */
export function orderFor(game: Variant): readonly PieceKind[] {
	return game === 'stratego' ? STRATEGO_ORDER : PIECE_ORDER;
}

/** The starting army of one game. */
export function rosterFor(game: Variant): Partial<Record<PieceKind, number>> {
	return game === 'stratego' ? STRATEGO_ROSTER : ROSTER;
}

/** The pieces that never move. */
export function immovableFor(game: Variant): readonly PieceKind[] {
	return game === 'stratego' ? ['st_bomb', 'st_flag'] : ['mine', 'flag'];
}

export function armySize(game: Variant): number {
	return Object.values(rosterFor(game)).reduce((sum, count) => sum + (count ?? 0), 0);
}

export function pieceName(kind: PieceKind | null | undefined): string {
	return kind ? PIECES[kind].name : 'Hidden piece';
}

/** Whether the capture banks show what was taken. Stratego always does; Field Tactics has a setting. */
export function capturedVisible(rules: AnyRuleSet): boolean {
	return 'captured_enemy_visible' in rules ? rules.captured_enemy_visible : true;
}

/** How a piece moves, in plain words, for the rules the game is using. */
export function movementText(kind: PieceKind, rules: AnyRuleSet): string {
	const ds = 'lateral_movement' in rules ? rules : null;
	switch (kind) {
		case 'mine':
		case 'flag':
		case 'st_bomb':
		case 'st_flag':
			return 'Never moves.';
		case 'airplane':
			return `Flies any distance forward or back along its column, over pieces and across the river, or ${ds?.lateral_movement === 'unlimited' ? 'any distance' : 'one cell'} sideways.`;
		case 'tank':
		case 'cavalry':
			return 'Up to two cells forward, or one cell sideways or back. It cannot jump: if the first cell is occupied it can only attack that piece.';
		case 'engineer':
			return ds?.engineer_long_move
				? 'Slides any distance up, down, left or right along open cells. It cannot jump, and it crosses the river only on a bridge.'
				: 'Steps one cell up, down, left or right.';
		case 'st_scout':
			return 'Slides any distance up, down, left or right along open squares, and may attack at the end of the slide. It cannot jump over pieces or lakes, and moving more than one square gives away that it is a Scout.';
		default:
			return gameOfKind(kind) === 'stratego'
				? 'Steps one square up, down, left or right.'
				: 'Steps one cell up, down, left or right.';
	}
}

/** One line on what makes the piece special. */
export function roleText(kind: PieceKind): string {
	switch (kind) {
		case 'general':
			return 'The strongest rank. Only the Spy beats it, and a Mine takes it out along with itself.';
		case 'lt_general':
		case 'major_general':
			return 'A senior officer that outranks every lower officer, and beats the Airplane and Tank.';
		case 'colonel':
		case 'lt_colonel':
		case 'major':
			return 'A field officer. Can take the enemy base camp. Cannot beat a General, Tank or Airplane.';
		case 'captain':
		case 'first_lieutenant':
		case 'second_lieutenant':
			return 'A company officer. Beats the Cavalry, Engineer and Spy; equal ranks trade off.';
		case 'airplane':
			return 'Fast and hard to catch. Only a General beats it, and it clears Mines.';
		case 'tank':
			return 'Hits hard on the move, but cannot beat a Mine or an Airplane.';
		case 'cavalry':
			return 'Quick, but it only beats the Engineer and the Spy.';
		case 'engineer':
			return 'Clears Mines and beats the Spy, but loses to the Cavalry.';
		case 'spy':
			return 'Weak on its own, but it defeats a General.';
		case 'mine':
			return 'Sits still and always disappears in a fight. It ties most pieces, but loses to the Airplane and the Engineer.';
		case 'flag':
			return 'Cannot move. In a fight it is as strong as your piece directly behind it; with nothing behind it, it loses.';
		case 'st_marshal':
			return 'The highest rank. It beats every lower rank, and two Marshals remove each other. Only a Spy that attacks it first, or a Bomb, can take it out.';
		case 'st_general':
			return 'The second highest rank. It beats every piece below it and removes itself on a Bomb.';
		case 'st_colonel':
		case 'st_major':
		case 'st_captain':
		case 'st_lieutenant':
		case 'st_sergeant':
			return 'Beats every lower rank. Equal ranks are both removed, and a Bomb removes it.';
		case 'st_miner':
			return 'The only piece that can defuse a Bomb. Otherwise it only beats a Scout or a Spy.';
		case 'st_scout':
			return 'Rank 2, but quick: it can cross the board in one move. It beats only the Spy.';
		case 'st_spy':
			return 'The weakest piece, but it takes down the Marshal when the Spy attacks first.';
		case 'st_bomb':
			return 'Cannot move. It removes any piece that attacks it, except a Miner, which defuses it.';
		case 'st_flag':
			return 'Cannot move. Capture the enemy Flag with any piece to win; keep your own well guarded.';
	}
}
