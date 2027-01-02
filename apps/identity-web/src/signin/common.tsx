import { useWatch, type Control, type FieldValues, type Path } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { PASSWORD_RULES } from "../lib/rules";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Actions, type Direction, Step } from "../ui/stage";
import type { OpenSession } from "./engine";

/** The rules, marked while typing. The engine has the last word. */
export function PasswordRules<T extends FieldValues>({ control, name }: { control: Control<T>; name: Path<T> }) {
	const { t } = useTranslation();
	const value = String(useWatch({ control, name }) ?? "");
	return (
		<ul className="mt-4 grid gap-x-3 gap-y-2 text-sm min-[400px]:grid-cols-2">
			{PASSWORD_RULES.map(([rule, met]) => {
				const ok = met(value);
				return (
					<li key={rule} className={cn("flex items-center gap-2", ok ? "font-semibold text-success" : "text-secondary")}>
						<span aria-hidden="true" className={cn("size-4 flex-none rounded-[30%_0] border", ok ? "border-success bg-success" : "border-outline")} />
						{t(`password.rules.${rule}`)}
						{ok && <span className="sr-only">: {t("password.met")}</span>}
					</li>
				);
			})}
		</ul>
	);
}

/** «ana@example.com · Cambiar», over the password. */
export function Chip({ text, onChange }: { text: string; onChange: () => void }) {
	const { t } = useTranslation();
	return (
		<div className="flex min-h-11 max-w-full items-center gap-1 self-start rounded-full bg-neutral pr-1.5 pl-4 text-sm font-semibold">
			<span className="truncate">{text}</span>
			<Button variant="quiet" className="flex-none" onClick={onChange}>
				{t("actions.change")}
			</Button>
		</div>
	);
}

export const Rows = ({ children }: { children: React.ReactNode }) => <div className="mt-6 grid gap-3">{children}</div>;
export const Row = (props: React.ComponentProps<"button">) => (
	<button type="button" {...props} className="flex min-h-14 items-center truncate rounded-md border border-outline px-4 text-left font-semibold transition-[transform,background-color] duration-(--duration-feedback) ease-out hover:bg-neutral active:scale-97 motion-reduce:active:scale-100 disabled:opacity-60" />
);

/** FR-016: which session to close to make room. */
export function SessionLimit({ sessions, pending, onPick, onBack, children }: { sessions: OpenSession[]; pending: boolean; onPick: (sid: string) => void; onBack: () => void; children?: React.ReactNode }) {
	const { t } = useTranslation(["signin", "common"]);
	return (
		<Step direction={1} title={t("sessionLimit.title")} help={t("sessionLimit.help")}>
			{children}
			<Rows>
				{sessions.map(({ sid, email }) => (
					<Row key={sid} disabled={pending} aria-label={t("closeSessionOf", { email })} onClick={() => onPick(sid)}>
						{email}
					</Row>
				))}
			</Rows>
			<Actions>
				<Button variant="soft" onClick={onBack}>
					{t("common:actions.back")}
				</Button>
			</Actions>
		</Step>
	);
}

export type StepProps = { id: string; direction: Direction };
