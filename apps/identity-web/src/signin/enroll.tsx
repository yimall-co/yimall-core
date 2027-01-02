import { type FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import * as z from "zod/mini";
import { useStepForm } from "../lib/form";
import { code as codeRule, digitsOf } from "../lib/rules";
import { useSend } from "../lib/send";
import { Button } from "../ui/button";
import { CodeField } from "../ui/code-field";
import { Check } from "../ui/field";
import { codeOf, failureOf, Problem, useCooldown } from "../ui/problem";
import { Actions, type Direction, Step } from "../ui/stage";
import { Row, Rows, SessionLimit, type StepProps } from "./common";
import { readSessions, send, sendTo } from "./engine";
import { codeSent } from "./second-factor";

const digits = z.object({ code: codeRule });
type Qr = { side: number; path: string };

/** FR-023, FR-024: the engine gives the strokes and the browser draws them. */
function QrCode({ qr }: { qr: Qr }) {
	const { t } = useTranslation("signin");
	return (
		<svg viewBox={`0 0 ${qr.side} ${qr.side}`} role="img" aria-label={t("enroll.qr")} shapeRendering="crispEdges" className="mx-auto size-46 rounded-md bg-raised">
			<path d={qr.path} className="fill-primary" />
		</svg>
	);
}

export function Enroll({ id, direction, onDone, onExpired, onGone }: StepProps & { onDone: (codes: string[], location: unknown) => void; onExpired: () => void; onGone: () => void }) {
	const { t } = useTranslation(["signin", "common"]);
	const { bindDigits, check, errorOf, fail, getValues, setValue } = useStepForm<{ code: string }>({ code: "" });
	const over = (error: unknown): boolean => {
		const code = codeOf(error);
		if (code === "gone") onGone();
		else if (code === "login_expired") onExpired();
		else return false;
		return true;
	};
	const start = useSend({
		mutationFn: async (factor: "totp" | "email") => ({ factor, body: await sendTo(id, factor === "totp" ? "enrollment/totp" : "enrollment/email-code") }),
		onError: (error) => void over(error),
	});
	const confirm = useSend({
		mutationFn: () => sendTo(id, "enrollment", { factor: start.data?.factor, code: digitsOf(getValues("code")) }),
		onSuccess: (body) => onDone(Array.isArray(body.backup_codes) ? body.backup_codes.map(String) : [], body.location),
		onError: (error) => {
			if (over(error) || codeOf(error) !== "invalid_code") return;
			setValue("code", "");
			fail([["code", t("enroll.invalidCode")]]);
		},
	});
	const room = useSend({ mutationFn: (sid: string) => send("/authn/logout/confirm", { sid }), /* The engine ended this attempt when it found no room. */ onSuccess: onExpired });
	const left = useCooldown(confirm.error);
	const wait = useCooldown(start.error);

	const failure = confirm.error ? failureOf(confirm.error) : null;
	if (failure?.kind === "refused" && failure.code === "session_limit_reached") {
		return (
			<SessionLimit sessions={readSessions(failure.body.sessions)} pending={room.isPending} onPick={room.mutate} onBack={confirm.reset}>
				<Problem error={room.error} />
			</SessionLimit>
		);
	}
	if (!start.data) {
		return (
			<Step direction={direction} title={t("enroll.title")} help={t("enroll.help")}>
				<Problem error={start.error} left={wait} />
				<Rows>
					<Row disabled={start.isPending || wait > 0} onClick={() => start.mutate("totp")}>
						{t("enroll.withApp")}
					</Row>
					<Row disabled={start.isPending || wait > 0} onClick={() => start.mutate("email")}>
						{t("enroll.withEmail")}
					</Row>
				</Rows>
			</Step>
		);
	}
	const { factor, body } = start.data;
	const submit = (event: FormEvent) => {
		event.preventDefault();
		if (!confirm.isPending && !left && check(digits)) confirm.mutate();
	};
	return (
		<form className="flex flex-1 flex-col" noValidate onSubmit={submit}>
			<Step direction={1} title={t(factor === "totp" ? "enroll.scanTitle" : "enroll.emailTitle")} help={factor === "totp" ? t("enroll.scanHelp") : codeSent(body.expires_at)}>
				<Problem error={confirm.error} left={left} known={["invalid_code"]} />
				{factor === "totp" && (
					<div className="mt-4">
						{body.qr ? <QrCode qr={body.qr as Qr} /> : null}
						<p className="mt-2 text-center text-sm text-secondary">
							{t("enroll.key")}
							<code className="mt-1 block font-mono font-semibold text-primary wrap-anywhere">{String(body.secret).replace(/(.{4})(?=.)/g, "$1 ")}</code>
						</p>
					</div>
				)}
				<div className="mt-5">
					<CodeField {...bindDigits("code")} error={errorOf("code")} />
				</div>
				<Actions>
					<Button
						variant="soft"
						data-narrow=""
						onClick={() => {
							start.reset();
							if (!left) confirm.reset();
						}}
					>
						{t("common:actions.back")}
					</Button>
					<Button type="submit" disabled={confirm.isPending || left > 0}>
						{t("common:actions.confirm")}
					</Button>
				</Actions>
			</Step>
		</form>
	);
}

/** FR-025: shown once, and the flow goes on only when they are kept. */
export function BackupCodes({ codes, direction, onDone }: { codes: string[]; direction: Direction; onDone: () => void }) {
	const [kept, setKept] = useState(false);
	const { t } = useTranslation(["signin", "common"]);
	const [copied, setCopied] = useState<boolean>();
	const copy = () => navigator.clipboard.writeText(codes.join("\n")).then(() => setCopied(true), () => setCopied(false));
	return (
		<Step direction={direction} title={t("backup.title")} help={t("backup.help")}>
			<ul className="mt-5 grid grid-cols-2 gap-x-4 gap-y-1.5 rounded-md bg-neutral p-4 font-mono font-semibold">
				{codes.map((code) => (
					<li key={code}>{code}</li>
				))}
			</ul>
			<div className="mt-3 flex items-center gap-3">
				<Button variant="quiet" className="-ml-2.5" onClick={() => void copy()}>
					{t("backup.copy")}
				</Button>
				<span role="status" className="text-sm font-semibold text-success">
					{copied === true && t("backup.copied")}
					{copied === false && t("backup.notCopied")}
				</span>
			</div>
			<Check checked={kept} onChange={(event) => setKept(event.target.checked)}>
				{t("backup.kept")}
			</Check>
			<Actions>
				<Button disabled={!kept} onClick={onDone}>
					{t("common:actions.continue")}
				</Button>
			</Actions>
		</Step>
	);
}
