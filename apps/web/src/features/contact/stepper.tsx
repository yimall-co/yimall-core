"use client";

import { Input } from "@base-ui/react/input";
import { ArrowLeft, ArrowRight, MessageCircle, Pencil, Plus } from "lucide-react";
import { type CSSProperties, type FormEvent, type ReactNode, startTransition, useActionState, useEffect, useRef, useState } from "react";
import { ARCH, BASE, BLOCK, PIECES } from "@/components/brand/shapes";
import { fill, type Dictionary } from "@/content";
import { CONTACT_OPTIONS, type ContactOption, isContactOption } from "@/content/services";
import { CONTACT_EMAIL } from "@/content/site";
import { trackContact } from "@/features/analytics/track";
import { sound } from "@/features/preferences/sound";
import { getPreference } from "@/features/preferences/store";
import { cn } from "@/lib/cn";
import { sendContact } from "./actions";
import { type ContactState, EMPTY_CONTACT } from "./state";
import { type ContactData, type ContactErrors, type ContactField, type FieldError, validateContact } from "./validation";

export type StepperProps = {
	locale: string;
	copy: Dictionary["contact"];
	cta: string;
	options: Record<ContactOption, { verb: string; name: string }>;
	privacyHref: string;
	whatsapp: string | null;
	defaultService?: ContactOption;
	/** The symbol sits beside the form on desktop and inside it elsewhere. */
	symbol: "aside" | "inline";
	intro: ReactNode;
	after: ReactNode;
};

const TOTAL = 5;
const STEP_FIELDS: ContactField[][] = [["service"], ["name"], ["message"], ["email"], ["company", "phone", "consent"]];
const stepOf = (errors: ContactErrors) => STEP_FIELDS.findIndex((fields) => fields.some((f) => errors[f])) + 1;

function BuildSymbol({ step, sent, className }: { step: number; sent: boolean; className: string }) {
	return (
		<svg
			className={cn("build", className)}
			viewBox="-420 -420 2270 2900"
			aria-hidden="true"
			data-sent={sent}
			style={{ "--gap": sent ? 0 : (TOTAL + 1 - step) / TOTAL } as CSSProperties}
		>
			<path className="base" d={BASE} />
			<path className="block-piece" d={BLOCK} />
			<path className="arch" d={ARCH} />
		</svg>
	);
}

/**
 * One form in the HTML, shown one question at a time once JavaScript runs
 * (FR-052, FR-056). Answers live only in memory.
 */
