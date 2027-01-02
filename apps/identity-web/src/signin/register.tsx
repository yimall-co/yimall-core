import { useQuery } from "@tanstack/react-query";
import { type FormEvent, type ReactNode, useState } from "react";
import { useWatch } from "react-hook-form";
import { Trans, useTranslation } from "react-i18next";
import * as z from "zod/mini";
import { i18n } from "../i18n";
import { longDate, monthNames } from "../i18n/format";
import { request } from "../lib/api";
import { useStepForm } from "../lib/form";
import { ADULT_AGE, code as codeRule, daysIn, digitsOf, email as emailRule, fieldMessage, filled, isAdult, isoDate, newPassword, passwordMessage } from "../lib/rules";
import { useSend } from "../lib/send";
import { Button } from "../ui/button";
import { CodeField } from "../ui/code-field";
import { Alert, Check, Choice, Field, PasswordField } from "../ui/field";
import { codeOf, failureOf, Problem, useCooldown } from "../ui/problem";
import { Actions, type Direction, Links, Progress, Step } from "../ui/stage";
import { PasswordRules } from "./common";

type Values = { email: string; given: string; family: string; day: string; month: string; year: string; password: string; alias: string; phone: string; terms: boolean; code: string };
const EMPTY: Values = { email: "", given: "", family: "", day: "", month: "", year: "", password: "", alias: "", phone: "", terms: false, code: "" };
const TOTAL = 5;
const BIRTH = ["day", "month", "year"] as const;
const PICK = () => i18n.t("signin:register.birth.missing");

