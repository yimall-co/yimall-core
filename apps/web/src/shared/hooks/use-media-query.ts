"use client";

import { useCallback, useSyncExternalStore } from "react";

/** `serverValue` is used on the server and while hydrating, so both renders match. */
export function useMediaQuery(query: string, serverValue: boolean) {
	const subscribe = useCallback(
		(notify: () => void) => {
			const list = matchMedia(query);
			list.addEventListener("change", notify);
			return () => list.removeEventListener("change", notify);
		},
		[query],
	);
	return useSyncExternalStore(
		subscribe,
		() => matchMedia(query).matches,
		() => serverValue,
	);
}
