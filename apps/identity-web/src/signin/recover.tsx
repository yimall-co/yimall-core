import { type FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import * as z from "zod/mini";
import { useStepForm } from "../lib/form";
import { code as codeRule, digitsOf, email as emailRule, newPassword, passwordMessage } from "../lib/rules";
import { useSend } from "../lib/send";
import { Button } from "../ui/button";
import { CodeField } from "../ui/code-field";
import { Field, PasswordField } from "../ui/field";
import { failureOf, Problem, useCooldown } from "../ui/problem";
import { Actions, type Direction, Links, Step } from "../ui/stage";
import { PasswordRules, SessionLimit, type StepProps } from "./common";
import { readSessions, sendTo } from "./engine";
import { SecondFactor } from "./second-factor";

const SCHEMAS = { email: z.object({ email: emailRule }), code: z.object({ code: codeRule }), password: z.object({ password: newPassword }) };
type At = keyof typeof SCHEMAS | "factor";

type Props = StepProps & { hint: string; onBack: () => void; onExpired: () => void; onGone: () => void; onDone: (body: Record<string, unknown>) => void; onProgress: (progress: number) => void };
const PROGRESS: Record<At, number> = { email: 0.25, code: 0.5, factor: 0.65, password: 0.8 };

/** E-mail, code, second factor if there is one, and the new password (FR-026). */
export function Recover({ id, direction, hint, onBack, onExpired, onGone, onDone, onProgress }: Props) {
	const { t } = useTranslation(["signin", "common"]);
	const form = useStepForm<{ email: string; code: string; password: string }>({ email: hint, code: "", password: "" });
	const { bind, bindDigits, check, errorOf, fail, getValues, setValue } = form;
	const [at, setAt] = useState<At>("email");
	const [move, setMove] = useState<Direction>(direction);
	const go = (next: At, towards: Direction = 1) => {
		setAt(next);
		setMove(towards);
		onProgress(PROGRESS[next]);
	};
	const refused = (error: unknown) => {
		const failure = failureOf(error);
		if (failure.kind === "gone") return onGone();
		if (failure.kind !== "refused") return;
		if (failure.code === "recovery_expired") return onExpired();
		if (failure.code === "invalid_code") {
			setValue("code", "");
			fail([["code", t("common:validation.invalidCode")]]);
		}
		if (failure.code === "password_leaked") fail([["password", passwordMessage(["leaked"])]]);
		if (failure.code === "password_policy") fail([["password", passwordMessage(Array.isArray(failure.body.rules) ? failure.body.rules.map(String) : [])]]);
	};
	const ask = useSend({ mutationFn: () => sendTo(id, "recovery", { identifier: getValues("email").trim() }), onSuccess: () => go("code"), onError: refused });
	const verify = useSend({
		mutationFn: () => sendTo(id, "recovery/code", { identifier: getValues("email").trim(), code: digitsOf(getValues("code")) }),
		onSuccess: (body) => go(body.action === "second_factor" ? "factor" : "password"),
		onError: refused,
	});
	const save = useSend({ mutationFn: (close?: string) => sendTo(id, "recovery/password", { password: getValues("password"), ...(close ? { close_session: close } : {}) }), onSuccess: onDone, onError: refused });
	const current = { email: ask, code: verify, password: save, factor: ask }[at];
	const left = useCooldown(current.error);
	const wait = useCooldown(ask.error);

	if (at === "factor") return <SecondFactor id={id} direction={1} path="recovery/second-factor" onExpired={onExpired} onGone={onGone} onDone={() => go("password")} />;

	const limit = save.error ? failureOf(save.error) : null;
	if (limit?.kind === "refused" && limit.code === "session_limit_reached") {
		return <SessionLimit sessions={readSessions(limit.body.sessions)} pending={save.isPending} onPick={save.mutate} onBack={save.reset} />;
	}
	const submit = (event: FormEvent) => {
		event.preventDefault();
		if (current.isPending || left || !check(SCHEMAS[at])) return;
		if (at === "email") ask.mutate();
		else if (at === "code") verify.mutate();
		else save.mutate(undefined);
	};
	// FR-027: the help of the code is the same whether the account exists or not.
	const help = at === "code" ? t("recover.code.help", { email: getValues("email").trim() }) : t(`recover.${at}.help`);
	const next = { email: "common:actions.sendCode", code: "common:actions.confirm", password: "recover.password.submit" } as const;
	return (
		<form className="flex flex-1 flex-col" noValidate onSubmit={submit}>
			<Step key={at} direction={move} title={t(`recover.${at}.title`)} help={help}>
				<Problem error={current.error} left={left} known={["invalid_code", "password_leaked", "password_policy"]} />
				{at === "code" && <Problem error={ask.error} left={wait} />}
				<div className="mt-6">
					{at === "email" && <Field label={t("common:fields.email")} type="email" inputMode="email" autoComplete="username" autoCapitalize="none" spellCheck={false} {...bind("email")} error={errorOf("email")} />}
					{at === "code" && <CodeField {...bindDigits("code")} error={errorOf("code")} />}
					{at === "password" && (
						<>
							<input type="email" autoComplete="username" value={getValues("email")} readOnly tabIndex={-1} aria-hidden="true" className="sr-only" />
							<PasswordField label={t("common:fields.newPassword")} autoComplete="new-password" {...bind("password")} error={errorOf("password")} />
							<PasswordRules control={form.control} name="password" />
						</>
					)}
				</div>
				<Actions>
					{at !== "password" && (
						<Button variant="soft" data-narrow="" onClick={() => (at === "email" ? onBack() : go("email", -1))}>
							{t("common:actions.back")}
						</Button>
					)}
					<Button type="submit" disabled={current.isPending || left > 0}>
						{t(next[at])}
					</Button>
				</Actions>
				{at === "code" && (
					<Links>
						<Button variant="quiet" disabled={ask.isPending || wait > 0} onClick={() => ask.mutate()}>
							{t("common:actions.sendAnotherCode")}
						</Button>
					</Links>
				)}
			</Step>
		</form>
	);
}
