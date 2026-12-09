import type { PieceKind, RuleSet } from './engine/types';

export type PieceGroup = 'officer' | 'special' | 'immobile';

export interface PieceInfo {
	kind: PieceKind;
	name: string;
	/** Short label shown on tokens. */
	short: string;
	group: PieceGroup;
	/** 0 (General) to 8 (Second Lieutenant) for officers. */
	rank: number | null;
}

const info = (
	kind: PieceKind,
	name: string,
	short: string,
	group: PieceGroup,
	rank: number | null = null
): PieceInfo => ({ kind, name, short, group, rank });

/** Strongest officer first, then the special pieces, then the immobile ones. */
export const PIECE_ORDER: readonly PieceKind[] = [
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
	flag: info('flag', 'Regiment', 'REG', 'immobile')
};

/** Copies of each piece one side starts with (23 in total, filling a half-board). */
export const ROSTER: Record<PieceKind, number> = {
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

export function pieceName(kind: PieceKind | null | undefined): string {
	return kind ? PIECES[kind].name : 'Hidden piece';
}

/** How a piece moves, in plain words, for the rules the game is using. */
export function movementText(
	kind: PieceKind,
	rules: Pick<RuleSet, 'engineer_long_move' | 'lateral_movement'>
): string {
	switch (kind) {
		case 'mine':
		case 'flag':
			return 'Never moves.';
		case 'airplane':
			return `Flies any distance forward or back along its column, over pieces and across the river, or ${rules.lateral_movement === 'unlimited' ? 'any distance' : 'one cell'} sideways.`;
		case 'tank':
		case 'cavalry':
			return 'Up to two cells forward, or one cell sideways or back. It cannot jump: if the first cell is occupied it can only attack that piece.';
		case 'engineer':
			return rules.engineer_long_move
				? 'Slides any distance up, down, left or right along open cells. It cannot jump, and it crosses the river only on a bridge.'
				: 'Steps one cell up, down, left or right.';
		default:
			return 'Steps one cell up, down, left or right.';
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
	}
}
