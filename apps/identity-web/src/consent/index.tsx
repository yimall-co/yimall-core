import "../i18n/consent";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useParams } from "react-router";
import { request } from "../lib/api";
import { useSend } from "../lib/send";
import { ErrorScreen, Loading } from "../screens/error";
import { follow } from "../signin/engine";
import { Button, buttonClass } from "../ui/button";
import { codeOf, failureOf, Problem } from "../ui/problem";
import { Actions, Links, Stage, Step } from "../ui/stage";
import { Isotype } from "../ui/symbol";

type Client = { name: string; logo_uri: string | null; client_uri: string | null; policy_uri: string | null; tos_uri: string | null };
type Asked = { action: "consent"; csrf_token: string; shown_to: string; client: Client; permissions: string[] };
type Answer = Asked | { action: "return_to_authorization"; location: string };

const tile = "absolute grid size-13.5 place-items-center overflow-hidden rounded-[30%_0] shadow-soft desk:size-33";

/** The logo is on the server of the application: only its own page may load it (FR-040). */
function Logo({ client }: { client: Client }) {
	const [broken, setBroken] = useState(false);
	const { t } = useTranslation("consent");
	return (
		<div className="relative h-19.5 w-26 desk:my-auto desk:h-48 desk:w-63 desk:self-center">
			<div className={`${tile} top-0 left-0 bg-raised text-2xl font-extrabold text-primary desk:text-5xl`}>
				{client.logo_uri && !broken ? <img src={client.logo_uri} alt={t("logo", { name: client.name })} referrerPolicy="no-referrer" className="size-full object-contain p-2 desk:p-5" onError={() => setBroken(true)} /> : <span aria-hidden="true">{client.name.slice(0, 1).toUpperCase()}</span>}
			</div>
			<div className={`${tile} right-0 bottom-0 bg-ink`}>
				<Isotype className="h-1/2 fill-canvas" />
			</div>
		</div>
	);
}

function ClientLink({ href, to }: { href: string | null; to: "client" | "policy" | "terms" }) {
	const { t } = useTranslation("consent");
	return (
		href && (
			<a href={href} target="_blank" rel="noopener noreferrer" className={buttonClass("quiet")}>
				{t(`links.${to}`)}
				<span className="sr-only"> {t("newTab")}</span>
			</a>
		)
	);
}

export function Consent() {
	const { t } = useTranslation(["consent", "common"]);
	const { id = "" } = useParams();
	const path = `/consent/interactions/${encodeURIComponent(id)}`;
	const [left, setLeft] = useState<"leaving" | "broken">();
	const leave = (location: unknown) => setLeft(follow(location) ? "leaving" : "broken");
	const asked = useQuery({
		queryKey: ["consent", id],
		queryFn: async () => {
			const answer = (await request("GET", path)) as Answer;
			if (answer.action === "return_to_authorization") leave(answer.location);
			return answer;
		},
	});
	const decide = useSend({
		mutationFn: ({ csrf_token, shown_to, decision }: { csrf_token: string; shown_to: string; decision: "accept" | "reject" }) => request("POST", path, { csrf: csrf_token, body: { decision, shown_to } }),
		onSuccess: (body) => leave(body.location),
		// Its token is read with the request.
		onError: (error) => codeOf(error) === "csrf" && void asked.refetch(),
	});

	if (asked.isPending) return <Loading />;
	// FR-043: whatever the cause, the same screen.
	const over = [asked.error, decide.error].map((error) => (error ? failureOf(error) : null)).find((failure) => failure && !["unavailable", "csrf"].includes(failure.kind));
	if (over || left === "broken") return <ErrorScreen direction={1} correlationId={over && "correlationId" in over ? over.correlationId : undefined} />;
	if (asked.error) {
		const failure = failureOf(asked.error);
		return <ErrorScreen correlationId={"correlationId" in failure ? failure.correlationId : undefined} retry={() => void asked.refetch()} />;
	}
	const view = asked.data;
	if (view.action !== "consent") return <Loading />;
	const { client, permissions, csrf_token, shown_to } = view;
	const answer = (decision: "accept" | "reject") => decide.mutate({ csrf_token, shown_to, decision });
	const busy = decide.isPending || left === "leaving";
	return (
		<Stage art={<Logo client={client} />} note={t("note")}>
			<Step direction={0} title={t("title", { name: client.name })} help={t("help")}>
				<Problem error={decide.error} />
				<ul className="mt-5">
					{permissions.map((text) => (
						<li key={text} className="flex gap-3 border-t border-outline-subtle py-3.5">
							<span aria-hidden="true" className="mt-1.5 size-3.5 flex-none rounded-[30%_0] bg-outline" />
							<span className="first-letter:uppercase">{text}</span>
						</li>
					))}
				</ul>
				<Actions>
					<Button variant="soft" disabled={busy} onClick={() => answer("reject")}>
						{t("common:actions.cancel")}
					</Button>
					<Button disabled={busy} onClick={() => answer("accept")}>
						{t("allow")}
					</Button>
				</Actions>
				<Links>
					<ClientLink href={client.client_uri} to="client" />
					<ClientLink href={client.policy_uri} to="policy" />
					<ClientLink href={client.tos_uri} to="terms" />
				</Links>
			</Step>
		</Stage>
	);
}
