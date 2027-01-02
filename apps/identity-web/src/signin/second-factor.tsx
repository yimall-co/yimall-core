import { useMutation, useQuery } from "@tanstack/react-query";
import { type FormEvent, useEffect, useState } from "react";
import * as z from "zod/mini";
import { useStepForm } from "../lib/form";
import { code as codeRule, digitsOf, filled } from "../lib/rules";
import { Button } from "../ui/button";
import { CodeField, Field } from "../ui/field";
import { codeOf, failureOf, Problem, useCooldown } from "../ui/problem";
import { Actions, Links, Step } from "../ui/stage";
import { SessionLimit, type StepProps } from "./common";
import { type Factor, readFactors, readSessions, send, sendTo } from "./engine";

const digits = z.object({ code: codeRule });
const backup = z.object({ code: filled("Escribe uno de tus códigos de respaldo.") });

const TEXTS: Record<Factor, { title: string; help: string; link: string }> = {
	totp: { title: "Confirma que eres tú", help: "Abre tu app de códigos y escribe el que aparece.", link: "Usar mi app de códigos" },
	email: { title: "Revisa tu correo", help: "Te enviaremos un código para confirmar que eres tú.", link: "Recibir un código por correo" },
	backup_code: { title: "Usa un código de respaldo", help: "Cada código sirve una sola vez.", link: "Usar un código de respaldo" },
};
const time = new Intl.DateTimeFormat("es-CO", { hour: "numeric", minute: "2-digit" });
export const validUntil = (epochSecs: unknown) => (typeof epochSecs === "number" ? ` Vale hasta las ${time.format(epochSecs * 1000)}.` : "");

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
	const factors = useQuery({ queryKey: ["factors", id, path], queryFn: () => readFactors(id, path), gcTime: 0 });
	const [chosen, setChosen] = useState<Factor>();
	const { bind, check, errorOf, fail, getValues, setValue } = useStepForm<{ code: string }>({ code: "" });
	const factor = chosen ?? factors.data?.[0];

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
	const verify = useMutation({
		mutationFn: () => sendTo(id, path, { factor, code: factor === "backup_code" ? getValues("code").trim() : digitsOf(getValues("code")) }),
		onSuccess: onDone,
		onError: (error) => {
			if (over(error) || codeOf(error) !== "invalid_code") return;
			setValue("code", "");
			fail([["code", "El código no es válido o venció. Revísalo o pide otro."]]);
		},
	});
	const mail = useMutation({ mutationFn: () => sendTo(id, `${path}/email-code`), onSuccess: (body) => setSent({ until: body.expires_at }), onError: (error) => void over(error) });
	const room = useMutation({
		mutationFn: (sid: string) => send("/authn/logout/confirm", { sid }),
		onSuccess: () => {
			verify.reset();
			setValue("code", "");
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
			<Step direction={direction} title="No pudimos continuar">
				<Problem error={unreadable} left={block} known={["gone", "login_expired", "recovery_expired"]} />
				{codeOf(unreadable) !== "account_disabled" && (
					<Actions>
						<Button disabled={factors.isFetching || block > 0} onClick={() => void factors.refetch()}>
							Reintentar
						</Button>
					</Actions>
				)}
			</Step>
		);
	}
	if (!factor) return <p role="status" className="sr-only">Cargando</p>;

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
		// A block lasts whatever the factor.
		if (!left) verify.reset();
		if (next === "email" && !sent) mail.mutate();
	};
	const unsent = factor === "email" && !sent;
	const { title, help } = TEXTS[factor];
	return (
		<form className="flex flex-1 flex-col" noValidate onSubmit={submit}>
			<Step key={`${factor}${unsent}`} direction={chosen || sent ? 1 : direction} title={title} help={factor === "email" && sent ? `Enviamos un código a tu correo.${validUntil(sent.until)}` : help}>
				<Problem error={verify.error} left={left} known={["invalid_code"]} />
				<Problem error={mail.error} left={wait} />
				{unsent ? (
					<Actions>
						<Button disabled={mail.isPending || wait > 0} onClick={() => mail.mutate()}>
							Enviar código
						</Button>
					</Actions>
				) : (
					<>
						<div className="mt-6">
							{factor === "backup_code" ? (
								<Field label="Código de respaldo" autoComplete="off" autoCapitalize="none" spellCheck={false} {...bind("code")} error={errorOf("code")} />
							) : (
								<CodeField {...bind("code")} error={errorOf("code")} />
							)}
						</div>
						<Actions>
							<Button type="submit" disabled={verify.isPending || left > 0}>
								Confirmar
							</Button>
						</Actions>
					</>
				)}
				<Links>
					{factor === "email" && sent && (
						<Button variant="quiet" disabled={mail.isPending || wait > 0} onClick={() => mail.mutate()}>
							Enviar otro código
						</Button>
					)}
					{factors.data
						?.filter((other) => other !== factor)
						.map((other) => (
							<Button key={other} variant="quiet" onClick={() => choose(other)}>
								{TEXTS[other].link}
							</Button>
						))}
				</Links>
			</Step>
		</form>
	);
}
