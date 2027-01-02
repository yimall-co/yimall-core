import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { lazy, Suspense } from "react";
import { BrowserRouter, Route, Routes } from "react-router";
import { ErrorScreen, Loading } from "./screens/error";
import { SignIn } from "./signin";

const Logout = lazy(() => import("./signin/logout").then((m) => ({ default: m.Logout })));
const Consent = lazy(() => import("./consent").then((m) => ({ default: m.Consent })));
const Account = lazy(() => import("./account").then((m) => ({ default: m.Account })));
const CancelDeletion = lazy(() => import("./account/cancel-deletion").then((m) => ({ default: m.CancelDeletion })));

/** Every failure is shown: nothing is repeated behind the person's back, nor read again on focus. */
const queries = new QueryClient({ defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false, refetchOnReconnect: false, staleTime: Number.POSITIVE_INFINITY } } });

export function App() {
	return (
		<QueryClientProvider client={queries}>
			<BrowserRouter>
				<Suspense fallback={<Loading />}>
					<Routes>
						<Route path="/signin/requests/:id" element={<SignIn />} />
						<Route path="/signin/logout" element={<Logout />} />
						<Route path="/consent/requests/:id" element={<Consent />} />
						<Route path="/account/deletion/cancel" element={<CancelDeletion />} />
						<Route path="/account/*" element={<Account />} />
						<Route path="*" element={<ErrorScreen />} />
					</Routes>
				</Suspense>
			</BrowserRouter>
		</QueryClientProvider>
	);
}
