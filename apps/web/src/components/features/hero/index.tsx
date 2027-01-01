import { ArrowDown } from "lucide-react";
import { useTranslations } from "next-intl";
import { button } from "components/ui/button";
import { Leaf } from "components/ui/leaf";
import { section } from "components/ui/section";
import { lead } from "components/ui/typography";
import { cn } from "lib/cn";
import { HeroScene } from "./hero-scene-loader";
import { SymbolArt } from "./symbol-art";

/** Placement of each part, chosen by the composition. */
export type HeroLayout = { root: string; copy?: string; heading: string; lead?: string; art: string };

export function Hero({ hasWork, layout }: { hasWork: boolean; layout: HeroLayout }) {
	const t = useTranslations();
	return (
		<section data-hero className={cn(section, "mesh", layout.root)}>
			<div className={layout.copy}>
				{/* The size comes first: tailwind-merge drops a `leading-*` that precedes it. */}
				<h1 className={cn("font-extrabold tracking-[-0.03em] text-balance", layout.heading, "leading-none")}>
					{(t.raw("hero.title") as string[]).map((line) => (
						<span key={line} data-intro className="block">
							{line}{" "}
						</span>
					))}
				</h1>
				<p data-intro className={cn(lead, "mt-6 mb-8", layout.lead)}>
					{t("hero.lead")}
				</p>
				<div data-intro className="flex flex-wrap items-center gap-x-5 gap-y-3">
					<a className={button({ variant: "accent" })} data-accent href="#contacto">
						{t("cta")}
					</a>
					<a className={button({ variant: "soft", trailing: true })} href={hasWork ? "#trabajo" : "#servicios"}>
						{hasWork ? t("hero.seeWork") : t("hero.seeServices")}
						<Leaf>
							<ArrowDown aria-hidden size={18} />
						</Leaf>
					</a>
				</div>
			</div>
			<div data-intro data-hero-art className={cn("group/art relative", layout.art)}>
				<SymbolArt label={t("hero.art")} />
				<HeroScene />
			</div>
		</section>
	);
}
