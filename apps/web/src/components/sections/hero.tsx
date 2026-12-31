import { ArrowDown } from "lucide-react";
import type { Dictionary } from "@/content";
import { HeroScene } from "@/features/hero/hero-scene-loader";
import { SymbolArt } from "./symbol-art";

export function Hero({ t, hasWork }: { t: Dictionary; hasWork: boolean }) {
	return (
		<section className="hero section mesh">
			<div className="hero-copy">
				<h1>
					{t.hero.title.map((line) => (
						<span key={line} data-intro>
							{line}{" "}
						</span>
					))}
				</h1>
				<p className="lead" data-intro>
					{t.hero.lead}
				</p>
				<div className="flex flex-wrap items-center gap-x-5 gap-y-3" data-intro>
					<a className="btn btn-accent" href="#contacto">
						{t.cta}
					</a>
					<a className="btn btn-soft btn-trailing" href={hasWork ? "#trabajo" : "#servicios"}>
						{hasWork ? t.hero.seeWork : t.hero.seeServices}
						<span className="leaf">
							<ArrowDown aria-hidden size={18} />
						</span>
					</a>
				</div>
			</div>
			<div className="hero-art" data-intro>
				<SymbolArt label={t.hero.art} />
				<HeroScene />
			</div>
		</section>
	);
}
