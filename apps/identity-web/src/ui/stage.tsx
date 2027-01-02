import { type ReactNode, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "./cn";
import { useLiquid } from "./liquid";
import { Logo } from "./logo";
import { Element } from "./symbol";
import { ThemeSelect } from "./theme-select";

/** The frame of every step: glass over the mesh, and a white card for what is typed or decided. */
export function Stage({ art, note, children }: { art: ReactNode; note: string; children: ReactNode }) {
	const [frame, filter] = useLiquid<HTMLDivElement>();
	return (
		<main className="mesh grid min-h-dvh overflow-hidden desk:place-items-center desk:p-6">
			<Element className="absolute bottom-[max(-90px,calc(50%-400px))] left-1/2 -z-1 hidden w-155 -translate-x-[58%] fill-outline opacity-35 desk:block dark:opacity-55" />
			{filter}
			<div ref={frame} className="glass frameless grid w-full max-w-270 grid-rows-[auto_1fr] rounded-[36px] desk:grid-cols-[minmax(0,1fr)_minmax(0,480px)] desk:grid-rows-1 desk:p-4">
				<div className="relative flex items-center justify-between gap-2 p-5 desk:min-h-150 desk:flex-col desk:items-start desk:p-6">
					<Logo className="w-35 desk:w-45" />
					{art}
					<ThemeSelect className="desk:absolute desk:top-6 desk:right-6" />
					<p className="hidden max-w-[26em] text-sm font-medium desk:block">{note}</p>
				</div>
				<div className="flex flex-col rounded-t-xl bg-raised px-5 pt-7 pb-[calc(24px+env(safe-area-inset-bottom))] text-primary scheme-light desk:min-h-150 desk:rounded-lg desk:p-10">{children}</div>
			</div>
		</main>
	);
}

export type Direction = 0 | 1 | -1;

/**
 * One step. When it replaces another, its first field or its title receives
 * the focus; on load the focus does not move (FR-058).
 */
export function Step({ title, help, before, direction, children }: { title: string; help?: ReactNode; before?: ReactNode; direction: Direction; children?: ReactNode }) {
	const view = useRef<HTMLDivElement>(null);
	const { t } = useTranslation();
	useEffect(() => {
		document.title = t("documentTitle", { title });
	}, [t, title]);
	useEffect(() => {
		if (!direction) return;
		const target = [...(view.current?.querySelectorAll<HTMLElement>("[data-field]") ?? [])].find((field) => !field.closest("[inert], [aria-hidden=true]"));
		(target ?? view.current?.querySelector("h1"))?.focus({ preventScroll: true });
	}, [direction]);
	return (
		<div ref={view} className={cn("flex flex-1 flex-col", direction === 1 && "animate-forward", direction === -1 && "animate-back")}>
			{before}
			<h1 tabIndex={-1} className={cn("text-[clamp(28px,3.4vw,36px)] font-extrabold leading-[1.1] tracking-[-0.02em] text-balance wrap-anywhere outline-none", Boolean(before) && "mt-8")}>
				{title}
			</h1>
			{help && <div className="mt-3 text-secondary">{help}</div>}
			{children}
		</div>
	);
}

/** «Paso 2 de 5», as text and as bars (FR-068). */
export function Progress({ step, total }: { step: number; total: number }) {
	const { t } = useTranslation();
	return (
		<div>
			<p className="text-sm font-semibold">{t("progress", { step, total })}</p>
			<div className="mt-3 flex max-w-55 gap-1.5" aria-hidden="true">
				{Array.from({ length: total }, (_, i) => (
					<i key={i} className={cn("h-1.5 flex-1 rounded-full transition-colors duration-(--duration-transition)", i < step ? "bg-primary" : "bg-outline-subtle")} />
				))}
			</div>
		</div>
	);
}

/** On a phone, one under the other at full width and the main one first (FR-078). */
export const Actions = ({ children, className }: { children: ReactNode; className?: string }) => (
	<div className={cn("flex flex-col-reverse gap-3 *:w-full sm:flex-row sm:items-center sm:*:w-auto sm:*:flex-1 sm:*:data-narrow:flex-none", className ?? "mt-auto pt-8")}>{children}</div>
);
export const Links = ({ children }: { children: ReactNode }) => <div className="-mx-2.5 mt-3 flex flex-wrap justify-between gap-x-4">{children}</div>;
