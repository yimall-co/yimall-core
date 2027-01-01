/**
 * Sliding window kept in memory. It is best effort: each server instance counts
 * on its own, so production also needs a Vercel Firewall rule (BR-013, D-03).
 */
export function createRateLimiter({ limit, windowMs, now = Date.now }: { limit: number; windowMs: number; now?: () => number }) {
	const hits = new Map<string, number[]>();
	return {
		take(key: string): boolean {
			const since = now() - windowMs;
			for (const [other, times] of hits) if ((times.at(-1) ?? 0) <= since) hits.delete(other);
			const recent = (hits.get(key) ?? []).filter((t) => t > since);
			if (recent.length >= limit) return false;
			hits.set(key, [...recent, now()]);
			return true;
		},
	};
}
