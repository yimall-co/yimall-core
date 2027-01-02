import "../i18n/account";
import { Dialog } from "@base-ui/react/dialog";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import * as z from "zod/mini";
import { i18n } from "../i18n";
import { longDay } from "../i18n/format";
import { request } from "../lib/api";
import { useStepForm } from "../lib/form";
import { code as codeRule, digitsOf, email as emailRule, fieldMessage, filled, newPassword, passwordMessage } from "../lib/rules";
import { useSend } from "../lib/send";
import { PasswordRules } from "../signin/common";
import { Button, buttonClass, type Variant } from "../ui/button";
import { CodeField } from "../ui/code-field";
import { Field, PasswordField } from "../ui/field";
import { codeOf, failureOf, Problem, useCooldown } from "../ui/problem";
import { Actions } from "../ui/stage";
import { isSignedOut, isStale, type OwnAccount, readSensitive, signIn } from "./engine";

export type Change = { name: "profile" | "email" | "password" | "deletion" } | { name: "access"; clientId: string; application: string };
type Body = { account: OwnAccount; onClose: (message?: string) => void };

/** The sheet of a change: a dialog, and from the bottom on phones. */
export function ChangeDialog({ change, account, onClose }: Body & { change: Change }) {
	return (
		<Dialog.Root open onOpenChange={(open) => !open && onClose()}>
			<Dialog.Portal>
				<Dialog.Backdrop className="fixed inset-0 z-20 bg-primary/60 transition-opacity duration-(--duration-transition) data-starting-style:opacity-0" />
				<Dialog.Popup className="fixed inset-x-0 bottom-0 z-30 mx-auto max-h-dvh w-full overflow-y-auto rounded-t-xl bg-raised px-5 pt-7 pb-[calc(24px+env(safe-area-inset-bottom))] text-primary scheme-light transition-[transform,opacity] duration-(--duration-transition) ease-brand outline-none data-starting-style:translate-y-full desk:inset-y-0 desk:my-auto desk:h-fit desk:max-h-[calc(100dvh-48px)] desk:w-120 desk:rounded-lg desk:p-8 desk:data-starting-style:translate-y-0 desk:data-starting-style:scale-97 desk:data-starting-style:opacity-0">
					{change.name === "profile" && <Profile account={account} onClose={onClose} />}
					{change.name === "access" && <Access account={account} onClose={onClose} clientId={change.clientId} application={change.application} />}
					{change.name === "email" && <Sensitive path="/account/email" onClose={onClose}>{() => <Email account={account} onClose={onClose} />}</Sensitive>}
					{change.name === "password" && <Sensitive path="/account/password" onClose={onClose}>{() => <Password account={account} onClose={onClose} />}</Sensitive>}
					{change.name === "deletion" && <Sensitive path="/account/deletion" onClose={onClose}>{(due) => <Deletion account={account} onClose={onClose} due={due} />}</Sensitive>}
				</Dialog.Popup>
			</Dialog.Portal>
		</Dialog.Root>
	);
}

/** Asks for a recent authentication before asking for anything else (FR-047). */
function Sensitive({ path, onClose, children }: { path: string; onClose: () => void; children: (due: string) => ReactNode }) {
	const { t } = useTranslation(["account", "common"]);
	const ready = useQuery({ queryKey: ["sensitive", path], queryFn: readSensitive, gcTime: 0, staleTime: 0 });
	const again = isStale(ready.error);
	const out = isSignedOut(ready.error);
	useEffect(() => {
		if (again || out) signIn(path, again);
	}, [again, out, path]);
	if (ready.data) return children(ready.data.deletion_due_at);
	return (
		<>
			<Dialog.Title className="text-[28px] leading-[1.1] font-extrabold">{t("session.wait")}</Dialog.Title>
			<p role="status" className="mt-3 text-secondary">
				{t(again || out ? "session.confirm" : "session.checking")}
			</p>
			{ready.error && !again && !out && (
				<>
					<Problem error={ready.error} />
					<Actions className="pt-6">
						<Button variant="soft" onClick={onClose}>
							{t("common:actions.cancel")}
						</Button>
						<Button onClick={() => void ready.refetch()}>
							{t("common:actions.retry")}
						</Button>
					</Actions>
				</>
			)}
		</>
	);
}

type SheetProps = { title: string; help?: ReactNode; action: string; kind?: Variant; error: unknown; known?: string[]; messages?: Record<string, string>; pending: boolean; path: string; onSubmit: () => void; onClose: () => void; children?: ReactNode; extra?: ReactNode };

