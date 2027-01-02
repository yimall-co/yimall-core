import { useMutation, useQuery } from "@tanstack/react-query";
import { type FormEvent, type ReactNode, useState } from "react";
import { useWatch } from "react-hook-form";
import * as z from "zod/mini";
import { request } from "../lib/api";
import { useStepForm } from "../lib/form";
import { ADULT_AGE, code as codeRule, daysIn, digitsOf, email as emailRule, fieldMessage, filled, isAdult, isoDate, longDate, MONTHS, newPassword, passwordMessage } from "../lib/rules";
import { Button } from "../ui/button";
import { Alert, Check, Choice, CodeField, Field, PasswordField } from "../ui/field";
import { codeOf, failureOf, Problem, useCooldown } from "../ui/problem";
import { Actions, type Direction, Links, Progress, Step } from "../ui/stage";
import { PasswordRules } from "./common";

type Values = { email: string; given: string; family: string; day: string; month: string; year: string; password: string; alias: string; phone: string; terms: boolean; code: string };
const EMPTY: Values = { email: "", given: "", family: "", day: "", month: "", year: "", password: "", alias: "", phone: "", terms: false, code: "" };
const TOTAL = 5;
const BIRTH = ["day", "month", "year"] as const;
const PICK = "Elige el día, el mes y el año.";

const SCHEMAS = [
	z.object({ email: emailRule }),
	z.object({ given: filled("Escribe tu nombre."), family: filled("Escribe tus apellidos.") }),
	z.object({ day: filled(PICK), month: filled(PICK), year: filled(PICK) }).check(z.refine(({ day, month, year }) => isAdult(day, month, year), { error: `Debes tener ${ADULT_AGE} años cumplidos.`, path: ["year"] })),
	z.object({ password: newPassword }),
	z.object({ terms: z.boolean().check(z.refine((v) => v, "Acéptalos para crear la cuenta.")) }),
	z.object({ code: codeRule }),
];
/** Each field of the engine: its step here, and its name in the form (FR-071). */
export const PLACE: Record<string, [step: number, name: keyof Values]> = {
	email: [1, "email"],
	given_name: [2, "given"],
	family_name: [2, "family"],
	birth_date: [3, "year"],
	password: [4, "password"],
	alias: [5, "alias"],
	phone: [5, "phone"],
	accept_terms: [5, "terms"],
};

const numbers = (from: number, to: number) => Array.from({ length: Math.abs(to - from) + 1 }, (_, i) => String(from + Math.sign(to - from) * i)).map((n) => ({ value: n, text: n }));
const months = MONTHS.map((text, i) => ({ value: String(i + 1), text }));

type Legal = { terms?: { url?: unknown }; data_policy?: { url?: unknown } };
const legalLink = (url: unknown, text: string): ReactNode =>
	typeof url === "string" && url.startsWith("https://") ? (
		<a href={url} target="_blank" rel="noopener noreferrer" className="underline">
			{text}
		</a>
	) : (
		text
	);

type Props = { direction: Direction; onLogin: () => void; onVerified: () => void; onProgress: (progress: number) => void; /** Going back to the sign-in. */ busy: boolean };

