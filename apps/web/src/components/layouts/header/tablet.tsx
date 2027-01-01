import { BarContent } from "./bar";
import { GlassNav } from "./chrome";
import { type HeaderProps, Mark } from "./parts";

/** Tablet: the mark on top and the bar at the bottom, within thumb reach. */
export function TabletHeader(props: HeaderProps) {
	return (
		<header>
			<div data-nav className="absolute inset-x-10 top-8 z-5 flex items-center text-ink">
				<Mark />
			</div>
			<div className="intro-playing:invisible fixed inset-x-0 bottom-[calc(24px+env(safe-area-inset-bottom))] z-20 flex justify-center px-3">
				<GlassNav className="flex items-center gap-4 rounded-full py-2 pr-2 pl-3">
					<BarContent {...props} />
				</GlassNav>
			</div>
		</header>
	);
}
