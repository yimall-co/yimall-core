import "../i18n/account";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { request } from "../lib/api";
import { useSend } from "../lib/send";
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
	const { t } = useTranslation(["account", "common"]);
	const cancel = useSend({ mutationFn: () => request("POST", "/accounts/cancel-deletion", { body: { token: code } }) });
	if (!code || codeOf(cancel.error) === "invalid_link") return <ErrorScreen />;
	return (
		<Stage art={art(cancel.isSuccess ? 1 : 0.5, cancel.isSuccess)} note={t("common:note")}>
			{cancel.isSuccess ? (
				<Step direction={1} title={t("cancelDeletion.doneTitle")} help={<p role="status">{t("cancelDeletion.done")}</p>}>
					<Actions>
						<a href="/account" className={buttonClass("solid")}>
							{t("common:actions.goToAccount")}
						</a>
					</Actions>
				</Step>
			) : (
				<Step direction={0} title={t("cancelDeletion.title")} help={t("cancelDeletion.help")}>
					<Problem error={cancel.error} />
					<Actions>
						<Button disabled={cancel.isPending} onClick={() => cancel.mutate()}>
							{t("cancelDeletion.submit")}
						</Button>
					</Actions>
				</Step>
			)}
		</Stage>
	);
}