function Sheet({ title, help, action, kind, error, known = [], messages, pending, path, onSubmit, onClose, children, extra }: SheetProps) {
	const { t } = useTranslation(["account", "common"]);
	const left = useCooldown(error);
	const lost = isSignedOut(error) || isStale(error);
	const queries = useQueryClient();
	// Signed in again in another tab: the account brings the token of that session (FR-062).
	const stale = codeOf(error) === "csrf";
	useEffect(() => {
		if (stale) void queries.refetchQueries({ queryKey: ["account"] });
	}, [stale, error, queries]);
	const submit = (event: FormEvent) => {
		event.preventDefault();
		if (!pending && !left && !lost) onSubmit();
	};
	return (
		<form noValidate onSubmit={submit}>
			<Dialog.Title className="text-[28px] leading-[1.1] font-extrabold tracking-[-0.02em] text-balance wrap-anywhere">{title}</Dialog.Title>
			{help && <Dialog.Description className="mt-3 text-secondary wrap-anywhere">{help}</Dialog.Description>}
			{/* The change was not saved: the person decides when to leave the page (FR-044). */}
			<Problem error={error} left={left} known={known} messages={{ ...messages, unauthenticated: t("session.expired"), insufficient_user_authentication: t("session.stale") }} />
			{children && <div className="mt-6 grid gap-4">{children}</div>}
			<Actions className="pt-7">
				<Button variant="soft" onClick={onClose}>
					{t("common:actions.cancel")}
				</Button>
				{lost ? (
					<Button onClick={() => signIn(path, isStale(error))}>{t("session.signInAgain")}</Button>
				) : (
					<Button type="submit" variant={kind} disabled={pending || left > 0}>
						{action}
					</Button>
				)}
			</Actions>
			{extra}
		</form>
	);
}

const change = (account: OwnAccount, method: "POST" | "PUT" | "DELETE", path: string, body?: Record<string, unknown>) => request(method, `/accounts/me${path}`, { csrf: account.csrf_token, body });

const PROFILE = z.object({ given_name: filled(() => i18n.t("validation.givenName")), family_name: filled(() => i18n.t("validation.familyName")), birth_date: filled(() => i18n.t("account:profile.birthMissing")) });
type ProfileValues = { given_name: string; family_name: string; birth_date: string; alias: string; phone: string };

function Profile({ account, onClose }: Body) {
	const { t } = useTranslation(["account", "common"]);
	const { bind, check, errorOf, fail, getValues } = useStepForm<ProfileValues>({ given_name: account.given_name, family_name: account.family_name, birth_date: account.birth_date, alias: account.alias ?? "", phone: account.phone ?? "" });
	const save = useSend({
		mutationFn: () => change(account, "PUT", "/profile", getValues()),
		onSuccess: () => onClose(t("profile.saved")),
		onError: (error) => {
			const failure = failureOf(error);
			if (failure.kind === "invalid") fail(failure.issues.map(({ field, rule }) => [field as keyof ProfileValues, fieldMessage(rule)]));
		},
	});
	return (
		<Sheet title={t("profile.title")} action={t("profile.save")} error={save.error} known={["invalid"]} pending={save.isPending} path="/account" onSubmit={() => check(PROFILE) && save.mutate()} onClose={() => onClose()}>
			<Field label={t("common:fields.givenName")} autoComplete="given-name" {...bind("given_name")} error={errorOf("given_name")} />
			<Field label={t("common:fields.familyName")} autoComplete="family-name" {...bind("family_name")} error={errorOf("family_name")} />
			<Field label={t("common:fields.birthDate")} type="date" autoComplete="bday" {...bind("birth_date")} error={errorOf("birth_date")} />
			<Field label={t("common:fields.alias")} autoComplete="nickname" autoCapitalize="none" {...bind("alias")} error={errorOf("alias")} />
			<Field label={t("profile.phoneField")} type="tel" inputMode="tel" autoComplete="tel" {...bind("phone")} error={errorOf("phone")} />
		</Sheet>
	);
}

