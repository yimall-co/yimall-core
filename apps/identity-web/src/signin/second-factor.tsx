import { useQuery } from "@tanstack/react-query";
import { type FormEvent, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import * as z from "zod/mini";
import { i18n } from "../i18n";
import { timeOf } from "../i18n/format";
import { useStepForm } from "../lib/form";
import { code as codeRule, digitsOf, filled } from "../lib/rules";
import { useSend } from "../lib/send";
import { Button } from "../ui/button";
import { CodeField } from "../ui/code-field";
import { Field } from "../ui/field";
import { codeOf, failureOf, Problem, useCooldown } from "../ui/problem";
import { Actions, Links, Step } from "../ui/stage";
import { SessionLimit, type StepProps } from "./common";
import { type Factor, readFactors, readSessions, send, sendTo } from "./engine";

const digits = z.object({ code: codeRule });
const backup = z.object({ backup: filled(() => i18n.t("signin:secondFactor.backupCodeMissing")) });

/** That a code was sent, and until when it is good if the engine says so. */
export const codeSent = (epochSecs: unknown) => (typeof epochSecs === "number" ? i18n.t("signin:secondFactor.codeSentUntil", { time: timeOf(epochSecs) }) : i18n.t("signin:secondFactor.codeSent"));

type Props = StepProps & {
	/** `second-factor`, or the one of a recovery. */
	path: string;
	onDone: (body: Record<string, unknown>) => void;
	/** The attempt expired: it starts again. */
	onExpired: () => void;
	/** The request itself is over. */
	onGone: () => void;
};

export function SecondFactor({ id, direction, path, onDone, onExpired, onGone }: Props) {
	const { t } = useTranslation(["signin", "common"]);
	const factors = useQuery({ queryKey: ["factors", id, path], queryFn: () => readFactors(id, path), gcTime: 0 });
	const [chosen, setChosen] = useState<Factor>();
	const { bind, bindDigits, check, errorOf, fail, getValues, setValue } = useStepForm<{ code: string; backup: string }>({ code: "", backup: "" });
	const factor = chosen ?? factors.data?.[0];
	/** Two fields, as they are typed in different ways. */
	const typed = factor === "backup_code" ? "backup" : "code";

	/** Until when the last code sent is good. Asking for another does not forget it. */
	const [sent, setSent] = useState<{ until: unknown }>();
	/** Leaves this step if nothing here can go on. */
	const over = (error: unknown): boolean => {
		const code = codeOf(error) ?? "";
		if (code === "gone") onGone();
		else if (code === "login_expired" || code === "recovery_expired") onExpired();
		else return false;
		return true;
	};
	const verify = useSend({
		mutationFn: () => sendTo(id, path, { factor, code: factor === "backup_code" ? getValues("backup").trim() : digitsOf(getValues("code")) }),
		onSuccess: onDone,
		onError: (error) => {
			if (over(error) || codeOf(error) !== "invalid_code") return;
			setValue(typed, "");
			fail([[typed, t("common:validation.invalidCode")]]);
		},
	});
	const mail = useSend({ mutationFn: () => sendTo(id, `${path}/email-code`), onSuccess: (body) => setSent({ until: body.expires_at }), onError: (error) => void over(error) });
	const room = useSend({
		mutationFn: (sid: string) => send("/authn/logout/confirm", { sid }),
		onSuccess: () => {
			verify.reset();
			setValue(typed, "");
		},
	});
	const left = useCooldown(verify.error);
	const wait = useCooldown(mail.error);
	const block = useCooldown(factors.error);
	const unreadable = factors.data ? null : factors.error;
	useEffect(() => {
		if (unreadable) over(unreadable);
		// Only when the answer changes.
	}, [unreadable]);

	if (unreadable) {
		return (
			<Step direction={direction} title={t("secondFactor.unavailable")}>
				<Problem error={unreadable} left={block} known={["gone", "login_expired", "recovery_expired"]} />
				{codeOf(unreadable) !== "account_disabled" && (
					<Actions>
						<Button disabled={factors.isFetching || block > 0} onClick={() => void factors.refetch()}>
							{t("common:actions.retry")}
						</Button>
					</Actions>
				)}
			</Step>
		);
	}
	if (!factor) return <p role="status" className="sr-only">{t("common:loading")}</p>;

	const failure = verify.error ? failureOf(verify.error) : null;
	if (failure?.kind === "refused" && failure.code === "session_limit_reached") {
		return (
			<SessionLimit sessions={readSessions(failure.body.sessions)} pending={room.isPending} onPick={room.mutate} onBack={verify.reset}>
				<Problem error={room.error} />
			</SessionLimit>
		);
	}

	const submit = (event: FormEvent) => {
		event.preventDefault();
		if (!verify.isPending && !left && check(factor === "backup_code" ? backup : digits)) verify.mutate();
	};
	const choose = (next: Factor) => {
		setChosen(next);
		setValue("code", "");
		setValue("backup", "");
		// A block lasts whatever the factor.
		if (!left) verify.reset();
		if (next === "email" && !sent) mail.mutate();
	};
	const unsent = factor === "email" && !sent;
	return (
		<form className="flex flex-1 flex-col" noValidate onSubmit={submit}>
			<Step key={`${factor}${unsent}`} direction={chosen || sent ? 1 : direction} title={t(`secondFactor.${factor}.title`)} help={factor === "email" && sent ? codeSent(sent.until) : t(`secondFactor.${factor}.help`)}>
				<Problem error={verify.error} left={left} known={["invalid_code"]} />
				<Problem error={mail.error} left={wait} />
				{unsent ? (
					<Actions>
						<Button disabled={mail.isPending || wait > 0} onClick={() => mail.mutate()}>
							{t("common:actions.sendCode")}
						</Button>
					</Actions>
				) : (
					<>
						<div className="mt-6">
							{factor === "backup_code" ? (
								<Field label={t("secondFactor.backupCode")} autoComplete="off" autoCapitalize="none" spellCheck={false} {...bind("backup")} error={errorOf("backup")} />
							) : (
								<CodeField {...bindDigits("code")} error={errorOf("code")} />
							)}
						</div>
						<Actions>
							<Button type="submit" disabled={verify.isPending || left > 0}>
								{t("common:actions.confirm")}
							</Button>
						</Actions>
					</>
				)}
				<Links>
					{factor === "email" && sent && (
						<Button variant="quiet" disabled={mail.isPending || wait > 0} onClick={() => mail.mutate()}>
							{t("common:actions.sendAnotherCode")}
						</Button>
					)}
					{factors.data
						?.filter((other) => other !== factor)
						.map((other) => (
							<Button key={other} variant="quiet" onClick={() => choose(other)}>
								{t(`secondFactor.${other}.link`)}
							</Button>
						))}
				</Links>
			</Step>
		</form>
	);
}
