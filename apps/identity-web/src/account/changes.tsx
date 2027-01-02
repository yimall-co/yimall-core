import { Dialog } from "@base-ui/react/dialog";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, type ReactNode, useEffect, useRef, useState } from "react";
import * as z from "zod/mini";
import { request } from "../lib/api";
import { useStepForm } from "../lib/form";
import { code as codeRule, digitsOf, email as emailRule, fieldMessage, filled, newPassword, passwordMessage } from "../lib/rules";
import { PasswordRules } from "../signin/common";
import { Button, buttonClass, type Variant } from "../ui/button";
import { CodeField, Field, PasswordField } from "../ui/field";
import { codeOf, failureOf, Problem, useCooldown } from "../ui/problem";
import { isSignedOut, isStale, longDay, type OwnAccount, readSensitive, signIn } from "./engine";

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
	const ready = useQuery({ queryKey: ["sensitive", path], queryFn: readSensitive, gcTime: 0, staleTime: 0 });
	const again = isStale(ready.error);
	const out = isSignedOut(ready.error);
	useEffect(() => {
		if (again || out) signIn(path, again);
	}, [again, out, path]);
	if (ready.data) return children(ready.data.deletion_due_at);
	return (
		<>
			<Dialog.Title className="text-[28px] leading-[1.1] font-extrabold">Un momento</Dialog.Title>
			<p role="status" className="mt-3 text-secondary">
				{again || out ? "Te pediremos que confirmes que eres tú." : "Comprobamos tu sesión."}
			</p>
			{ready.error && !again && !out && (
				<>
					<Problem error={ready.error} />
					<div className="flex gap-3 pt-6">
						<Button variant="soft" onClick={onClose}>
							Cancelar
						</Button>
						<Button className="flex-1" onClick={() => void ready.refetch()}>
							Reintentar
						</Button>
					</div>
				</>
			)}
		</>
	);
}

type SheetProps = { title: string; help?: ReactNode; action: string; kind?: Variant; error: unknown; known?: string[]; messages?: Record<string, string>; pending: boolean; path: string; onSubmit: () => void; onClose: () => void; children?: ReactNode; extra?: ReactNode };

function Sheet({ title, help, action, kind, error, known = [], messages, pending, path, onSubmit, onClose, children, extra }: SheetProps) {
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
			<Problem error={error} left={left} known={known} messages={{ ...messages, unauthenticated: "Tu sesión venció y el cambio no se guardó.", insufficient_user_authentication: "Pasó demasiado tiempo y el cambio no se guardó. Confirma que eres tú." }} />
			{children && <div className="mt-6 grid gap-4">{children}</div>}
			<div className="flex gap-3 pt-7 *:flex-1">
				<Button variant="soft" onClick={onClose}>
					Cancelar
				</Button>
				{lost ? (
					<Button onClick={() => signIn(path, isStale(error))}>Volver a entrar</Button>
				) : (
					<Button type="submit" variant={kind} disabled={pending || left > 0}>
						{action}
					</Button>
				)}
			</div>
			{extra}
		</form>
	);
}

const change = (account: OwnAccount, method: "POST" | "PUT" | "DELETE", path: string, body?: Record<string, unknown>) => request(method, `/accounts/me${path}`, { csrf: account.csrf_token, body });

const PROFILE = z.object({ given_name: filled("Escribe tu nombre."), family_name: filled("Escribe tus apellidos."), birth_date: filled("Elige tu fecha de nacimiento.") });
type ProfileValues = { given_name: string; family_name: string; birth_date: string; alias: string; phone: string };

function Profile({ account, onClose }: Body) {
	const { bind, check, errorOf, fail, getValues } = useStepForm<ProfileValues>({ given_name: account.given_name, family_name: account.family_name, birth_date: account.birth_date, alias: account.alias ?? "", phone: account.phone ?? "" });
	const save = useMutation({
		mutationFn: () => change(account, "PUT", "/profile", getValues()),
		onSuccess: () => onClose("Guardamos tus datos."),
		onError: (error) => {
			const failure = failureOf(error);
			if (failure.kind === "invalid") fail(failure.issues.map(({ field, rule }) => [field as keyof ProfileValues, fieldMessage(rule)]));
		},
	});
	return (
		<Sheet title="Edita tus datos" action="Guardar" error={save.error} known={["invalid"]} pending={save.isPending} path="/account" onSubmit={() => check(PROFILE) && save.mutate()} onClose={() => onClose()}>
			<Field label="Nombre" autoComplete="given-name" {...bind("given_name")} error={errorOf("given_name")} />
			<Field label="Apellidos" autoComplete="family-name" {...bind("family_name")} error={errorOf("family_name")} />
			<Field label="Fecha de nacimiento" type="date" autoComplete="bday" {...bind("birth_date")} error={errorOf("birth_date")} />
			<Field label="Alias (opcional)" autoComplete="nickname" autoCapitalize="none" {...bind("alias")} error={errorOf("alias")} />
			<Field label="Teléfono con indicativo (opcional)" type="tel" inputMode="tel" autoComplete="tel" {...bind("phone")} error={errorOf("phone")} />
		</Sheet>
	);
}

