<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import type { GameRecord, Player } from '../engine/types';
	import { EngineWorker } from '../engine/worker-client';
	import { accountStore } from '../online/account.svelte';
	import { describe, estimate, saveReview, surprise, verdict, type Decision } from './review';

	let { record, names, initial, owner, historyRef, oninspect }: {
		record: GameRecord;
		names: Record<Player, string>;
		initial: Player | null;
		owner: Player | null;
		historyRef: string | null;
		oninspect?: (player: Player, before: number) => void;
	} = $props();

	let player = $state<Player>(untrack(() => initial ?? 'south'));
	let rows = $state.raw<Decision[] | null>(null);
	let failed = $state(false);
	let page = $state(0);
	const variant = $derived(record.variant ?? 'field_tactics');
	const decisions = $derived(rows?.filter(r => r.player === player) ?? []);
	const largestMiss = $derived(decisions.reduce((best, row, index) => row.quality < decisions[best].quality ? index : best, 0));
	const strength = $derived(estimate(variant, decisions));
	const fights = $derived(decisions.flatMap(r => surprise(r) ?? []));
	const perPage = 5;

	onMount(() => {
		let worker: EngineWorker;
		try { worker = new EngineWorker(); } catch { failed = true; return; }
		void worker.review(record).then(result => { rows = result; }, () => { failed = true; }).finally(() => worker.terminate());
		return () => worker.terminate();
	});

	$effect(() => {
		if (!rows || !owner || !historyRef || !accountStore.client || accountStore.account?.kind !== 'full') return;
		const own = rows.filter(r => r.player === owner);
		const result = estimate(variant, own);
		if (result) void saveReview(accountStore.client, historyRef, owner, own.length, result);
	});
</script>

<details class="review">
	<summary>Move review · {rows ? `${rows.length} decisions` : failed ? 'unavailable' : 'analyzing…'}</summary>
	{#if failed}
		<p>Couldn’t analyze this record. Review requires a completed game with compatible rules.</p>
	{:else if rows}
		<label>Review
			<select bind:value={player} onchange={() => page = 0}>
				<option value="south">South · {names.south}</option>
				<option value="north">North · {names.north}</option>
			</select>
		</label>
		<p><strong>{decisions.length} meaningful choices</strong> · {decisions.filter(r => r.quality === 1).length} top picks</p>
		{#if decisions[largestMiss]?.quality < 10 / 11}
			<button type="button" onclick={() => page = Math.floor(largestMiss / perPage)}>Biggest missed opportunity · #{decisions[largestMiss].step}</button>
		{/if}
		{#if strength}
			<p><strong>≈ {strength.rating} Elo</strong> this game · rough range {strength.lower}–{strength.upper}</p>
		{:else}
			<p>No Elo estimate: {decisions.length < 15 ? 'need at least 15 meaningful choices' : 'outside the measured bot range'}.</p>
		{/if}
		<p>Compared with calibrated bots. Your official rating is unaffected.</p>
		<p><strong>Hidden information:</strong> {fights.filter(f => f.probability < 0.25).length} unexpected outcomes in {fights.length} uncertain attacks (under 25% forecast). Combat follows fixed rules.</p>
		<details>
			<summary>How to read the scores</summary>
			<p>Only the mover’s knowledge before each turn counts. Higher scores are better.
				{#if variant === 'stratego'}The General bot weighs captures, safety, scouting and progress without random variation.
				{:else}Points estimate material and progress after an immediate capture reply across 32 possible layouts. Winning the game carries a large bonus.{/if}
				We skip forced moves and positions where all scores differ by less than a point. The strongest other legal move is shown. Surprises never change that turn’s grade.</p>
			<p>The estimate compares average move quality to bot games. The range reflects game-to-game variation and sample size. Human play can differ considerably from bot play.</p>
			{#if owner && historyRef && accountStore.account?.kind === 'full'}
				<p>Your estimate, range, decision count and analyzer version can be saved to your private history.</p>
			{/if}
		</details>
		{#each decisions.slice(page * perPage, (page + 1) * perPage) as row (row.step)}
			{@const event = surprise(row)}
			<article>
				<strong>#{row.step} · {verdict(row)}</strong> of {row.choices} moves
				<p>Played: {describe(row.played, variant, player)}</p>
				<p>Alternative: {describe(row.alternative, variant, player)}</p>
				{#if event}<p>Afterward: {event.result} · {Math.round(event.probability * 100)}% forecast.</p>{/if}
				{#if oninspect}<button type="button" onclick={() => oninspect?.(player, row.step - 1)}>See position before #{row.step}</button>{/if}
			</article>
		{/each}
		{#if decisions.length > perPage}
			<button type="button" disabled={page === 0} onclick={() => page--}>Previous</button>
			{page + 1} / {Math.ceil(decisions.length / perPage)}
			<button type="button" disabled={(page + 1) * perPage >= decisions.length} onclick={() => page++}>Next</button>
		{/if}
	{/if}
</details>

<style>
	.review { text-align: left; font-size: .92rem; line-height: 1.45; min-width: 0; overflow-wrap: anywhere; }
	summary { cursor: pointer; font-weight: 650; padding-block: .5rem; }
	p { margin: .35rem 0; }
	article { border-top: 1px solid currentColor; margin-block: .65rem; padding-top: .6rem; }
	select { max-width: 100%; }
</style>
