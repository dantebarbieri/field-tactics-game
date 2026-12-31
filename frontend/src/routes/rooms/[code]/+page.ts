import { resolve } from '$app/paths';
import { redirect } from '@sveltejs/kit';

/** The accounts service links matched games as `/rooms/{code}`; the online page handles them. */
export function load({ params }: { params: { code: string } }) {
	redirect(307, resolve(`/online?code=${encodeURIComponent(params.code)}`));
}
