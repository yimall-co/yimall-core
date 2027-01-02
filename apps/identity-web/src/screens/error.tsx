import { useTranslation } from "react-i18next";
import { Button } from "../ui/button";
import { Actions, type Direction, Stage, Step } from "../ui/stage";
import { BuildSymbol } from "../ui/symbol";

export const art = (progress: number, done = false) => <BuildSymbol progress={progress} done={done} className="h-21 w-18.5 desk:my-auto desk:h-95 desk:w-full" />;

/** The end of a flow that cannot go on (FR-004, FR-010), or one that can be tried again (FR-005). */
export function ErrorScreen({ correlationId, retry, direction = 0 }: { correlationId?: string; retry?: () => void; direction?: Direction }) {
	const { t } = useTranslation();
	return (
		<Stage art={art(0)} note={t("note")}>
			<Step
				direction={direction}
				title={t(retry ? "error.offline.title" : "error.over.title")}
				help={t(retry ? "error.offline.help" : "error.over.help")}
			>
				{correlationId && (
					<p className="mt-4 text-sm text-secondary">
						{t("error.correlationId")} <code className="font-mono">{correlationId}</code>
					</p>
				)}
				{retry && (
					<Actions>
						<Button onClick={retry}>{t("actions.retry")}</Button>
					</Actions>
				)}
			</Step>
		</Stage>
	);
}

/** While the engine says what to show. Announced, and never a flash of text. */
export function Loading() {
	const { t } = useTranslation();
	return (
		<Stage art={art(0)} note={t("note")}>
			<p role="status" className="sr-only">
				{t("loading")}
			</p>
		</Stage>
	);
}
