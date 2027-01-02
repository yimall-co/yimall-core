import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { request } from "../lib/api";
import { art, ErrorScreen } from "../screens/error";
import { Button, buttonClass } from "../ui/button";
import { codeOf, Problem } from "../ui/problem";
import { Actions, Stage, Step } from "../ui/stage";

/** Takes the code of the link out of the visible address (FR-055). */
function takeToken(): string {
	const url = new URL(window.location.href);
	const token = url.searchParams.get("token") ?? "";
	if (token) {
		url.searchParams.delete("token");
		window.history.replaceState(null, "", url);
	}
	return token;
}
// Read once, when this part loads: a second render must not find it gone.
const token = takeToken();

/** Opening the link cancels nothing: it has to be confirmed (FR-054). */
export function CancelDeletion() {
	const [code] = useState(token);
	const cancel = useMutation({ mutationFn: () => request("POST", "/accounts/cancel-deletion", { body: { token: code } }) });
	if (!code || codeOf(cancel.error) === "invalid_link") return <ErrorScreen />;
	return (
		<Stage art={art(cancel.isSuccess ? 1 : 0.5, cancel.isSuccess)} note="Una sola cuenta para todos los productos de Yimall.">
			{cancel.isSuccess ? (
				<Step direction={1} title="Recuperaste tu cuenta" help={<p role="status">Ya puedes volver a entrar.</p>}>
					<Actions>
						<a href="/account" className={buttonClass("solid")}>
							Ir a Mi cuenta
						</a>
					</Actions>
				</Step>
			) : (
				<Step direction={0} title="¿Recuperar tu cuenta?" help="Cancelaremos el borrado y podrás volver a entrar como antes.">
					<Problem error={cancel.error} />
					<Actions>
						<Button disabled={cancel.isPending} onClick={() => cancel.mutate()}>
							Recuperar mi cuenta
						</Button>
					</Actions>
				</Step>
			)}
		</Stage>
	);
}
