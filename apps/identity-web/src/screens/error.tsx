import { Button } from "../ui/button";
import { Actions, type Direction, Stage, Step } from "../ui/stage";
import { BuildSymbol } from "../ui/symbol";

export const art = (progress: number, done = false) => <BuildSymbol progress={progress} done={done} className="h-21 w-18.5 desk:my-auto desk:h-95 desk:w-full" />;

/** The end of a flow that cannot go on (FR-004, FR-010), or one that can be tried again (FR-005). */
export function ErrorScreen({ correlationId, retry, direction = 0 }: { correlationId?: string; retry?: () => void; direction?: Direction }) {
	return (
		<Stage art={art(0)} note="Una sola cuenta para todos los productos de Yimall.">
			<Step
				direction={direction}
				title={retry ? "No pudimos conectar" : "No se puede continuar"}
				help={retry ? "Revisa tu conexión e inténtalo de nuevo." : "La solicitud venció o ya no está disponible. Vuelve a la aplicación e inténtalo de nuevo."}
			>
				{correlationId && (
					<p className="mt-4 text-sm text-secondary">
						Identificador: <code className="font-mono">{correlationId}</code>
					</p>
				)}
				{retry && (
					<Actions>
						<Button onClick={retry}>Reintentar</Button>
					</Actions>
				)}
			</Step>
		</Stage>
	);
}

/** While the engine says what to show. Announced, and never a flash of text. */
export function Loading() {
	return (
		<Stage art={art(0)} note="Una sola cuenta para todos los productos de Yimall.">
			<p role="status" className="sr-only">
				Cargando
			</p>
		</Stage>
	);
}
