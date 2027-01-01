import { ARCH, BASE, BLOCK } from "components/ui/logo/shapes";
import { SAMPLE_CODE, SAMPLE_DOMAIN } from "lib/content/hero-samples";


/**
 * The symbol as a window. The pieces show samples made from the brand itself
 * until real work exists (OQ-003); they claim no client or result (BR-001).
 */
export function SymbolArt({ label }: { label: string }) {
	return (
		<svg className="h-auto w-full overflow-visible group-data-[scene=ready]/art:invisible" viewBox="0 0 1430 2053" role="img" aria-label={label}>
			<defs>
				<clipPath id="piece-arch">
					<path d={ARCH} />
				</clipPath>
				<clipPath id="piece-base">
					<path d={BASE} />
				</clipPath>
				<clipPath id="piece-block">
					<path d={BLOCK} />
				</clipPath>
			</defs>
			<g clipPath="url(#piece-base)">
				<rect width="1430" height="2053" className="fill-art-base" />
				{SAMPLE_CODE.map((line, i) => (
					<text key={i} x="60" y={860 + i * 58} className="whitespace-pre fill-on-primary-muted font-mono text-[32px]">
						{line}
					</text>
				))}
			</g>
			<g clipPath="url(#piece-arch)">
				<rect width="1430" height="1520" className="fill-art-arch" />
				<text data-big className="fill-art-arch-ink font-sans text-[236px] font-extrabold tracking-[-0.03em]" transform="translate(1335 1440) rotate(-90)">
					{SAMPLE_DOMAIN}
				</text>
			</g>
			<g clipPath="url(#piece-block)">
				<rect x="518" y="727" width="395" height="395" className="fill-outline" />
				<path d="M673 837V977L793 907Z" className="fill-neutral stroke-neutral" strokeWidth="22" strokeLinejoin="round" />
				<rect x="568" y="1045" width="294" height="14" rx="7" className="fill-art-base" />
				<rect x="568" y="1045" width="120" height="14" rx="7" className="fill-neutral" />
			</g>
		</svg>
	);
}
