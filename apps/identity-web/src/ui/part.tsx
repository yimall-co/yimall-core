import { useQuery } from "@tanstack/react-query";
import type { ComponentType } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "./button";
import { Actions, Step } from "./stage";

/**
 * A step downloaded when it is reached, so that the first screen stays light
 * (NFR-004). Unlike `lazy`, a download that fails can be asked again.
 */
export function part<P extends object>(name: string, load: () => Promise<ComponentType<P>>) {
	return function Part(props: P) {
		const { t } = useTranslation();
		const { data, error, isFetching, refetch } = useQuery({ queryKey: ["part", name], queryFn: async () => ({ Loaded: await load() }), gcTime: Number.POSITIVE_INFINITY });
		if (data) return <data.Loaded {...props} />;
		if (!error) return <p role="status" className="sr-only">{t("loading")}</p>;
		return (
			<Step direction={1} title={t("error.offline.title")} help={t("error.offline.help")}>
				<Actions>
					<Button disabled={isFetching} onClick={() => void refetch()}>
						{t("actions.retry")}
					</Button>
				</Actions>
			</Step>
		);
	};
}
