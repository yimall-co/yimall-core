import { ArrowRight } from "lucide-react";
import { useLocale, useTranslations } from "next-intl";
import { Bridge, Flow } from "components/ui/bridge";
import { Leaf } from "components/ui/leaf";
import { PIECES } from "components/ui/logo/shapes";
import { section } from "components/ui/section";
import { display, lead, title } from "components/ui/typography";
import { cn } from "lib/cn";
import { SERVICE_IDS } from "lib/content/services";
import type { Locale } from "lib/i18n/constants";
import { pathFor } from "lib/i18n/routes";
import { BentoCell } from "./bento-cell";
import { Demo } from "./demos";

/** Layout of the grid, chosen by each composition. The first cell leads. */
export type ServicesLayout = { grid: string; leading: string; leadingTitle: string; demo?: string };

const GLOW_ON_PURPLE = "text-neutral shadow-none [--glow:color-mix(in_srgb,var(--color-on-primary-muted)_20%,transparent)]";
// Brand cells keep their purples in both themes; the white one turns purple too.
const SKIN = [
	cn("bg-primary dark:inset-ring dark:inset-ring-outline/40", GLOW_ON_PURPLE),
	cn("bg-secondary", GLOW_ON_PURPLE),
	"[--glow:var(--color-outline-subtle)] dark:bg-secondary/45 dark:text-neutral dark:inset-ring dark:inset-ring-outline/40 dark:[--glow:color-mix(in_srgb,var(--color-on-primary-muted)_20%,transparent)]",
];
/** The leading cell takes the shape of the distinctive element. */
const LEADING_SHAPE = "rounded-[40px_0_40px_0] px-6 py-8 sm:rounded-[64px_0_64px_0] sm:p-10";

export function Services({ layout }: { layout: ServicesLayout }) {
	const t = useTranslations("services");
	const locale = useLocale() as Locale;

	return (
		<>
		<Bridge />
		<section id="servicios" className={cn(section, "isolate")}>
			<Flow />
			<h2 className={display}>{t("title")}</h2>
			<p className={cn(lead, "mt-5")}>{t("lead")}</p>
			<div className={cn("mt-10 grid gap-4 sm:gap-6", layout.grid)}>
				{SERVICE_IDS.map((id, i) => {
					const name = t(`items.${id}.name`);
					const leading = i === 0;
					return (
						<BentoCell
							key={id}
							id={id}
							href={pathFor(`service:${id}`, locale)}
							mesh={leading}
							className={leading ? layout.leading : undefined}
							cellClassName={cn(SKIN[i], leading ? LEADING_SHAPE : "rounded-lg p-6")}
						>
							{leading && (
								<svg className="pointer-events-none absolute -right-[14%] -bottom-[14%] z-0 h-[62%] fill-secondary sm:-right-[8%] sm:h-[78%]" viewBox={PIECES[id].viewBox} aria-hidden="true">
									<path d={PIECES[id].d} />
								</svg>
							)}
							<div className="relative z-1">
								<span className="mb-3 block text-sm font-semibold">{t(`items.${id}.verb`)}</span>
								<h3 className={cn(title, leading && layout.leadingTitle, "leading-tight")}>{name}</h3>
								<p className="mt-2 max-w-[24em]">{t(`items.${id}.text`)}</p>
								<ul className="mt-4 grid gap-1.5 text-[15px] font-medium">
									{(t.raw(`items.${id}.deliverables`) as string[]).map((item) => (
										<li key={item} className="flex items-center gap-2.5 before:size-2 before:flex-none before:rounded-[30%_0_30%_0] before:bg-current">
											{item}
										</li>
									))}
								</ul>
							</div>
							<Demo service={id} className={cn("relative z-1 mt-7", leading ? "mt-auto" : layout.demo)} />
							<span className="relative z-1 mt-auto flex items-center gap-3 pt-6 font-semibold">
								<Leaf className={cn("size-10", i === 2 && "bg-primary text-neutral dark:bg-neutral dark:text-primary")}>
									<ArrowRight aria-hidden size={18} />
								</Leaf>
								{t("see", { name: name.toLowerCase() })}
							</span>
						</BentoCell>
					);
				})}
			</div>
		</section>
		</>
	);
}
