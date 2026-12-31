import { ArrowRight } from "lucide-react";
import Link from "next/link";
import { PIECES } from "@/components/brand/shapes";
import { fill, type Dictionary } from "@/content";
import type { Locale } from "@/content/locales";
import { pathFor } from "@/content/routes";
import { SERVICE_IDS } from "@/content/services";
import { CellEffects } from "@/features/preferences/cell-effects";
import { cn } from "@/lib/cn";
import { Demo } from "./demos";

export function Services({ t, locale }: { t: Dictionary; locale: Locale }) {
	return (
		<section id="servicios" className="section">
			<h2 className="display">{t.services.title}</h2>
			<p className="lead mt-5">{t.services.lead}</p>
			<div className="bento services">
				{SERVICE_IDS.map((id, i) => {
					const service = t.services.items[id];
					return (
						<Link key={id} className={cn("cell", ["lead-cell", "med", ""][i])} href={pathFor(`service:${id}`, locale)}>
							{i === 0 && (
								<>
									<span className="drift" aria-hidden="true" />
									<svg className="piece" viewBox={PIECES[id].viewBox} aria-hidden="true">
										<path d={PIECES[id].d} />
									</svg>
								</>
							)}
							<span className="light" aria-hidden="true" />
							<div>
								<span className="mb-3 block text-sm font-semibold">{service.verb}</span>
								<h3 className="title">{service.name}</h3>
								<p>{service.text}</p>
								<ul className="gets">
									{service.deliverables.map((item) => (
										<li key={item}>{item}</li>
									))}
								</ul>
							</div>
							<Demo service={id} />
							<span className="go">
								<span className="leaf">
									<ArrowRight aria-hidden size={18} />
								</span>
								{fill(t.services.see, { name: service.name.toLowerCase() })}
							</span>
						</Link>
					);
				})}
			</div>
			<CellEffects />
		</section>
	);
}
