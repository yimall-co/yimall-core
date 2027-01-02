import onLight from "../assets/logo-horizontal-purple.svg";
import onDark from "../assets/logo-horizontal-warm-white.svg";
import { cn } from "./cn";

/** Both files are here and the theme shows one: a chosen theme is not a media query. */
export const Logo = ({ className }: { className?: string }) => (
	<div className={className}>
		{[
			[onLight, "dark:hidden"],
			[onDark, "hidden dark:block"],
		].map(([src, shown]) => (
			<img key={src} src={src} alt="Yimall" width={2094} height={941} className={cn("h-auto w-full", shown)} />
		))}
	</div>
);
