import { useMutation, useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { useSearchParams } from "react-router";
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

/** FR-036 to FR-038. `request` is the logout an application asked for. */
export function Logout() {
	const [query] = useSearchParams();
	const asked = query.get("request");
	const request = asked ? { request: asked } : {};
	const first = useQuery({ queryKey: ["logout", asked], queryFn: async () => viewOf(await send("/authn/logout/resolve", request)) });
	const [next, setNext] = useState<View>();
	const act = useMutation({ mutationFn: ({ path, body }: { path: string; body?: Record<string, unknown> }) => send(path, body), onSuccess: (body) => setNext(viewOf(body)) });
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
			No cerrar
		</Button>
	);
	const ended = { closed: ["Cerraste la sesión", "Ya puedes cerrar esta página."], kept: ["Tu sesión sigue abierta", "Vuelve a la aplicación desde la que llegaste."], none: ["No hay ninguna sesión abierta", "Ya puedes cerrar esta página."], leaving: ["Listo", "Te llevamos de vuelta a la aplicación."] };
	return (
		<Stage art={art(1, view.name === "closed" || view.name === "leaving")} note="Cerrar la sesión también la cierra en las aplicaciones que la usan.">
			{view.name === "confirm" ? (
				<Step direction={direction} title="¿Cerrar sesión?" help={`Cuenta: ${view.session.email}`}>
					<Problem error={act.error} />
					<Actions>
						{keep}
						<Button disabled={act.isPending} onClick={() => close(view.session.sid)}>
							Cerrar sesión
						</Button>
					</Actions>
				</Step>
			) : view.name === "select" ? (
				<Step direction={direction} title="¿Qué sesión quieres cerrar?">
					<Problem error={act.error} />
					<Rows>
						{view.sessions.map(({ sid, email }) => (
							<Row key={sid} disabled={act.isPending} aria-label={`Cerrar la sesión de ${email}`} onClick={() => close(sid)}>
								{email}
							</Row>
						))}
					</Rows>
					<Actions>{keep}</Actions>
				</Step>
			) : (
				<Step direction={direction} title={ended[view.name][0] ?? ""} help={<p role="status">{ended[view.name][1]}</p>} />
			)}
		</Stage>
	);
}
