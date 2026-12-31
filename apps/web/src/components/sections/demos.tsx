import { ARCH, BLOCK } from "@/components/brand/shapes";
import type { ServiceId } from "@/content/services";

const from = (x: number, y: number) => ({ "--fx": `${x}px`, "--fy": `${y}px` }) as React.CSSProperties;

/** Abstract drawings of what each line delivers; they show no real work or data. */
export function Demo({ service }: { service: ServiceId }) {
	if (service === "software")
		return (
			<div className="demo" aria-hidden="true">
				<div className="window pane">
					<div className="window-side part" style={from(-60, 0)}>
						<i />
						<i />
						<i />
						<i />
					</div>
					<div className="window-main">
						<div className="window-row part" style={from(0, -40)}>
							<i />
							<i />
						</div>
						<div className="window-tiles">
							<i className="part" style={from(0, 60)} />
							<i className="part" style={from(0, 90)} />
							<i className="part" style={from(80, 0)} />
						</div>
					</div>
				</div>
			</div>
		);
	if (service === "content")
		return (
			<div className="demo cut" aria-hidden="true">
				<svg viewBox="518 727 395 395">
					<path d={BLOCK} className="fill-outline" />
					<path d="M673 855V995L793 925Z" className="fill-neutral stroke-neutral" strokeWidth="22" strokeLinejoin="round" />
				</svg>
				<div className="cut-line">
					<i className="part" style={from(-60, 0)} />
					<i className="part" style={from(0, 40)} />
					<i className="part" style={from(60, 0)} />
				</div>
			</div>
		);
	return (
		<div className="demo find" aria-hidden="true">
			<svg viewBox="516 0 914 1510">
				<path d={ARCH} className="fill-outline-subtle" />
			</svg>
			<div className="find-results">
				<i />
				<i className="best part" style={from(0, 72)} />
				<i />
				<i />
			</div>
		</div>
	);
}
