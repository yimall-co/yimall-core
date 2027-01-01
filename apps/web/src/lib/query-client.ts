import { environmentManager, QueryClient } from "@tanstack/react-query";

const makeQueryClient = () =>
	new QueryClient({
		defaultOptions: {
			queries: { staleTime: 60_000, refetchOnWindowFocus: false },
			// Sending a contact is never retried: one press, one email (FR-025).
			mutations: { retry: 0 },
		},
	});

let browserClient: QueryClient | undefined;

export function getQueryClient() {
	if (environmentManager.isServer()) return makeQueryClient();
	return (browserClient ??= makeQueryClient());
}
