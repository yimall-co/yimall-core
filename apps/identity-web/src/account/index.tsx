import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import { longDate } from "../lib/rules";
import { ErrorScreen, Loading } from "../screens/error";
import { buttonClass } from "../ui/button";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { useLiquid } from "../ui/liquid";
import { Logo } from "../ui/logo";
import { Element } from "../ui/symbol";
import { type Change, ChangeDialog } from "./changes";
import { type Application, isSignedOut, longDay, readAccount, signIn } from "./engine";

const CHANGES: Record<string, Change> = { "/account/email": { name: "email" }, "/account/password": { name: "password" }, "/account/deletion": { name: "deletion" } };
const cell = "flex flex-col rounded-lg bg-raised p-6 text-primary shadow-soft scheme-light";
const title = "text-xl leading-[1.3] font-semibold";

function Cell({ id, name, text, className, children }: { id: string; name: string; text: string; className: string; children: React.ReactNode }) {
	return (
		<section aria-labelledby={id} className={cn(cell, className)}>
			<h2 id={id} className={title}>
				{name}
			</h2>
			<p className="mt-1.5 text-sm text-secondary wrap-anywhere">{text}</p>
			{children}
		</section>
	);
}

const Datum = ({ label, value }: { label: string; value: string }) => (
	<div>
		<dt className="text-[13px] text-on-primary-muted">{label}</dt>
		<dd className="font-semibold wrap-anywhere">{value}</dd>
	</div>
);

