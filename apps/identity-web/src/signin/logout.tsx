import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";
import { useSend } from "../lib/send";
import { art, ErrorScreen, Loading } from "../screens/error";
import { Button } from "../ui/button";
import { failureOf, Problem } from "../ui/problem";
import { Actions, Stage, Step } from "../ui/stage";
import { Row, Rows } from "./common";
import { follow, type OpenSession, readSessions, send } from "./engine";

type View = { name: "confirm"; session: OpenSession } | { name: "select"; sessions: OpenSession[] } | { name: "closed" | "kept" | "none" | "leaving" | "broken" };

function viewOf(body: Record<string, unknown>): View {
	switch (body.action) {
		case "confirm_logout": {
			const [session] = readSessions([body.session]);
			return session ? { name: "confirm", session } : { name: "broken" };
		}
		case "select_session":
			return { name: "select", sessions: readSessions(body.sessions) };
		case "return_to_authorization":
			return { name: follow(body.location) ? "leaving" : "broken" };
		case "logged_out":
			return { name: "closed" };
		case "logout_rejected":
			return { name: "kept" };
		case "no_session":
			return { name: "none" };
		default:
			return { name: "broken" };
	}
}

function Ended({ direction, as }: { direction: 0 | 1; as: "closed" | "kept" | "none" | "leaving" }) {
	const { t } = useTranslation("signin");
	return <Step direction={direction} title={t(`logout.ended.${as}.title`)} help={<p role="status">{t(`logout.ended.${as}.help`)}</p>} />;
}

/** Where the engine sends the browser after a logout with nowhere to go back to (FR-074). */
export function SignedOut() {
	const { t } = useTranslation("signin");
	return (
		<Stage art={art(1, true)} note={t("logout.note")}>
			<Ended direction={0} as="closed" />
		</Stage>
	);
}

/** FR-036 to FR-038. `request` is the logout an application asked for. */
export function Logout() {
	const { t } = useTranslation(["signin", "common"]);
	const [query] = useSearchParams();
	const asked = query.get("request");
	const request = asked ? { request: asked } : {};
	const first = useQuery({ queryKey: ["logout", asked], queryFn: async () => viewOf(await send("/authn/logout/resolve", request)) });
	const [next, setNext] = useState<View>();
	const act = useSend({ mutationFn: ({ path, body }: { path: string; body?: Record<string, unknown> }) => send(path, body), onSuccess: (body) => setNext(viewOf(body)) });
	if (first.isPending) return <Loading />;
	if (first.error) {
		const { kind } = failureOf(first.error);
		return <ErrorScreen retry={kind === "unavailable" || kind === "csrf" ? () => void first.refetch() : undefined} />;
	}
	const view = next ?? first.data;
	if (view.name === "broken") return <ErrorScreen />;
	const direction = next ? 1 : 0;
	const close = (sid: string) => act.mutate({ path: "/authn/logout/confirm", body: { sid, ...request } });
	const keep = (
		<Button variant="soft" disabled={act.isPending} onClick={() => act.mutate({ path: "/authn/logout/reject" })}>
			{t("logout.keep")}
		</Button>
	);
	return (
		<Stage art={art(1, view.name === "closed" || view.name === "leaving")} note={t("logout.note")}>
			{view.name === "confirm" ? (
				<Step direction={direction} title={t("logout.title")} help={t("logout.account", { email: view.session.email })}>
					<Problem error={act.error} />
					<Actions>
						{keep}
						<Button disabled={act.isPending} onClick={() => close(view.session.sid)}>
							{t("common:actions.signOut")}
						</Button>
					</Actions>
				</Step>
			) : view.name === "select" ? (
				<Step direction={direction} title={t("logout.selectTitle")}>
					<Problem error={act.error} />
					<Rows>
						{view.sessions.map(({ sid, email }) => (
							<Row key={sid} disabled={act.isPending} aria-label={t("closeSessionOf", { email })} onClick={() => close(sid)}>
								{email}
							</Row>
						))}
					</Rows>
					<Actions>{keep}</Actions>
				</Step>
			) : (
				<Ended direction={direction} as={view.name} />
			)}
		</Stage>
	);
}