function Email({ account, onClose }: Body) {
	const { bind, check, errorOf, fail, getValues, setFocus, setValue } = useStepForm<{ email: string; code: string }>({ email: "", code: "" });
	const [sent, setSent] = useState(account.pending_email);
	const ask = useMutation({
		mutationFn: () => change(account, "POST", "/email", { email: getValues("email").trim() }),
		onSuccess: () => setSent(getValues("email").trim()),
		onError: (error) => {
			const failure = failureOf(error);
			if (failure.kind === "invalid") fail([["email", fieldMessage(failure.issues[0]?.rule ?? "")]]);
		},
	});
	const confirm = useMutation({
		mutationFn: () => change(account, "POST", "/email/confirm", { code: digitsOf(getValues("code")) }),
		onSuccess: () => onClose("Cambiamos el correo de tu cuenta."),
		onError: (error) => {
			if (codeOf(error) !== "invalid_code") return;
			setValue("code", "");
			fail([["code", "El código no es válido o venció. Revísalo o pide otro."]]);
		},
	});
	const again = useMutation({ mutationFn: () => change(account, "POST", "/email/resend") });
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
				title="Confirma tu correo nuevo"
				help={`Enviamos un código a ${sent}. Seguirás entrando con ${account.email} hasta que lo confirmes.`}
				action="Confirmar"
				error={confirm.error ?? again.error}
				known={["invalid_code"]}
				pending={confirm.isPending}
				path="/account/email"
				onSubmit={() => check(z.object({ code: codeRule })) && confirm.mutate()}
				onClose={() => onClose()}
				extra={
					<div className="-mx-2.5 mt-3 flex flex-wrap justify-between">
						<Button variant="quiet" disabled={again.isPending} onClick={() => again.mutate()}>
							Enviar otro código
						</Button>
						<Button variant="quiet" onClick={() => setSent(null)}>
							Usar otro correo
						</Button>
					</div>
				}
			>
				<CodeField {...bind("code")} error={errorOf("code")} />
			</Sheet>
		);
	}
	return (
		<Sheet
			title="Cambia tu correo"
			help={`Ahora usas ${account.email}. Seguirá activo hasta que confirmes el nuevo.`}
			action="Enviar código"
			error={ask.error ?? (taken ? confirm.error : null)}
			known={["invalid"]}
			messages={{ conflict: "No se pudo cambiar el correo; inténtalo con otro." }}
			pending={ask.isPending}
			path="/account/email"
			onSubmit={() => {
				confirm.reset();
				if (check(z.object({ email: emailRule }))) ask.mutate();
			}}
			onClose={() => onClose()}
		>
			<Field label="Correo nuevo" type="email" inputMode="email" autoComplete="email" autoCapitalize="none" spellCheck={false} {...bind("email")} error={errorOf("email")} />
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
			<a href={href} className={buttonClass("solid", "mt-7")}>
				{link}
			</a>
		)}
	</>
);

function Password({ account, onClose }: Body) {
	const { bind, check, control, errorOf, fail, getValues } = useStepForm<{ password: string }>({ password: "" });
	const save = useMutation({
		mutationFn: () => change(account, "PUT", "/password", { password: getValues("password") }),
		onError: (error) => {
			const failure = failureOf(error);
			if (failure.kind === "invalid") fail([["password", passwordMessage(failure.issues.map(({ rule }) => rule))]]);
		},
	});
	if (save.isSuccess) return <Ended title="Cambiaste tu contraseña" text="Estamos cerrando todas tus sesiones. Entra otra vez con la nueva." link="Iniciar sesión" href="/accounts/sign-in?target=/account" />;
	return (
		<Sheet title="Cambia tu contraseña" help="Se cerrarán todas tus sesiones, también esta." action="Cambiar contraseña" error={save.error} known={["invalid"]} pending={save.isPending} path="/account/password" onSubmit={() => check(z.object({ password: newPassword })) && save.mutate()} onClose={() => onClose()}>
			<div>
				<input type="email" autoComplete="username" value={account.email} readOnly tabIndex={-1} aria-hidden="true" className="sr-only" />
				<PasswordField label="Contraseña nueva" autoComplete="new-password" {...bind("password")} error={errorOf("password")} />
				<PasswordRules control={control} name="password" />
			</div>
		</Sheet>
	);
}

function Access({ account, onClose, clientId, application }: Body & { clientId: string; application: string }) {
	const retire = useMutation({ mutationFn: () => change(account, "DELETE", `/applications/${encodeURIComponent(clientId)}`), onSuccess: () => onClose(`${application} ya no tiene acceso a tu cuenta.`) });
	return <Sheet title={`¿Retirar el acceso de ${application}?`} help="Dejará de ver tus datos. Podrás volver a permitirlo cuando la uses." action="Retirar acceso" error={retire.error} pending={retire.isPending} path="/account" onSubmit={retire.mutate} onClose={() => onClose()} />;
}

function Deletion({ account, onClose, due }: Body & { due: string }) {
	const remove = useMutation({ mutationFn: () => change(account, "POST", "/deletion") });
	if (remove.isSuccess) return <Ended title="Tu cuenta se borrará" text={`Hasta el ${longDay(String(remove.data.due_at))} puedes recuperarla con el enlace que te enviamos por correo.`} />;
	return (
		<Sheet
			title="¿Borrar tu cuenta?"
			help={`Desde hoy no podrás entrar en las aplicaciones de Yimall. Hasta el ${longDay(due)} puedes recuperarla con el enlace que te enviaremos por correo. Después se eliminan tus datos.`}
			action="Borrar mi cuenta"
			kind="danger"
			error={remove.error}
			messages={{ conflict: "Un administrador no puede borrar su propia cuenta." }}
			pending={remove.isPending}
			path="/account/deletion"
			onSubmit={remove.mutate}
			onClose={() => onClose()}
		/>
	);
}
