import { useEffect, useState } from "react";
import { ApiError, type Failure } from "../lib/api";
import { Alert } from "./field";

export const failureOf = (error: unknown): Failure => (error instanceof ApiError ? error.failure : { kind: "unavailable" });

/** The code of a refusal, or the kind of any other failure. */
export const codeOf = (error: unknown): string | null => {
	if (!error) return null;
	const failure = failureOf(error);
	return failure.kind === "refused" ? failure.code : failure.kind;
};

/** Seconds left of a limit; zero when it can be tried again (FR-008). */
export function useCooldown(error: unknown): number {
	const [left, setLeft] = useState(0);
	useEffect(() => {
		const failure = error ? failureOf(error) : null;
		if (failure?.kind !== "limited") return setLeft(0);
		const until = Date.now() + failure.retryAfterSecs * 1000;
		const tick = () => setLeft(Math.max(0, Math.ceil((until - Date.now()) / 1000)));
		tick();
		const timer = setInterval(tick, 1000);
		return () => clearInterval(timer);
	}, [error]);
	return left;
}

const clock = (secs: number) => `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`;

const COMMON: Record<string, string> = {
	unavailable: "No pudimos conectar con Yimall. Inténtalo de nuevo.",
	csrf: "Tu navegador perdió la sesión de esta página. Vuelve a intentarlo.",
	code_not_sent: "No pudimos enviar el correo. Inténtalo de nuevo o usa otra opción.",
	account_disabled: "Esta cuenta está desactivada.",
};

/** The message of a failure that belongs to no field. `known` are those a field already shows. */
export function Problem({ error, left = 0, known = [], messages = {}, className = "mt-6" }: { error: unknown; left?: number; known?: string[]; messages?: Record<string, string>; className?: string }) {
	const code = codeOf(error);
	let text: string | undefined;
	if (code && !known.includes(code)) {
		if (code === "limited") {
			const sends = (failureOf(error) as { code?: string }).code === "too_many_codes";
			if (left) text = `${sends ? "Ya enviamos 3 códigos." : "Demasiados intentos."} Podrás volver a intentarlo en ${clock(left)}.`;
		} else text = messages[code] ?? COMMON[code] ?? "No pudimos completar la acción. Inténtalo de nuevo.";
	}
	return <Alert className={text ? className : undefined}>{text}</Alert>;
}