const SCHEMAS = [
	z.object({ email: emailRule }),
	z.object({ given: filled(() => i18n.t("validation.givenName")), family: filled(() => i18n.t("validation.familyName")) }),
	z.object({ day: filled(PICK), month: filled(PICK), year: filled(PICK) }).check(z.refine(({ day, month, year }) => isAdult(day, month, year), { error: () => fieldMessage("underage"), path: ["year"] })),
	z.object({ password: newPassword }),
	z.object({ terms: z.boolean().check(z.refine((v) => v, { error: () => i18n.t("signin:register.review.termsMissing") })) }),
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
const months = () => monthNames().map((text, i) => ({ value: String(i + 1), text }));

type Legal = { terms?: { url?: unknown }; data_policy?: { url?: unknown } };
/** The text comes from the template; without an address it is only text. */
const LegalLink = ({ url, children }: { url: unknown; children?: ReactNode }) =>
	typeof url === "string" && url.startsWith("https://") ? (
		<a href={url} target="_blank" rel="noopener noreferrer" className="underline">
			{children}
		</a>
	) : (
		children
	);

type Props = { direction: Direction; onLogin: () => void; onVerified: () => void; onProgress: (progress: number) => void; /** Going back to the sign-in. */ busy: boolean };

/** Five steps, one subject each (FR-068); then the code of the e-mail. Everything is sent at the end. */
export function Register({ direction, onLogin, onVerified, onProgress, busy }: Props) {
	const { t } = useTranslation(["signin", "common"]);
	const form = useStepForm<Values>(EMPTY);
	const { bind, bindDigits, check, errorOf, fail, getValues, setValue, control } = form;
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
	const create = useSend({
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
	const verify = useSend({
		mutationFn: () => request("POST", "/accounts/verify-email", { body: { code: digitsOf(getValues("code")) } }),
		onSuccess: onVerified,
		onError: (error) => {
			if (codeOf(error) !== "invalid_code") return;
			setValue("code", "");
			fail([["code", t("common:validation.invalidCode")]]);
		},
	});
	const again = useSend({ mutationFn: () => request("POST", "/accounts/resend-code") });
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
	const email = getValues("email").trim();
	const texts: { title: string; help?: string }[] = [
		{ title: t("register.email.title"), help: t("register.email.help") },
		{ title: t("register.name.title") },
		{ title: t("register.birth.title", { name: first }), help: fieldMessage("underage") },
		{ title: t("register.password.title") },
		{ title: t("register.review.title", { name: first }) },
		{ title: t("register.verify.title"), help: verify.isSuccess ? t("register.verify.done") : t("register.verify.help", { email }) },
	];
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
				<Button variant="quiet" aria-label={t("register.review.editField", { field: label })} onClick={() => go(target, -1)}>
					{t("register.review.edit")}
				</Button>
			</dd>
		</div>
	);

	return (
		<form className="flex flex-1 flex-col" noValidate onSubmit={submit}>
			<Step key={step} direction={move} title={texts[step - 1]?.title ?? ""} help={texts[step - 1]?.help} before={step <= TOTAL && <Progress step={step} total={TOTAL} />}>
				{step === TOTAL && <Problem error={create.error} left={left} known={["invalid"]} />}
				{step > TOTAL && <Problem error={verify.error ?? again.error} known={["invalid_code"]} />}
				<div className="mt-6 grid gap-4">
					{step === 1 && <Field label={t("common:fields.email")} type="email" inputMode="email" autoComplete="username" autoCapitalize="none" spellCheck={false} enterKeyHint="next" {...bind("email")} error={errorOf("email")} />}
					{step === 2 && (
						<>
							<Field label={t("common:fields.givenName")} autoComplete="given-name" enterKeyHint="next" {...bind("given")} error={errorOf("given")} />
							<Field label={t("common:fields.familyName")} autoComplete="family-name" enterKeyHint="next" {...bind("family")} error={errorOf("family")} />
						</>
					)}
					{step === 3 && (
						<fieldset className="min-w-0" aria-describedby="birth-error">
							<legend className="sr-only">{t("common:fields.birthDate")}</legend>
							<div className="grid grid-cols-[minmax(0,5fr)_minmax(0,11fr)_minmax(0,7fr)] gap-2 sm:grid-cols-[minmax(0,3fr)_minmax(0,5fr)_minmax(0,4fr)] sm:gap-3">
								<Choice label={t("register.birth.day")} autoComplete="bday-day" options={numbers(1, daysIn(month, year))} {...bindDate("day")} />
								<Choice label={t("register.birth.month")} autoComplete="bday-month" options={months()} {...bindDate("month")} />
								<Choice label={t("register.birth.year")} autoComplete="bday-year" options={numbers(new Date().getFullYear() - ADULT_AGE, 1900)} {...bindDate("year")} />
							</div>
							<Alert id="birth-error" className="mt-2 empty:hidden">
								{birthError}
							</Alert>
						</fieldset>
					)}
					{step === 4 && (
						<div>
							<input type="email" autoComplete="username" value={getValues("email")} readOnly tabIndex={-1} aria-hidden="true" className="sr-only" />
							<PasswordField label={t("common:fields.password")} autoComplete="new-password" {...bind("password")} error={errorOf("password")} />
							<PasswordRules control={control} name="password" />
						</div>
					)}
					{step === TOTAL && (
						<>
							<dl>
								{row(t("common:fields.email"), email, 1)}
								{row(t("common:fields.givenName"), `${getValues("given")} ${getValues("family")}`, 2)}
								{row(t("common:fields.birthDate"), longDate(isoDate(getValues("day"), getValues("month"), getValues("year"))), 3)}
							</dl>
							{extra ? (
								<>
									<Field label={t("common:fields.alias")} autoComplete="nickname" autoCapitalize="none" {...bind("alias")} error={errorOf("alias")} />
									<Field label={t("register.review.phone")} type="tel" autoComplete="tel" inputMode="tel" {...bind("phone")} error={errorOf("phone")} />
								</>
							) : (
								<Button variant="quiet" className="-ml-2.5 justify-self-start" onClick={() => setExtra(true)}>
									{t("register.review.extra")}
								</Button>
							)}
							{/* Nobody accepts what could not be read. */}
							{legal.error && !legal.data && (
								<div>
									<Problem error={legal.error} className="" />
									<Button variant="quiet" className="-ml-2.5" disabled={legal.isFetching} onClick={() => void legal.refetch()}>
										{t("register.review.loadTerms")}
									</Button>
								</div>
							)}
							<Check {...bind("terms")} error={errorOf("terms")}>
								<Trans t={t} i18nKey="register.review.terms" components={{ terms: <LegalLink url={legal.data?.terms?.url} />, policy: <LegalLink url={legal.data?.data_policy?.url} /> }} />
							</Check>
						</>
					)}
					{step > TOTAL && !verify.isSuccess && <CodeField {...bindDigits("code")} error={errorOf("code")} />}
				</div>
				<Actions>
					{step > 1 && step <= TOTAL && (
						<Button variant="soft" data-narrow="" onClick={() => go(step - 1, -1)}>
							{t("common:actions.back")}
						</Button>
					)}
					<Button type="submit" variant={step === TOTAL ? "accent" : "solid"} disabled={create.isPending || verify.isPending || busy || (step === TOTAL && (left > 0 || !legal.data))}>
						{t(step < TOTAL ? "register.next" : step === TOTAL ? "common:actions.createAccount" : verify.isSuccess ? "common:actions.continue" : "common:actions.confirm")}
					</Button>
				</Actions>
				{step === 1 && (
					<Links>
						<Button variant="quiet" disabled={busy} onClick={onLogin}>
							{t("register.haveAccount")}
						</Button>
					</Links>
				)}
				{step > TOTAL && !verify.isSuccess && (
					<Links>
						<Button variant="quiet" disabled={again.isPending} onClick={() => again.mutate()}>
							{t("common:actions.sendAnotherCode")}
						</Button>
						<span role="status" className="self-center text-sm font-semibold text-success">
							{again.isSuccess && t("register.verify.resent")}
						</span>
					</Links>
				)}
			</Step>
		</form>
	);
}

