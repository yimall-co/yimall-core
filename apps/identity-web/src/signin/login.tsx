import { type FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import * as z from "zod/mini";
import { i18n } from "../i18n";
import { useStepForm } from "../lib/form";
import { email as emailRule, filled } from "../lib/rules";
import { useSend } from "../lib/send";
import type { Step as Next } from "../lib/steps";
import { Button } from "../ui/button";
import { Check, Field, PasswordField } from "../ui/field";
import { codeOf, failureOf, Problem, useCooldown } from "../ui/problem";
import { Actions, type Direction, Links, Step } from "../ui/stage";
import { Chip, SessionLimit, type StepProps } from "./common";
import { act, readSessions } from "./engine";

const emailStep = z.object({ email: emailRule });
const passwordStep = z.object({ password: filled(() => i18n.t("validation.password")) });

type Props = StepProps & {
	hint: string;
	notice?: string;
	onNext: (next: Next) => void;
	onPassword: (shown: boolean) => void;
	onRecover: (email: string) => void;
	onRegister: () => void;
	onCancel: () => void;
	/** The request is over: nothing here can go on. */
	onGone: () => void;
	/** Another action of the flow is on its way. */
	busy: boolean;
};

/**
 * E-mail, then password (FR-011). Both live in one form from the start, so a
 * password manager fills them together; then the second step is not shown
 * (FR-066). The first step asks nothing to the engine (FR-067).
 */
export function Login({ id, direction, hint, notice, onNext, onPassword, onRecover, onRegister, onCancel, onGone, busy }: Props) {
	const { t } = useTranslation(["signin", "common"]);
	const { bind, check, errorOf, fail, getValues, setValue } = useStepForm<{ email: string; password: string; remember: boolean }>({ email: hint, password: "", remember: false });
	const [asking, setAsking] = useState<"email" | "password">("email");
	const [move, setMove] = useState<Direction>(direction);
	const login = useSend({
		mutationFn: (close?: string) => {
			const { email, password, remember } = getValues();
			return act(id, "login", { identifier: email.trim(), password, remember, ...(close ? { close_session: close } : {}) });
		},
		onSuccess: onNext,
		onError: (error) => {
			const code = codeOf(error);
			if (code === "gone") return onGone();
			if (code !== "invalid_credentials" && code !== "account_disabled") return;
			// FR-013: the e-mail stays and the password goes.
			if (asking === "email") show("password", 1);
			setValue("password", "");
			if (code === "invalid_credentials") fail([["password", t("login.invalidCredentials")]]);
		},
	});
	const left = useCooldown(login.error);

	const show = (step: "email" | "password", towards: Direction) => {
		// A password is never sent with an e-mail it was not typed for.
		if (step === "email") setValue("password", "");
		setAsking(step);
		setMove(towards);
		onPassword(step === "password");
	};
	const submit = (event: FormEvent) => {
		event.preventDefault();
		if (login.isPending || busy || left) return;
		if (!check(emailStep)) return;
		if (asking === "email" && !getValues("password")) return show("password", 1);
		if (check(passwordStep)) login.mutate(undefined);
	};

	const failure = login.error ? failureOf(login.error) : null;
	if (failure?.kind === "refused" && failure.code === "session_limit_reached") {
		return <SessionLimit sessions={readSessions(failure.body.sessions)} pending={login.isPending} onPick={login.mutate} onBack={login.reset} />;
	}
	const onEmail = asking === "email";
	return (
		<form className="flex flex-1 flex-col" noValidate onSubmit={submit}>
			<Step
				key={asking}
				direction={move}
				title={t(onEmail ? "login.title" : "login.passwordTitle")}
				help={onEmail ? t("login.help") : undefined}
				before={onEmail ? undefined : <Chip text={getValues("email")} onChange={() => show("email", -1)} />}
			>
				{notice && onEmail && (
					<p role="status" className="mt-6 rounded-md bg-neutral px-4 py-3 text-sm font-semibold">
						{notice}
					</p>
				)}
				<Problem error={login.error} left={left} known={["invalid_credentials", "session_limit_reached"]} />
				<div className="mt-6 grid gap-4">
					<div className={onEmail ? undefined : "sr-only"} inert={!onEmail}>
						<Field label={t("common:fields.email")} type="email" inputMode="email" autoComplete="username" autoCapitalize="none" spellCheck={false} enterKeyHint="next" {...bind("email")} error={errorOf("email")} />
					</div>
					<div className={onEmail ? "sr-only" : undefined} aria-hidden={onEmail || undefined}>
						<PasswordField label={t("common:fields.password")} autoComplete="current-password" tabIndex={onEmail ? -1 : undefined} enterKeyHint="go" {...bind("password")} error={errorOf("password")} />
					</div>
					{!onEmail && (
						<div className="-my-2 flex flex-wrap items-center justify-between gap-x-4">
							<Check {...bind("remember")}>{t("login.remember")}</Check>
							<Button variant="quiet" className="-mr-2.5" onClick={() => onRecover(getValues("email"))}>
								{t("login.forgot")}
							</Button>
						</div>
					)}
				</div>
				<Actions>
					{!onEmail && (
						<Button variant="soft" data-narrow="" onClick={() => show("email", -1)}>
							{t("common:actions.back")}
						</Button>
					)}
					<Button type="submit" disabled={login.isPending || busy || left > 0}>
						{t(onEmail ? "common:actions.continue" : "login.submit")}
					</Button>
				</Actions>
				{onEmail && (
					<Links>
						<Button variant="quiet" disabled={busy} onClick={onRegister}>
							{t("common:actions.createAccount")}
						</Button>
						<Button variant="quiet" disabled={busy} onClick={onCancel}>
							{t("common:actions.cancel")}
						</Button>
					</Links>
				)}
			</Step>
		</form>
	);
}
