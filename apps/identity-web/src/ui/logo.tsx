import onLight from "../assets/logo-horizontal-purple.svg";
import onDark from "../assets/logo-horizontal-warm-white.svg";

export function Logo({ className }: { className?: string }) {
	return (
		<picture className={className}>
			<source srcSet={onDark} media="(prefers-color-scheme: dark)" />
			<img src={onLight} alt="Yimall" width={2094} height={941} className="h-auto w-full" />
		</picture>
	);
}
