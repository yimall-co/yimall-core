import { BarContent } from "./bar";
import { GlassNav } from "./chrome";
import { type HeaderProps, Mark } from "./parts";

/** Desktop: glass bar on top. */
export function DesktopHeader(props: HeaderProps) {
	return (
		<header>
			<GlassNav className="fixed inset-x-10 top-6 z-20 flex items-center gap-7 rounded-full py-2 pr-2 pl-5 lg:inset-x-[max(64px,calc((100vw-1280px)/2))]">
				<Mark />
				<BarContent {...props} />
			</GlassNav>
		</header>
	);
}
