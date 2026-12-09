import type * as THREE from 'three';
import type { PieceKind, Player } from '../engine/types';
import { buildHidden, buildModel, hiddenHeight, modelHeight } from './models';
import { BLOCK_SET } from './sets/block';
import { FIGURE_SET } from './sets/figure';

/** A complete family of 3D piece models. Every model stands on y = 0 and faces -z. */
export interface ModelSet {
	id: string;
	label: string;
	blurb: string;
	build(kind: PieceKind, owner: Player): THREE.Group;
	/** Height of the model, used to float its label above it. */
	height(kind: PieceKind): number;
	/** What the opponent sees of a piece. */
	buildHidden(owner: Player): THREE.Group;
	hiddenHeight(): number;
}

export const TOY_SET: ModelSet = {
	id: 'toy',
	label: 'Toy soldiers',
	blurb: 'Round little soldiers with caps, plus a tank, a plane and a horse.',
	build: buildModel,
	height: modelHeight,
	buildHidden,
	hiddenHeight
};

/** Further sets are registered here as they are drawn. */
export const MODEL_SETS: readonly ModelSet[] = [TOY_SET, BLOCK_SET, FIGURE_SET];

export function getModelSet(id: string | null | undefined): ModelSet {
	return MODEL_SETS.find((set) => set.id === id) ?? TOY_SET;
}
