import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useParams } from "react-router";
import { useSend } from "../lib/send";
import type { Step as Next } from "../lib/steps";
import { art, ErrorScreen, Loading } from "../screens/error";
import { Button, buttonClass } from "../ui/button";
import { part } from "../ui/part";
import { codeOf, failureOf, Problem } from "../ui/problem";
import { Actions, type Direction, Stage, Step } from "../ui/stage";
import { Row, Rows } from "./common";
import { act, follow } from "./engine";
import { Login } from "./login";

const SecondFactor = part("second-factor", () => import("./second-factor").then((m) => m.SecondFactor));
const Enroll = part("enroll", () => import("./enroll").then((m) => m.Enroll));
const BackupCodes = part("backup-codes", () => import("./enroll").then((m) => m.BackupCodes));
const Recover = part("recover", () => import("./recover").then((m) => m.Recover));
const Register = part("register", () => import("./register").then((m) => m.Register));

type View =
	| { name: "login"; hint: string; notice?: string }
	| { name: "select"; accounts: { sub: string; email: string }[] }
	| { name: "second-factor" | "enroll" | "register" | "leaving" | "broken" | "password-changed" | "account-created" }
	| { name: "recover"; hint: string }
	| { name: "backup"; codes: string[]; location: unknown };

const PROGRESS: Partial<Record<View["name"], number>> = { "second-factor": 2 / 3, enroll: 2 / 3, backup: 2 / 3, recover: 0.25 };
const DONE: View["name"][] = ["leaving", "password-changed", "account-created"];

export function SignIn() {
	const { id = "" } = useParams();
	const first = useQuery({ queryKey: ["step", id], queryFn: () => act(id, "resolve") });
	if (first.isPending) return <Loading />;
	if (first.error) {
		const failure = failureOf(first.error);
		return <ErrorScreen correlationId={"correlationId" in failure ? failure.correlationId : undefined} retry={failure.kind === "unavailable" || failure.kind === "csrf" ? () => void first.refetch() : undefined} />;
	}
	return <Flow key={id} id={id} first={first.data} />;
}

const viewOf = (next: Next): View => {
	switch (next.action) {
		case "login":
			return { name: "login", hint: next.loginHint ?? "" };
		case "select_account":
			return { name: "select", accounts: next.accounts };
		case "second_factor":
			return { name: "second-factor" };
		case "factor_enrollment":
			return { name: "enroll" };
		case "self_registration":
			return { name: "register" };
		case "return_to_authorization":
			return { name: follow(next.location) ? "leaving" : "broken" };
	}
};

function Flow({ id, first }: { id: string; first: Next }) {
	const { t } = useTranslation(["signin", "common"]);
	const [view, setView] = useState<View>(() => viewOf(first));
	const [direction, setDirection] = useState<Direction>(0);
	const [progress, setProgress] = useState(0);
	const show = (next: View, towards: Direction = 1) => {
		setView(next);
		setDirection(towards);
		setProgress(PROGRESS[next.name] ?? 0);
	};
	/** The request is over, wherever the person was (FR-004). */
	const gone = () => show({ name: "broken" });
	const advance = (next: Next) => show(viewOf(next));
	/** Actions of the flow itself: cancel, choose an account, go to register and back. */
	const move = useSend({
		mutationFn: ({ step, body }: { step: string; body?: Record<string, unknown> }) => act(id, step, body),
		onSuccess: advance,
		onError: (error, { step }) => step !== "registration-return" && codeOf(error) === "gone" && gone(),
	});
	const leave = (body: Record<string, unknown>) => show({ name: follow(body.location) ? "leaving" : "broken" });
	const restart = () => show({ name: "login", hint: "", notice: t("login.expired") }, -1);
	/** Back to the sign-in of this request, if it is still alive (FR-033 to FR-035). */
	const back = (otherwise: () => void) =>
		move.mutate({ step: "registration-return" }, { onError: (error) => failureOf(error).kind === "gone" && otherwise() });

	if (view.name === "broken") return <ErrorScreen direction={direction} />;
	const problem = <Problem error={move.error} known={["gone"]} className="mb-6" />;
	return (
		<Stage art={art(progress, DONE.includes(view.name))} note={t(view.name === "register" ? "register.note" : "common:note")}>
			{problem}
			{view.name === "login" && (
				<Login
					id={id}
					direction={direction}
					hint={view.hint}
					notice={view.notice}
					onNext={advance}
					onPassword={(shown) => setProgress(shown ? 1 / 3 : 0)}
					onRecover={(hint) => show({ name: "recover", hint })}
					onRegister={() => move.mutate({ step: "self-registration" })}
					onCancel={() => move.mutate({ step: "cancel" })}
					onGone={gone}
					busy={move.isPending}
				/>
			)}
			{view.name === "select" && (
				<Step direction={direction} title={t("select.title")} help={t("select.help")}>
					<Rows>
						{view.accounts.map(({ sub, email }) => (
							<Row key={sub} disabled={move.isPending} onClick={() => move.mutate({ step: "account", body: { sub } })}>
								{email}
							</Row>
						))}
					</Rows>
					<Actions>
						<Button variant="soft" disabled={move.isPending} onClick={() => move.mutate({ step: "account", body: { other: true } })}>
							{t("select.other")}
						</Button>
					</Actions>
				</Step>
			)}
			{view.name === "second-factor" && <SecondFactor id={id} direction={direction} path="second-factor" onDone={leave} onExpired={restart} onGone={gone} />}
			{view.name === "enroll" && <Enroll id={id} direction={direction} onDone={(codes, location) => (codes.length ? show({ name: "backup", codes, location }) : leave({ location }))} onExpired={restart} onGone={gone} />}
			{view.name === "backup" && <BackupCodes codes={view.codes} direction={direction} onDone={() => leave({ location: view.location })} />}
			{view.name === "recover" && (
				<Recover
					id={id}
					direction={direction}
					hint={view.hint}
					onProgress={setProgress}
					onBack={() => show({ name: "login", hint: view.hint }, -1)}
					onExpired={restart}
					onGone={gone}
					onDone={(body) =>
						body.action === "password_changed"
							? show({ name: "password-changed" })
							: body.action === "login"
								? show({ name: "login", hint: view.hint, notice: t("login.passwordChanged") })
								: leave(body)
					}
				/>
			)}
			{view.name === "register" && (
				<Register busy={move.isPending} direction={direction} onProgress={setProgress} onLogin={() => back(() => window.location.assign("/account"))} onVerified={() => back(() => show({ name: "account-created" }))} />
			)}
			{view.name === "leaving" && <Step direction={1} title={t("done.leaving.title")} help={<p role="status">{t("done.leaving.help")}</p>} />}
			{view.name === "password-changed" && <Step direction={1} title={t("done.passwordChanged.title")} help={<p role="status">{t("done.passwordChanged.help")}</p>} />}
			{view.name === "account-created" && (
				<Step direction={1} title={t("done.accountCreated.title")} help={<p role="status">{t("done.accountCreated.help")}</p>}>
					<Actions>
						<a href="/account" className={buttonClass("soft")}>
							{t("common:actions.goToAccount")}
						</a>
					</Actions>
				</Step>
			)}
		</Stage>
	);
}