export function Stepper({ locale, copy, cta, options, privacyHref, whatsapp, defaultService, symbol, intro, after }: StepperProps) {
	const initial: ContactState = { status: "idle", errors: {}, values: { ...EMPTY_CONTACT, service: defaultService ?? "" } };
	const [result, dispatch, pending] = useActionState(sendContact, initial);
	const [data, setData] = useState<ContactData>(result.values);
	const [step, setStep] = useState(1);
	const [direction, setDirection] = useState(0);
	const [clientErrors, setErrors] = useState<ContactErrors | null>(null);
	const [extra, setExtra] = useState(false);
	const form = useRef<HTMLFormElement>(null);
	const startedAt = useRef(0);
	const moveFocus = useRef(false);

	const errors = clientErrors ?? result.errors;
	const sent = result.status === "sent";
	const firstName = data.name.trim().split(/\s+/)[0] ?? "";

	// On a slow phone the person may answer before React takes over: keep those answers.
	useEffect(() => {
		startedAt.current = performance.now();
		const frame = requestAnimationFrame(() => {
			const element = form.current;
			if (!element) return;
			const typed = new FormData(element);
			setData((current) => {
				const next = { ...current };
				for (const field of ["service", "name", "message", "email", "company", "phone"] as const)
					next[field] = String(typed.get(field) ?? "") || current[field];
				next.consent = typed.get("consent") === "on" || current.consent;
				return next;
			});
			element.dataset.ready = "true";
		});
		return () => cancelAnimationFrame(frame);
	}, []);

	// The question receives focus when the step changes, never on page load (FR-053).
	useEffect(() => {
		if (!moveFocus.current) return;
		moveFocus.current = false;
		form.current?.querySelector<HTMLElement>("[data-current='true'] [data-focus]")?.focus({ preventScroll: true });
	});

	const reported = useRef(result);
	useEffect(() => {
		if (reported.current === result) return;
		reported.current = result;
		if (result.status === "sent") {
			sound.done();
			trackContact("contact_submitted", { page: location.pathname, locale, service: result.values.service });
			form.current?.querySelector<HTMLElement>("[data-done]")?.focus({ preventScroll: true });
		} else {
			sound.error();
		}
	}, [result, locale]);

	const go = (next: number, towards: 1 | -1) => {
		setErrors({});
		setDirection(getPreference("motion") ? towards : 0);
		setStep(next);
		moveFocus.current = true;
	};

	const set = <F extends ContactField>(field: F, value: ContactData[F]) => setData((d) => ({ ...d, [field]: value }));

	const submit = (event: FormEvent<HTMLFormElement>) => {
		event.preventDefault();
		if (pending) return; // One email per send (FR-025).
		const all = validateContact(data);
		const current = Object.fromEntries(Object.entries(all).filter(([f]) => STEP_FIELDS[step - 1]!.includes(f as ContactField)));
		if (Object.keys(current).length > 0) {
			setErrors(current);
			if (current.company || current.phone) setExtra(true);
			moveFocus.current = true;
			sound.error();
			return;
		}
		if (step < TOTAL) {
			sound.next();
			return go(step + 1, 1);
		}
		if (Object.keys(all).length > 0) return go(stepOf(all), -1);
		setErrors(null);
		const payload = new FormData(event.currentTarget);
		payload.set("elapsed", String(Math.round(event.timeStamp - startedAt.current)));
		startTransition(() => dispatch(payload));
	};

	const message = (field: ContactField) => {
		const error: FieldError | undefined = errors[field];
		if (!error) return "";
		if (error.code !== "tooLong") return copy.errors[field];
		return fill(copy.errors.tooLong, { over: error.over, max: error.max.toLocaleString(locale === "es" ? "es-CO" : "en-US") });
	};

	const described = (field: ContactField) => ({
		id: `contact-${field}`,
		name: field,
		"aria-describedby": `contact-${field}-help contact-${field}-error`,
		"aria-invalid": errors[field] ? (true as const) : undefined,
	});

	const stepProps = (n: number) => ({ className: "step", "data-step": n, "data-current": n === step });
	const error = (field: ContactField) => (
		<p className="error" id={`contact-${field}-error`} role="alert">
			{message(field)}
		</p>
	);

	const failedText = fill(whatsapp ? copy.failedWhatsapp : copy.failed, { email: CONTACT_EMAIL });
	const whatsappLink = (label: string, className: string) =>
		whatsapp && (
			<a
				className={className}
				href={whatsapp}
				onClick={() => trackContact("whatsapp_opened", { page: location.pathname, locale, service: data.service })}
			>
				<MessageCircle aria-hidden size={20} />
				{label}
			</a>
		);

	return (
		<>
		<div className="flex flex-col items-start">
			{intro}
			{symbol === "aside" && <BuildSymbol step={step} sent={sent} className="large" />}
			{after}
		</div>
		<form ref={form} className="stepper on-light" action={dispatch} onSubmit={submit} noValidate data-direction={direction}>
			{symbol === "inline" && <BuildSymbol step={step} sent={sent} className="small" />}
			{sent ? (
				<div role="status">
					<p className="text-sm font-semibold">{copy.sent.label}</p>
					<h3 className="question mt-3" tabIndex={-1} data-done>
						{firstName ? fill(copy.sent.title, { name: firstName }) : copy.sent.plain}
					</h3>
					<p className="help">{fill(copy.sent.text, { email: CONTACT_EMAIL })}</p>
					{whatsappLink(copy.sent.whatsapp, "btn")}
				</div>
			) : (
				<>
					<div className="js-only">
						<p className="text-sm font-semibold" aria-live="polite">
							{fill(copy.step, { step, total: TOTAL })}
						</p>
						<div className="progress" aria-hidden="true">
							{Array.from({ length: TOTAL }, (_, i) => (
								<i key={i} data-on={i < step} />
							))}
						</div>
					</div>
					{result.status === "failed" && !pending && (
						<p className="error mt-4" role="alert">
							{failedText}
						</p>
					)}

					<fieldset {...stepProps(1)} aria-describedby="contact-service-help contact-service-error">
						<legend className="question" tabIndex={-1} data-focus>
							{copy.steps.service.question}
						</legend>
						<p className="help" id="contact-service-help">
							{copy.steps.service.help}
						</p>
						<div className="picks">
							{CONTACT_OPTIONS.map((value) => (
								<label key={value}>
									<input type="radio" name="service" value={value} checked={data.service === value} onChange={() => isContactOption(value) && set("service", value)} />
									<span>
										<svg viewBox={PIECES[value].viewBox} aria-hidden="true">
											<path d={PIECES[value].d} />
										</svg>
										<strong className="text-xl font-semibold">{options[value].verb}</strong>
										<small className="text-sm">{options[value].name}</small>
									</span>
								</label>
							))}
						</div>
						{error("service")}
					</fieldset>

					<div {...stepProps(2)}>
						<label className="question" htmlFor="contact-name">
							{copy.steps.name.question}
						</label>
						<p className="help" id="contact-name-help">
							{copy.steps.name.help}
						</p>
						<Input {...described("name")} className="field big" autoComplete="given-name" enterKeyHint="next" value={data.name} onValueChange={(v) => set("name", v)} data-focus />
						{error("name")}
					</div>

					<div {...stepProps(3)}>
						<label className="question" htmlFor="contact-message">
							{firstName ? fill(copy.steps.message.question, { name: firstName }) : copy.steps.message.plain}
						</label>
						<p className="help" id="contact-message-help">
							{copy.steps.message.help}
						</p>
						<textarea {...described("message")} className="field" value={data.message} onChange={(e) => set("message", e.target.value)} data-focus />
						{error("message")}
					</div>

					<div {...stepProps(4)}>
						<label className="question" htmlFor="contact-email">
							{copy.steps.email.question}
						</label>
						<p className="help" id="contact-email-help">
							{copy.steps.email.help}
						</p>
						<Input {...described("email")} className="field big" type="email" inputMode="email" autoComplete="email" enterKeyHint="next" value={data.email} onValueChange={(v) => set("email", v)} data-focus />
						{error("email")}
					</div>

					<div {...stepProps(5)}>
						<h3 className="question" tabIndex={-1} data-focus>
							{firstName ? fill(copy.steps.review.question, { name: firstName }) : copy.steps.review.plain}
						</h3>
						<p className="help">{copy.steps.review.help}</p>
						<dl className="js-only">
							{(
								[
									["service", isContactOption(data.service) ? options[data.service].name : "", 1],
									["name", data.name, 2],
									["message", data.message, 3],
									["email", data.email, 4],
								] as const
							).map(([field, value, target]) => (
								<div key={field} className="grid grid-cols-[1fr_44px] items-center border-t border-outline-subtle py-2">
									<dt className="text-sm text-secondary">{copy.fields[field]}</dt>
									<dd className="row-start-2 font-semibold wrap-anywhere">{value}</dd>
									<button type="button" className="toggle col-start-2 row-span-2 row-start-1" aria-label={`${copy.edit}: ${copy.fields[field]}`} onClick={() => { sound.back(); go(target, -1); }}>
										<Pencil aria-hidden size={18} />
									</button>
								</div>
							))}
						</dl>
						{!extra && (
							<button type="button" className="btn btn-soft js-only mt-2" onClick={() => setExtra(true)}>
								<span className="leaf">
									<Plus aria-hidden size={18} />
								</span>
								{copy.more}
							</button>
						)}
						<div className={cn("mt-3 grid gap-3", !extra && "[html.js_&]:hidden")}>
							{(["company", "phone"] as const).map((field) => (
								<div key={field}>
									<label className="mb-1 block text-sm font-semibold" htmlFor={`contact-${field}`}>
										{copy.fields[field]} <small className="text-sm font-normal text-secondary">({copy.optional})</small>
									</label>
									<Input
										{...described(field)}
										aria-describedby={`contact-${field}-error`}
										className="field"
										type={field === "phone" ? "tel" : "text"}
										autoComplete={field === "phone" ? "tel" : "organization"}
										value={data[field]}
										onValueChange={(v) => set(field, v)}
									/>
									{error(field)}
								</div>
							))}
						</div>
						<label className="mt-4 flex items-start gap-3 text-sm">
							<input type="checkbox" name="consent" className="size-6 flex-none accent-primary" checked={data.consent} onChange={(e) => set("consent", e.target.checked)} aria-describedby="contact-consent-error" />
							<span>
								{copy.consent.before}
								<a className="underline" href={privacyHref}>
									{copy.consent.link}
								</a>
								{copy.consent.after}
							</span>
						</label>
						{error("consent")}
					</div>

					<div className="trap" aria-hidden="true">
						<label>
							{copy.trap}
							<input type="text" name="website" tabIndex={-1} autoComplete="off" />
						</label>
					</div>

					<div className="mt-auto flex items-center justify-between gap-4 pt-6">
						{step > 1 && (
							<button type="button" className="btn btn-quiet js-only" onClick={() => { sound.back(); go(step - 1, -1); }}>
								<ArrowLeft aria-hidden size={20} />
								{copy.back}
							</button>
						)}
						{/* Never disabled: a press with missing data says what is missing (WEB-ADR-009). */}
						<button type="submit" className={cn("btn ml-auto", step === TOTAL && "btn-accent")} aria-disabled={pending || undefined}>
							{step === TOTAL ? (
								pending ? copy.sending : cta
							) : (
								<>
									<span className="js-only inline-flex items-center gap-2.5">
										{copy.next}
										<ArrowRight aria-hidden size={20} />
									</span>
									<span className="nojs-only">{cta}</span>
								</>
							)}
						</button>
					</div>
				</>
			)}
		</form>
		</>
	);
}
