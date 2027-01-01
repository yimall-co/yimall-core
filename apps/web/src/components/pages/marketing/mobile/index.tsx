import { Hero } from "features/hero";
import { Products } from "features/marketing/products";
import { Work } from "features/marketing/work";
import { Services } from "features/services";
import type { MarketingProps } from "..";

export default function MarketingMobile({ cases, products }: MarketingProps) {
	return (
		<>
			<Hero
				hasWork={cases.length > 0}
				layout={{
					root: "flex min-h-[min(100svh,844px)] flex-col pt-28 pb-0",
					heading: "text-[clamp(36px,10.6vw,48px)]",
					art: "mt-10 h-75 w-full [&_[data-big]]:hidden",
				}}
			/>
			<Services layout={{ grid: "grid-cols-1", leading: "min-h-95", leadingTitle: "" }} />
			<Work cases={cases} />
			<Products products={products} />
		</>
	);
}