/** Five steps, one subject each (FR-068); then the code of the e-mail. Everything is sent at the end. */
export function Register({ direction, onLogin, onVerified, onProgress, busy }: Props) {
	const form = useStepForm<Values>(EMPTY);
	const { bind, check, errorOf, fail, getValues, setValue, control } = form;
	const [step, setStep] = useState(1);
	const [move, setMove] = useState<Direction>(direction);
	const [extra, setExtra] = useState(false);
	const [month, year] = useWatch({ control, name: ["month", "year"] });
	const legal = useQuery({ queryKey: ["terms"], queryFn: () => request("GET", "/accounts/terms") as Promise<Legal> });

	const go = (next: number, towards: Direction) => {
		setStep(next);
		setMove(towards);
		onProgress((next - 1) / TOTAL);
	};
	const create = useMutation({
		mutationFn: () => {
			const v = getValues();
			return request("POST", "/accounts/register", {
				body: {
					email: v.email.trim(),
					given_name: v.given,
					family_name: v.family,
					birth_date: isoDate(v.day, v.month, v.year),
					password: v.password,
					alias: v.alias.trim() || null,
					phone: v.phone.trim() || null,
					accept_terms: v.terms,
				},
			});
		},
		onSuccess: () => go(TOTAL + 1, 1),
		onError: (error) => {
			const failure = failureOf(error);
			if (failure.kind !== "invalid") return;
			const placed = failure.issues.flatMap(({ field, rule }) => (PLACE[field] ? [{ place: PLACE[field], field, rule }] : []));
			const first = Math.min(...placed.map(({ place }) => place[0]));
			if (!Number.isFinite(first)) return;
			if (first === TOTAL) setExtra(true);
			else go(first, -1);
			const rules = placed.filter(({ field }) => field === "password").map(({ rule }) => rule);
			// The fields of that step exist once it is shown.
			setTimeout(() => fail(placed.map(({ place: [, name], field, rule }) => [name, field === "password" ? passwordMessage(rules) : fieldMessage(rule)])));
		},
	});
	const verify = useMutation({
		mutationFn: () => request("POST", "/accounts/verify-email", { body: { code: digitsOf(getValues("code")) } }),
		onSuccess: onVerified,
		onError: (error) => {
			if (codeOf(error) !== "invalid_code") return;
			setValue("code", "");
			fail([["code", "El código no es válido o venció. Revísalo o pide otro."]]);
		},
	});
	const again = useMutation({ mutationFn: () => request("POST", "/accounts/resend-code") });
	const left = useCooldown(create.error);

	const submit = (event: FormEvent) => {
		event.preventDefault();
		if (create.isPending || verify.isPending || busy || (step === TOTAL && (left || !legal.data))) return;
		// The code works once: what is left is only to go back to the sign-in.
		if (verify.isSuccess) return onVerified();
		const schema = SCHEMAS[step - 1];
		if (!schema || !check(schema)) return;
		if (step < TOTAL) go(step + 1, 1);
		else if (step === TOTAL) create.mutate();
		else verify.mutate();
	};
	const first = getValues("given").trim().split(/\s+/)[0] ?? "";
	const titles = ["¿Cuál es tu correo?", "¿Cómo te llamas?", `${first}, ¿cuándo naciste?`, "Crea tu contraseña", `Revisa y termina, ${first}`, "Verifica tu correo"];
	const helps = ["Con él entrarás a tu cuenta.", undefined, `Debes tener ${ADULT_AGE} años cumplidos.`, undefined, undefined, verify.isSuccess ? "Tu correo está verificado." : `Enviamos un código a ${getValues("email").trim()}. Vale 10 minutos.`];
	const birthError = BIRTH.map((name) => errorOf(name)).find(Boolean);
	/** A shorter month keeps the last day that exists. */
	const adjust = () => {
		const last = daysIn(getValues("month"), getValues("year"));
		if (Number(getValues("day")) > last) setValue("day", String(last));
	};
	const bindDate = (name: (typeof BIRTH)[number]) => {
		const { onChange, ...rest } = bind(name, [...BIRTH]);
		return { ...rest, onChange: async (event: unknown) => { await onChange(event as never); adjust(); }, invalid: Boolean(errorOf(name)) };
	};
	const row = (label: string, value: string, target: number) => (
		<div key={label} className="grid grid-cols-[1fr_auto] items-center border-t border-outline-subtle py-2">
			<dt className="text-[13px] text-secondary">{label}</dt>
			<dd className="font-semibold wrap-anywhere">{value}</dd>
			<dd className="col-start-2 row-span-2 row-start-1">
				<Button variant="quiet" aria-label={`Editar: ${label}`} onClick={() => go(target, -1)}>
					Editar
				</Button>
			</dd>
		</div>
	);

	return (
		<form className="flex flex-1 flex-col" noValidate onSubmit={submit}>
			<Step key={step} direction={move} title={titles[step - 1] ?? ""} help={helps[step - 1]} before={step <= TOTAL && <Progress step={step} total={TOTAL} />}>
				{step === TOTAL && <Problem error={create.error} left={left} known={["invalid"]} />}
				{step > TOTAL && <Problem error={verify.error ?? again.error} known={["invalid_code"]} />}
				<div className="mt-6 grid gap-4">
					{step === 1 && <Field label="Correo" type="email" inputMode="email" autoComplete="username" autoCapitalize="none" spellCheck={false} enterKeyHint="next" {...bind("email")} error={errorOf("email")} />}
					{step === 2 && (
						<>
							<Field label="Nombre" autoComplete="given-name" enterKeyHint="next" {...bind("given")} error={errorOf("given")} />
							<Field label="Apellidos" autoComplete="family-name" enterKeyHint="next" {...bind("family")} error={errorOf("family")} />
						</>
					)}
					{step === 3 && (
						<fieldset className="min-w-0" aria-describedby="birth-error">
							<legend className="sr-only">Fecha de nacimiento</legend>
							<div className="grid grid-cols-[minmax(0,5fr)_minmax(0,11fr)_minmax(0,7fr)] gap-2 sm:grid-cols-[minmax(0,3fr)_minmax(0,5fr)_minmax(0,4fr)] sm:gap-3">
								<Choice label="Día" autoComplete="bday-day" options={numbers(1, daysIn(month, year))} {...bindDate("day")} />
								<Choice label="Mes" autoComplete="bday-month" options={months} {...bindDate("month")} />
								<Choice label="Año" autoComplete="bday-year" options={numbers(new Date().getFullYear() - ADULT_AGE, 1900)} {...bindDate("year")} />
							</div>
							<Alert id="birth-error" className="mt-2 empty:hidden">
								{birthError}
							</Alert>
						</fieldset>
					)}
					{step === 4 && (
						<div>
							<input type="email" autoComplete="username" value={getValues("email")} readOnly tabIndex={-1} aria-hidden="true" className="sr-only" />
							<PasswordField label="Contraseña" autoComplete="new-password" {...bind("password")} error={errorOf("password")} />
							<PasswordRules control={control} name="password" />
						</div>
					)}
					{step === TOTAL && (
						<>
							<dl>
								{row("Correo", getValues("email").trim(), 1)}
								{row("Nombre", `${getValues("given")} ${getValues("family")}`, 2)}
								{row("Fecha de nacimiento", longDate(isoDate(getValues("day"), getValues("month"), getValues("year"))), 3)}
							</dl>
							{extra ? (
								<>
									<Field label="Alias (opcional)" autoComplete="nickname" autoCapitalize="none" {...bind("alias")} error={errorOf("alias")} />
									<Field label="Teléfono con indicativo, como +573001234567 (opcional)" type="tel" autoComplete="tel" inputMode="tel" {...bind("phone")} error={errorOf("phone")} />
								</>
							) : (
								<Button variant="quiet" className="-ml-2.5 justify-self-start" onClick={() => setExtra(true)}>
									Agregar alias o teléfono (opcional)
								</Button>
							)}
							{/* Nobody accepts what could not be read. */}
							{legal.error && !legal.data && (
								<div>
									<Problem error={legal.error} className="" />
									<Button variant="quiet" className="-ml-2.5" disabled={legal.isFetching} onClick={() => void legal.refetch()}>
										Cargar los términos
									</Button>
								</div>
							)}
							<Check {...bind("terms")} error={errorOf("terms")}>
								Acepto los {legalLink(legal.data?.terms?.url, "términos")} y la {legalLink(legal.data?.data_policy?.url, "política de datos")}
							</Check>
						</>
					)}
					{step > TOTAL && !verify.isSuccess && <CodeField {...bind("code")} error={errorOf("code")} />}
				</div>
				<Actions>
					{step > 1 && step <= TOTAL && (
						<Button variant="soft" data-narrow="" onClick={() => go(step - 1, -1)}>
							Atrás
						</Button>
					)}
					<Button type="submit" variant={step === TOTAL ? "accent" : "solid"} disabled={create.isPending || verify.isPending || busy || (step === TOTAL && (left > 0 || !legal.data))}>
						{step < TOTAL ? "Siguiente" : step === TOTAL ? "Crear cuenta" : verify.isSuccess ? "Continuar" : "Confirmar"}
					</Button>
				</Actions>
				{step === 1 && (
					<Links>
						<Button variant="quiet" disabled={busy} onClick={onLogin}>
							Ya tengo cuenta
						</Button>
					</Links>
				)}
				{step > TOTAL && !verify.isSuccess && (
					<Links>
						<Button variant="quiet" disabled={again.isPending} onClick={() => again.mutate()}>
							Enviar otro código
						</Button>
						<span role="status" className="self-center text-sm font-semibold text-success">
							{again.isSuccess && "Si hace falta, recibirás otro código"}
						</span>
					</Links>
				)}
			</Step>
		</form>
	);
}