/** «Mi cuenta», as a bento: who the person is leads, and each other cell has one action. */
export function Account() {
	const account = useQuery({ queryKey: ["account"], queryFn: readAccount });
	const { pathname } = useLocation();
	const navigate = useNavigate();
	const [local, setLocal] = useState<Change>();
	const [done, setDone] = useState("");
	const [bar, filter] = useLiquid<HTMLElement>();
	const signedOut = isSignedOut(account.error);

	useEffect(() => {
		document.title = "Mi cuenta · Yimall";
	}, []);
	useEffect(() => {
		if (signedOut) signIn(pathname);
	}, [signedOut, pathname]);

	if (account.isPending || signedOut) return <Loading />;
	if (account.error && !account.data) return <ErrorScreen retry={() => void account.refetch()} />;
	const own = account.data;
	if (!own) return <Loading />;
	const change = local ?? CHANGES[pathname];
	const close = (message = "") => {
		setLocal(undefined);
		setDone(message);
		if (pathname !== "/account") void navigate("/account");
		// Also after a cancel: a change of e-mail may be waiting for its code.
		void account.refetch();
	};
	const open = (next: Change) => {
		setDone("");
		setLocal(next);
	};
	const soft = (className = "") => buttonClass("soft", cn("mt-5 self-start min-h-11! px-4.5!", className));
	const name = (app: Application) => app.name?.trim() || app.client_id;
	const applications = own.applications;
	return (
		<>
			{filter}
			<header ref={bar} className="glass fixed inset-x-3 top-3 z-10 mx-auto flex min-h-16 max-w-280 items-center justify-between rounded-full py-2 pr-2.5 pl-5.5 sm:inset-x-6 sm:top-5">
				<Logo className="w-26" />
				<a href="/signin/logout" className={buttonClass("quiet", "px-4! text-ink! hover:bg-ink/12!")}>
					Cerrar sesión
				</a>
			</header>
			<main className="mx-auto max-w-292 px-4 pt-25 pb-16 sm:px-6 sm:pt-28">
				<p role="status" className={cn(done && "mb-4 rounded-full bg-raised px-5 py-3 text-sm font-semibold text-success shadow-soft")}>
					{done}
				</p>
				<div className="grid gap-4 desk:grid-cols-12 desk:gap-5">
					<section aria-labelledby="hello" className="scope-dark mesh flex flex-col overflow-hidden rounded-[40px_0] px-6 py-7 text-ink desk:col-span-6 desk:row-span-2 desk:rounded-[64px_0] desk:p-9">
						<Element className="absolute -right-17 -bottom-27 -z-1 w-75 fill-neutral opacity-10" />
						<h1 id="hello" className="text-[clamp(36px,4.6vw,56px)] leading-[1.02] font-extrabold tracking-[-0.02em] text-balance wrap-anywhere">
							Hola, {own.given_name.split(" ")[0]}
						</h1>
						<dl className="my-7 grid grid-cols-2 gap-x-5 gap-y-4">
							<Datum label="Nombre" value={`${own.given_name} ${own.family_name}`} />
							<Datum label="Alias" value={own.alias ?? "Sin alias"} />
							<Datum label="Nacimiento" value={longDate(own.birth_date)} />
							<Datum label="Teléfono" value={own.phone ?? "Sin teléfono"} />
						</dl>
						<Button variant="soft" className="mt-auto self-start px-4.5!" onClick={() => open({ name: "profile" })}>
							Editar mis datos
						</Button>
					</section>
					<Cell id="email" name="Correo" text={own.email} className="desk:col-span-3 desk:min-h-55">
						{own.pending_email && <p className="mt-2 text-sm font-semibold wrap-anywhere">Falta confirmar {own.pending_email}</p>}
						<Link to="/account/email" className={soft("desk:mt-auto!")}>
							{own.pending_email ? "Continuar" : "Cambiar"}
							<span className="sr-only"> el correo</span>
						</Link>
					</Cell>
					<Cell id="password" name="Contraseña" text="Al cambiarla se cierran todas tus sesiones." className="desk:col-span-3 desk:min-h-55">
						<Link to="/account/password" className={soft("desk:mt-auto!")}>
							Cambiar<span className="sr-only"> la contraseña</span>
						</Link>
					</Cell>
					<Cell
						id="applications"
						name="Aplicaciones con acceso"
						text={!applications ? "No podemos consultarlas ahora. Inténtalo más tarde." : applications.items.length ? "Pueden ver los datos que les permitiste." : "Ninguna aplicación tiene acceso a tu cuenta."}
						className="desk:col-span-6"
					>
						<ul>
							{applications?.items.map((app) => (
								<li key={app.client_id} className="mt-4 flex items-center gap-3.5">
									<span aria-hidden="true" className="grid size-11 flex-none place-items-center rounded-[30%_0] bg-secondary text-lg font-extrabold text-neutral">
										{name(app).slice(0, 1).toUpperCase()}
									</span>
									<div className="min-w-0 flex-1">
										<p className="font-semibold wrap-anywhere">{name(app)}</p>
										<p className="text-sm text-secondary">Desde el {longDay(app.since)}</p>
										<details className="text-sm text-secondary">
											<summary className="cursor-pointer font-semibold">Qué puede ver</summary>
											<ul className="mt-1 list-disc pl-5">
												{app.permissions.map((permission) => (
													<li key={permission}>{permission}</li>
												))}
											</ul>
										</details>
									</div>
									<Button variant="quiet" aria-label={`Retirar el acceso de ${name(app)}`} onClick={() => open({ name: "access", clientId: app.client_id, application: name(app) })}>
										Retirar
									</Button>
								</li>
							))}
						</ul>
						{applications?.has_more && <p className="mt-3 text-sm text-secondary">Se muestran las 100 más recientes.</p>}
					</Cell>
					<section aria-labelledby="delete" className={cn(cell, "flex-row! flex-wrap items-center justify-between gap-5 desk:col-span-12")}>
						<div>
							<h2 id="delete" className={title}>
								Borrar la cuenta
							</h2>
							<p className="mt-1.5 text-sm text-secondary">Tendrás 30 días para arrepentirte.</p>
						</div>
						<Link to="/account/deletion" className={soft("mt-0! self-center")}>
							Borrar mi cuenta
						</Link>
					</section>
				</div>
			</main>
			{change && <ChangeDialog key={change.name} change={change} account={own} onClose={close} />}
		</>
	);
}
