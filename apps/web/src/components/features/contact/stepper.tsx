"use client";

import { Input } from "@base-ui/react/input";
import { zodResolver } from "@hookform/resolvers/zod";
import { ArrowLeft, ArrowRight, MessageCircle, Pencil, Plus } from "lucide-react";
import * as m from "motion/react-m";
import { usePathname } from "next/navigation";
import { useLocale, useTranslations } from "next-intl";
import { type FormEvent, type ReactNode, startTransition, useEffect, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { button } from "components/ui/button";
import { Leaf } from "components/ui/leaf";
import { PIECES } from "components/ui/logo/shapes";
import { trackContact } from "lib/analytics";
import { cn } from "lib/cn";
import { CONTACT_OPTIONS, type ContactOption, isContactOption } from "lib/content/services";
import { CONTACT_EMAIL } from "lib/content/site";
import { resolvePath } from "lib/i18n/routes";
import { DURATION, EASE } from "lib/motion";
import { sound } from "features/preferences/sound";
import { getPreference } from "shared/hooks/use-preference";
import { BuildSymbol } from "./build-symbol";
import { drafts } from "./draft";
import { useContactSubmit } from "./hooks";
import { type ContactData, type ContactField, contactSchema, type ContactValues, LIMITS, overLimit } from "./schema";

export type StepperProps = {
	privacyHref: string;
	whatsapp: string | null;
	defaultService?: ContactOption;
	/** Title and lead, rendered on the server. */
	intro: ReactNode;
	after: ReactNode;
};

const TOTAL = 5;
const STEP_FIELDS: ContactField[][] = [["service"], ["name"], ["message"], ["email"], ["company", "phone", "consent"]];
const stepOf = (fields: string[]) => STEP_FIELDS.findIndex((group) => group.some((field) => fields.includes(field))) + 1;

const question = "block text-[clamp(28px,3.4vw,40px)] font-extrabold leading-[1.1] tracking-[-0.02em] text-balance wrap-anywhere outline-none";
const help = "mt-3 mb-6 text-secondary";
const field = "w-full min-h-12 rounded-sm border border-outline bg-raised px-3 py-2.5 text-base text-primary aria-invalid:border-2 aria-invalid:border-error";
const bigField = cn(field, "min-h-15 text-xl");

/**
 * One form in the HTML, shown one question at a time once JavaScript runs
 * (FR-052, FR-056). Answers live only in memory, whatever the composition.
 */
export function Stepper({ privacyHref, whatsapp, defaultService, intro, after }: StepperProps) {
	const t = useTranslations("contact");
	const tServices = useTranslations("services");
	const cta = useTranslations()("cta");
	const locale = useLocale();
	const { formAction, posted, status, errors: serverErrors, send, reset, isPending } = useContactSubmit(defaultService);

	// The same page in the other language shares its draft.
	const pathname = usePathname();
	const page = resolvePath(pathname)?.internal ?? pathname;
	const [draft] = useState(() => drafts.get(page));

	// Without a draft there are no default values: react-hook-form adopts what the inputs already hold, so
	// an answer typed before hydration survives. Radios are the exception:
	// registering the first one stores `null` and unchecks the rest, so a choice
	// made before hydration is read while the DOM still has it, and restored once
	// hydrated (restoring it during render would mismatch the server HTML).
	const [chosen] = useState(() =>
		typeof document === "undefined" ? undefined : document.querySelector<HTMLInputElement>('input[name="service"]:checked')?.value,
	);
	const {
		register,
		handleSubmit,
		trigger,
		setValue,
		control,
		formState: { errors },
	} = useForm<ContactValues, unknown, ContactData>({
		resolver: zodResolver(contactSchema),
		mode: "onSubmit",
		reValidateMode: "onSubmit",
		defaultValues: draft?.values,
	});

	const [step, setStep] = useState(draft?.step ?? 1);
	const [direction, setDirection] = useState(0);
	const [extra, setExtra] = useState(Boolean(draft?.values.company || draft?.values.phone));
	const form = useRef<HTMLFormElement>(null);
	const startedAt = useRef(0);
	const moveFocus = useRef(false);

	const values = useWatch({ control });
	const sent = status === "sent";
	// Without JavaScript the watched values are empty: the posted ones name the person.
	const firstName = (values.name || String(posted.values.name ?? "")).trim().split(/\s+/)[0] ?? "";

	useEffect(() => {
		startedAt.current = performance.now();
		if (chosen) setValue("service", chosen);
		form.current?.setAttribute("data-ready", "true");
	}, [chosen, setValue]);

	useEffect(() => {
		if (sent) drafts.delete(page);
		else drafts.set(page, { values, step });
	}, [page, sent, step, values]);

	// The question receives focus when the step changes, never on page load (FR-053).
	useEffect(() => {
		if (!moveFocus.current) return;
		moveFocus.current = false;
		form.current?.querySelector<HTMLElement>("[data-current='true'] [data-focus]")?.focus({ preventScroll: true });
	});

	const reported = useRef(status);
	useEffect(() => {
		if (reported.current === status) return;
		reported.current = status;
		if (status === "sent") {
			sound.done();
			trackContact("contact_submitted", { page: location.pathname, locale, service: values.service ?? "" });
			form.current?.querySelector<HTMLElement>("[data-done]")?.focus({ preventScroll: true });
		} else if (status !== "idle") {
			sound.error();
		}
	}, [status, locale, values.service]);

	const go = (next: number, towards: 1 | -1) => {
		reset();
		setDirection(getPreference("motion") ? towards : 0);
		setStep(next);
		moveFocus.current = true;
	};

	const advance = async () => {
		if (!(await trigger(STEP_FIELDS[step - 1] as (keyof ContactValues)[]))) {
			moveFocus.current = true;
			sound.error();
			setDirection(0);
			return;
		}
		sound.next();
		go(step + 1, 1);
	};

	const deliver = (event: FormEvent<HTMLFormElement>) =>
		handleSubmit(
			(data) => {
				const trap = new FormData(form.current!).get("website");
				startTransition(() => send({ ...data, trap: String(trap ?? ""), elapsedMs: Math.round(performance.now() - startedAt.current) }));
			},
			(invalid) => {
				const target = stepOf(Object.keys(invalid));
				if (invalid.company || invalid.phone) setExtra(true);
				if (target !== step) go(target, -1);
				else sound.error();
			},
		)(event);

	const submit = (event: FormEvent<HTMLFormElement>) => {
		event.preventDefault();
		if (isPending) return; // One email per send (FR-025).
		void (step < TOTAL ? advance() : deliver(event));
	};

	const message = (name: ContactField) => {
		const code = errors[name]?.message ?? serverErrors[name];
		if (!code) return "";
		if (code !== "tooLong" || !(name in LIMITS)) return t(`errors.${name}`);
		const limited = name as keyof typeof LIMITS;
		return t("errors.tooLong", { over: String(overLimit(limited, values[limited] ?? "")), max: new Intl.NumberFormat(locale === "es" ? "es-CO" : locale, { useGrouping: "always" }).format(LIMITS[limited]) });
	};

	const described = (name: ContactField) => ({
		id: `contact-${name}`,
		"aria-describedby": `contact-${name}-help contact-${name}-error`,
		"aria-invalid": message(name) ? (true as const) : undefined,
		defaultValue: String(posted.values[name] ?? ""),
	});

	const error = (name: ContactField) => (
		<p className="mt-1.5 text-sm font-semibold text-error empty:hidden" id={`contact-${name}-error`} role="alert">
			{message(name)}
		</p>
	);

	// Without JavaScript every step shows; with it, only the current one.
	const stepProps = (n: number) => ({
		"data-step": n,
		"data-current": n === step,
		className: cn("mt-8 min-w-0", n !== step && "js:hidden"),
		initial: false,
		animate: n === step && direction ? { x: [direction * 24, 0], opacity: [0, 1] } : { x: 0, opacity: 1 },
		transition: { duration: DURATION.transition, ease: EASE },
	});

	const whatsappLink = (label: string) =>
		whatsapp && (
			<a className={button()} href={whatsapp} onClick={() => trackContact("whatsapp_opened", { page: location.pathname, locale, service: values.service ?? "" })}>
				<MessageCircle aria-hidden size={20} />
				{label}
			</a>
		);

	const options = CONTACT_OPTIONS.map((value) => {
		const key = value === "launch" ? "launch" : (`items.${value}` as const);
		return { value, verb: tServices(`${key}.verb`), name: tServices(`${key}.name`) };
	});
	const serviceName = isContactOption(values.service as string) ? options.find((o) => o.value === values.service)!.name : "";
	const symbol = (className: string) => <BuildSymbol step={step} total={TOTAL} sent={sent} className={className} />;

	return (
		<>
			<div className="flex flex-col items-start">
				{intro}
				{symbol("mt-2 mb-6 -ml-12 hidden h-85 fill-ink lg:block")}
				{after}
			</div>
			<form
				ref={form}
				className="scope-light relative flex min-w-0 flex-col rounded-lg bg-raised p-6 text-primary shadow-soft max-sm:js:min-h-170.5 sm:p-10 sm:js:min-h-137"
				action={formAction}
				onSubmit={submit}
				noValidate
			>
				{symbol("absolute top-3.5 right-5 h-21 fill-primary lg:hidden")}
				{sent ? (
					<div role="status">
						<p className="text-sm font-semibold">{t("sent.label")}</p>
						<h3 className={cn(question, "mt-3")} tabIndex={-1} data-done>
							{firstName ? t("sent.title", { name: firstName }) : t("sent.plain")}
						</h3>
						<p className={help}>{t("sent.text", { email: CONTACT_EMAIL })}</p>
						{whatsappLink(t("sent.whatsapp"))}
					</div>
				) : (
					<>
						<div className="nojs:hidden">
							<p className="text-sm font-semibold" aria-live="polite">
								{t("step", { step: String(step), total: String(TOTAL) })}
							</p>
							<div className="mt-3 flex max-w-55 gap-1.5" aria-hidden="true">
								{Array.from({ length: TOTAL }, (_, i) => (
									<i key={i} className={cn("h-1.5 flex-1 rounded-full transition-colors duration-(--duration-transition)", i < step ? "bg-primary" : "bg-outline-subtle")} />
								))}
							</div>
						</div>
						{status === "failed" && !isPending && (
							<p className="mt-4 text-sm font-semibold text-error" role="alert">
								{t(whatsapp ? "failedWhatsapp" : "failed", { email: CONTACT_EMAIL })}
							</p>
						)}

						<m.fieldset {...stepProps(1)} aria-describedby="contact-service-help contact-service-error">
							<legend className={question} tabIndex={-1} data-focus>
								{t("steps.service.question")}
							</legend>
							<p className={help} id="contact-service-help">
								{t("steps.service.help")}
							</p>
							<div className="grid gap-3 sm:grid-cols-2">
								{options.map(({ value, verb, name }) => (
									<label key={value} className="relative">
										<input type="radio" value={value} defaultChecked={value === posted.values.service} className="peer absolute inset-0 z-10 size-full cursor-pointer opacity-0" {...register("service")} />
										<span className="grid h-full grid-cols-[44px_1fr] items-center gap-x-4 gap-y-1 rounded-md border border-outline px-4 py-3.5 peer-checked:border-primary peer-checked:bg-primary peer-checked:text-neutral peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-primary peer-active:opacity-60 [&>svg]:fill-outline peer-checked:[&>svg]:fill-on-primary-muted">
											<svg viewBox={PIECES[value].viewBox} aria-hidden="true" className="row-span-2 size-10">
												<path d={PIECES[value].d} />
											</svg>
											<strong className="text-xl font-semibold">{verb}</strong>
											<small className="text-sm">{name}</small>
										</span>
									</label>
								))}
							</div>
							{error("service")}
						</m.fieldset>

						<m.div {...stepProps(2)}>
							<label className={question} htmlFor="contact-name">
								{t("steps.name.question")}
							</label>
							<p className={help} id="contact-name-help">
								{t("steps.name.help")}
							</p>
							<Input {...described("name")} {...register("name")} className={bigField} autoComplete="given-name" enterKeyHint="next" data-focus />
							{error("name")}
						</m.div>

						<m.div {...stepProps(3)}>
							<label className={question} htmlFor="contact-message">
								{firstName ? t("steps.message.question", { name: firstName }) : t("steps.message.plain")}
							</label>
							<p className={help} id="contact-message-help">
								{t("steps.message.help")}
							</p>
							<textarea {...described("message")} {...register("message")} className={cn(field, "min-h-35 resize-y text-lg")} data-focus />
							{error("message")}
						</m.div>

						<m.div {...stepProps(4)}>
							<label className={question} htmlFor="contact-email">
								{t("steps.email.question")}
							</label>
							<p className={help} id="contact-email-help">
								{t("steps.email.help")}
							</p>
							<Input {...described("email")} {...register("email")} className={bigField} type="email" inputMode="email" autoComplete="email" enterKeyHint="next" data-focus />
							{error("email")}
						</m.div>

						<m.div {...stepProps(5)}>
							<h3 className={question} tabIndex={-1} data-focus>
								{firstName ? t("steps.review.question", { name: firstName }) : t("steps.review.plain")}
							</h3>
							<p className={help}>{t("steps.review.help")}</p>
							<dl className="nojs:hidden">
								{(
									[
										["service", serviceName, 1],
										["name", values.name, 2],
										["message", values.message, 3],
										["email", values.email, 4],
									] as const
								).map(([name, value, target]) => (
									<div key={name} className="grid grid-cols-[1fr_44px] items-center border-t border-outline-subtle py-2">
										<dt className="text-sm text-secondary">{t(`fields.${name}`)}</dt>
										<dd className="row-start-2 font-semibold wrap-anywhere">{value}</dd>
										<button type="button" className="col-start-2 row-span-2 row-start-1 grid size-11 cursor-pointer place-items-center rounded-full active:opacity-60" aria-label={`${t("edit")}: ${t(`fields.${name}`)}`} onClick={() => { sound.back(); go(target, -1); }}>
											<Pencil aria-hidden size={18} />
										</button>
									</div>
								))}
							</dl>
							{!extra && (
								<button type="button" className={cn(button({ variant: "softLight" }), "mt-2 nojs:hidden")} onClick={() => setExtra(true)}>
									<Leaf className="bg-primary text-neutral">
										<Plus aria-hidden size={18} />
									</Leaf>
									{t("more")}
								</button>
							)}
							<div className={cn("mt-3 grid gap-3 sm:grid-cols-2", !extra && "js:hidden")}>
								{(["company", "phone"] as const).map((name) => (
									<div key={name}>
										<label className="mb-1 block text-sm font-semibold" htmlFor={`contact-${name}`}>
											{t(`fields.${name}`)} <small className="text-sm font-normal text-secondary">({t("optional")})</small>
										</label>
										<Input {...described(name)} aria-describedby={`contact-${name}-error`} {...register(name)} className={field} type={name === "phone" ? "tel" : "text"} autoComplete={name === "phone" ? "tel" : "organization"} />
										{error(name)}
									</div>
								))}
							</div>
							<label className="mt-4 flex items-start gap-3 text-sm">
								<input type="checkbox" className="size-6 flex-none accent-primary" defaultChecked={posted.values.consent as boolean} aria-describedby="contact-consent-error" {...register("consent")} />
								<span>
									{t("consent.before")}
									<a className="underline" href={privacyHref}>
										{t("consent.link")}
									</a>
									{t("consent.after")}
								</span>
							</label>
							{error("consent")}
						</m.div>

						<div className="absolute -left-[9999px] size-px overflow-hidden" aria-hidden="true">
							<label>
								{t("trap")}
								<input type="text" name="website" tabIndex={-1} autoComplete="off" />
							</label>
						</div>

						<div className="mt-auto flex items-center justify-between gap-4 pt-6">
							{step > 1 && (
								<button type="button" className={cn(button({ variant: "quiet" }), "nojs:hidden")} onClick={() => { sound.back(); go(step - 1, -1); }}>
									<ArrowLeft aria-hidden size={20} />
									{t("back")}
								</button>
							)}
							{/* Never disabled: a press with missing data says what is missing (WEB-ADR-009). */}
							<button type="submit" className={cn(button({ variant: step === TOTAL ? "accent" : "solid" }), "ml-auto")} data-accent={step === TOTAL || undefined} aria-disabled={isPending || undefined}>
								{step === TOTAL ? (
									isPending ? t("sending") : cta
								) : (
									<>
										<span className="inline-flex items-center gap-2.5 nojs:hidden">
											{t("next")}
											<ArrowRight aria-hidden size={20} />
										</span>
										<span className="js:hidden">{cta}</span>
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
