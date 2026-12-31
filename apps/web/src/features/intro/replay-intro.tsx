"use client";

export const REPLAY_EVENT = "yimall:intro";

export function ReplayIntro({ label }: { label: string }) {
	return (
		<button type="button" className="js-only" onClick={() => dispatchEvent(new Event(REPLAY_EVENT))}>
			{label}
		</button>
	);
}