function Email({ account, onClose }: Body) {
	const { t } = useTranslation(["account", "common"]);
	const { bind, bindDigits, check, errorOf, fail, getValues, setFocus, setValue } = useStepForm<{ email: string; code: string }>({ email: "", code: "" });
	const [sent, setSent] = useState(account.pending_email);
	const ask = useSend({
		mutationFn: () => change(account, "POST", "/email", { email: getValues("email").trim() }),
		onSuccess: () => setSent(getValues("email").trim()),
		onError: (error) => {
			const failure = failureOf(error);
			if (failure.kind === "invalid") fail([["email", fieldMessage(failure.issues[0]?.rule ?? "")]]);
		},
	});
	const confirm = useSend({
		mutationFn: () => change(account, "POST", "/email/confirm", { code: digitsOf(getValues("code")) }),
		onSuccess: () => onClose(t("email.changed")),
		onError: (error) => {
			if (codeOf(error) !== "invalid_code") return;
			setValue("code", "");
			fail([["code", t("common:validation.invalidCode")]]);
		},
	});
	const again = useSend({ mutationFn: () => change(account, "POST", "/email/resend") });
	const taken = codeOf(confirm.error) === "conflict";
	const asking = Boolean(sent && !taken);
	const first = useRef(true);
	// The sheet changes in place: its new field receives the focus (FR-058).
	useEffect(() => {
		if (!first.current) setFocus(asking ? "code" : "email");
		first.current = false;
	}, [asking, setFocus]);
	if (asking) {
		return (
			<Sheet
				title={t("email.confirmTitle")}
				help={t("email.confirmHelp", { pending: sent, email: account.email })}
				action={t("common:actions.confirm")}
				error={confirm.error ?? again.error}
				known={["invalid_code"]}
				pending={confirm.isPending}
				path="/account/email"
				onSubmit={() => check(z.object({ code: codeRule })) && confirm.mutate()}
				onClose={() => onClose()}
				extra={
					<div className="-mx-2.5 mt-3 flex flex-wrap justify-between">
						<Button variant="quiet" disabled={again.isPending} onClick={() => again.mutate()}>
							{t("common:actions.sendAnotherCode")}
						</Button>
						<Button variant="quiet" onClick={() => setSent(null)}>
							{t("email.other")}
						</Button>
					</div>
				}
			>
				<CodeField {...bindDigits("code")} error={errorOf("code")} />
			</Sheet>
		);
	}
	return (
		<Sheet
			title={t("email.title")}
			help={t("email.help", { email: account.email })}
			action={t("common:actions.sendCode")}
			error={ask.error ?? (taken ? confirm.error : null)}
			known={["invalid"]}
			messages={{ conflict: t("email.conflict") }}
			pending={ask.isPending}
			path="/account/email"
			onSubmit={() => {
				confirm.reset();
				if (check(z.object({ email: emailRule }))) ask.mutate();
			}}
			onClose={() => onClose()}
		>
			<Field label={t("email.new")} type="email" inputMode="email" autoComplete="email" autoCapitalize="none" spellCheck={false} {...bind("email")} error={errorOf("email")} />
		</Sheet>
	);
}

const Ended = ({ title, text, link, href }: { title: string; text: string; link?: string; href?: string }) => (
	<>
		<Dialog.Title className="text-[28px] leading-[1.1] font-extrabold tracking-[-0.02em]">{title}</Dialog.Title>
		<p role="status" className="mt-3 text-secondary">
			{text}
		</p>
		{href && (
			<a href={href} className={buttonClass("solid", "mt-7 max-sm:w-full")}>
				{link}
			</a>
		)}
	</>
);

function Password({ account, onClose }: Body) {
	const { t } = useTranslation(["account", "common"]);
	const { bind, check, control, errorOf, fail, getValues } = useStepForm<{ password: string }>({ password: "" });
	const save = useSend({
		mutationFn: () => change(account, "PUT", "/password", { password: getValues("password") }),
		onError: (error) => {
			const failure = failureOf(error);
			if (failure.kind === "invalid") fail([["password", passwordMessage(failure.issues.map(({ rule }) => rule))]]);
		},
	});
	if (save.isSuccess) return <Ended title={t("password.doneTitle")} text={t("password.done")} link={t("password.signIn")} href="/accounts/sign-in?target=/account" />;
	return (
		<Sheet title={t("password.title")} help={t("password.help")} action={t("password.submit")} error={save.error} known={["invalid"]} pending={save.isPending} path="/account/password" onSubmit={() => check(z.object({ password: newPassword })) && save.mutate()} onClose={() => onClose()}>
			<div>
				<input type="email" autoComplete="username" value={account.email} readOnly tabIndex={-1} aria-hidden="true" className="sr-only" />
				<PasswordField label={t("common:fields.newPassword")} autoComplete="new-password" {...bind("password")} error={errorOf("password")} />
				<PasswordRules control={control} name="password" />
			</div>
		</Sheet>
	);
}

function Access({ account, onClose, clientId, application }: Body & { clientId: string; application: string }) {
	const { t } = useTranslation(["account", "common"]);
	const retire = useSend({ mutationFn: () => change(account, "DELETE", `/applications/${encodeURIComponent(clientId)}`), onSuccess: () => onClose(t("applications.removed", { application })) });
	return <Sheet title={t("applications.title", { application })} help={t("applications.help")} action={t("applications.submit")} error={retire.error} pending={retire.isPending} path="/account" onSubmit={retire.mutate} onClose={() => onClose()} />;
}

function Deletion({ account, onClose, due }: Body & { due: string }) {
	const { t } = useTranslation(["account", "common"]);
	const remove = useSend({ mutationFn: () => change(account, "POST", "/deletion") });
	if (remove.isSuccess) return <Ended title={t("deletion.doneTitle")} text={t("deletion.done", { date: longDay(String(remove.data.due_at)) })} />;
	return (
		<Sheet
			title={t("deletion.title")}
			help={t("deletion.help", { date: longDay(due) })}
			action={t("deletion.open")}
			kind="danger"
			error={remove.error}
			messages={{ conflict: t("deletion.conflict") }}
			pending={remove.isPending}
			path="/account/deletion"
			onSubmit={remove.mutate}
			onClose={() => onClose()}
		/>
	);
}
