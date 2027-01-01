"use client";

export const REPLAY_EVENT = "yimall:intro";

export function ReplayIntro({ label }: { label: string }) {
	return (
		<button type="button" className="flex min-h-11 cursor-pointer items-center opacity-80 hover:opacity-100 active:opacity-60 nojs:hidden max-sm:hidden" onClick={() => dispatchEvent(new Event(REPLAY_EVENT))}>
			{label}
		</button>
	);
}
