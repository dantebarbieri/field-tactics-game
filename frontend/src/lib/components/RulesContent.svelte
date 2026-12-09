<script lang="ts">
	import type { Variant } from '$lib/engine/types';
	import { orderFor, PIECES, rosterFor } from '$lib/pieces';
	import RankIcon from './RankIcon.svelte';

	let { game = 'field_tactics' }: { game?: Variant } = $props();
</script>

<div class="rules">
	{#if game === 'stratego'}
		<section>
			<h3>Goal</h3>
			<p>
				Capture the enemy <strong>Flag</strong> by moving any piece onto it. You also win if the other side has no piece that can move.
			</p>
		</section>

		<section>
			<h3>Setting up</h3>
			<p>
				Each army has 40 pieces, placed anywhere on the four rows nearest you; the two lakes in the middle are closed to everyone. Place them
				from the tray, or press <strong>Random fill</strong> to deal whatever is left (the random layout keeps the Flag on the back row, with Bombs
				near it). Enemy pieces are hidden from you, and yours from them, until a fight shows them. The red army always moves first.
			</p>
		</section>

		<section>
			<h3>Taking turns</h3>
			<p>
				Players alternate, moving one piece each turn. You must move or attack if you can; you may not pass. Pieces step one square up, down, left or
				right, never diagonally, and never onto a lake or a friendly piece. Moving onto an enemy piece is an attack.
			</p>
		</section>

		<section>
			<h3>Fighting</h3>
			<p>
				Both pieces are shown to both players. The higher rank wins and takes the square; equal ranks both leave the board. After a fight the
				survivor is hidden again, so the Replay and Stamp aids help you remember it. Open <strong>Strength</strong> for the full chart.
			</p>
			<ul>
				<li>The <strong>Marshal</strong> is the highest rank, then General, Colonel, Major, Captain, Lieutenant, Sergeant, Miner and Scout. The Spy is lowest.</li>
				<li>The <strong>Spy</strong> defeats the Marshal only when the Spy is the one attacking. In every other fight the Spy loses.</li>
				<li>A <strong>Bomb</strong> destroys any piece that attacks it and stays where it is. Only a <strong>Miner</strong> defuses a Bomb: the Miner removes it and takes its square.</li>
				<li>Any piece that attacks the <strong>Flag</strong> captures it and wins the game.</li>
			</ul>
		</section>

		<section>
			<h3>Moving</h3>
			<ul>
				<li>Every piece but the Scout, Bomb and Flag moves one square.</li>
				<li>The <strong>Scout</strong> moves any number of empty squares in a straight line, never over a piece or a lake, and may attack at the end of that move. A long Scout move shows the Scout to both players.</li>
				<li>Bombs and the Flag never move.</li>
				<li>A piece may not move back and forth between the same two squares three turns in a row. A fight, or moving another piece in between, starts the count again.</li>
			</ul>
		</section>

		<section>
			<h3>Ending the game</h3>
			<p>
				You lose if your Flag is captured, if none of your pieces can move, or if you resign. This app also draws a game after 400 moves in a row
				without a fight, and in an online game with a timer, running out of time loses; games against the computer are never timed. The rules
				follow Hasbro's 1999 Stratego instructions, the classic two-player game, without the optional tournament variations.
			</p>
		</section>
	{:else}
	<section>
		<h3>Goal</h3>
		<p>
			Win by moving one of your six senior pieces (General, Lt. General, Major General, Colonel, Lt. Colonel or Major) into the enemy
			<strong>base camp</strong>, the wide cell in the middle of their back row. You also win if the other side has no pieces left that can
			move. Taking the Regiment does <em>not</em> win the game.
		</p>
	</section>

	<section>
		<h3>Setting up</h3>
		<p>
			Each side has 23 pieces for the 23 cells on its half of the board. Place them yourself from the tray, or press <strong>Random fill</strong>
			to deal whatever is left. <strong>Chance</strong> deals a fresh random layout; you can then drag or tap pieces to rearrange. Mines and the
			Regiment may not stand on the two cells in front of a bridge. Nothing is placed on the river or a bridge. When you press <strong>Ready</strong>
			the game starts as soon as both sides are ready; the first player is chosen at random.
		</p>
	</section>

	<section>
		<h3>Taking turns</h3>
		<p>Players alternate, moving one piece each turn. You must move if you can. Moving onto an enemy piece is an attack.</p>
	</section>

	<section>
		<h3>Fighting</h3>
		<p>
			The stronger piece wins and the other leaves the board. Equal pieces both leave. Enemy pieces stay face-down until the end of the game, so
			a fight only tells you how it ended; use that to work out what you ran into. A captured piece is shown in the bank beside the board.
			Open <strong>Strength</strong> for the full chart.
		</p>
		<ul>
			<li><strong>Generals</strong> beat everything except a Mine and the Spy, and they are the only pieces that beat an Airplane.</li>
			<li><strong>Field officers</strong> (Colonel, Lt. Colonel, Major) cannot beat a General, a Tank or an Airplane.</li>
			<li><strong>Company officers</strong> (Captain, 1st and 2nd Lieutenant) beat the Cavalry, Engineer and Spy.</li>
			<li>The <strong>Tank</strong> cannot beat a Mine or an Airplane. The <strong>Cavalry</strong> only beats the Engineer and the Spy.</li>
			<li>The <strong>Engineer</strong> beats Mines and the Spy but loses to the Cavalry. The <strong>Spy</strong> beats Generals and loses to almost everything else.</li>
			<li>A <strong>Mine</strong> always disappears when anything fights it. It ties most pieces but loses to the Airplane and the Engineer.</li>
			<li>
				The <strong>Regiment</strong> cannot move. In a fight it is as strong as the piece directly behind it (the cell next to it towards your back
				row). With an enemy piece or nothing behind it, it loses to anything.
			</li>
		</ul>
	</section>

	<section>
		<h3>Moving</h3>
		<ul>
			<li>Generals, field and company officers and the Spy: one cell up, down, left or right.</li>
			<li>
				Airplane: any distance forward or back along its column, over pieces and across the river, and the only piece that may cross the river
				away from a bridge. Sideways it moves one cell; the <em>Lateral Movement</em> setting can raise that to any distance.
			</li>
			<li>Tank and Cavalry: up to two cells forward, one cell sideways or back. They cannot jump: if the first cell is occupied they may only attack that piece.</li>
			<li>Engineer: any distance in a straight line along open cells, crossing the river only by a bridge.</li>
			<li>Mines and the Regiment never move.</li>
			<li>A bridge joins the cell in front of it on one bank to the cell in front of it on the other. Crossing counts as one step and you cannot stop on the bridge.</li>
		</ul>
	</section>

	<section>
		<h3>Ending the game</h3>
		<p>
			You lose if all your pieces are gone, if you have only Mines and the Regiment left (nothing can move), or if you resign. If both sides lose
			their last pieces together it is a draw. After 200 moves in a row without a piece being taken the game is a draw. In an online game with a
			timer, running out of time loses the game; games against the computer are never timed.
		</p>
	</section>
	{/if}

	<section>
		<h3>Stamps and Replay</h3>
		<p>
			<strong>Stamps</strong> are private notes: drag or tap a rank onto a hidden enemy piece to mark what you think it is. Only you see them, they
			follow the piece when it moves and they change nothing in the rules. <strong>Replay</strong> plays the last move again, which is handy if you
			looked away and want to stamp a piece. With reduced motion it highlights the move instead.
		</p>
	</section>

	<section>
		<h3>Your army</h3>
		<ul class="army">
			{#each orderFor(game) as kind (kind)}
				<li>
					<RankIcon {kind} size={22} />
					<span>{PIECES[kind].name}</span>
					<b>×{rosterFor(game)[kind]}</b>
				</li>
			{/each}
		</ul>
	</section>
</div>

<style>
	.rules {
		display: grid;
		gap: 1rem;
		line-height: 1.55;
	}

	h3 {
		margin: 0 0 0.25rem;
		font-size: 0.95rem;
	}

	p {
		margin: 0;
	}

	ul {
		margin: 0.4rem 0 0;
		padding-left: 1.2rem;
	}

	li + li {
		margin-top: 0.25rem;
	}

	.army {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(13rem, 1fr));
		gap: 0.3rem 1rem;
		padding: 0;
		list-style: none;
	}

	.army li {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin: 0;
	}

	.army b {
		margin-left: auto;
		color: var(--muted);
	}
</style>
