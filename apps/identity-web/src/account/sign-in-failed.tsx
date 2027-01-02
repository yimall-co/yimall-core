import "../i18n/account";
import { useTranslation } from "react-i18next";
import { art } from "../screens/error";
import { buttonClass } from "../ui/button";
import { Actions, Stage, Step } from "../ui/stage";

/** The engine could not finish the sign-in of «Mi cuenta» (FR-075). It repeats only when asked: a lasting failure would be a loop. */
export function SignInFailed() {
	const { t } = useTranslation(["account", "common"]);
	return (
		<Stage art={art(0)} note={t("common:note")}>
			<Step direction={0} title={t("signInFailed.title")} help={t("signInFailed.help")}>
				<Actions>
					<a href="/account" className={buttonClass("solid")}>
						{t("signInFailed.retry")}
					</a>
				</Actions>
			</Step>
		</Stage>
	);
}
