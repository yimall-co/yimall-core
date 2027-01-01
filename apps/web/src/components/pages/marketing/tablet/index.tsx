import { Hero } from "features/hero";
import { Products } from "features/marketing/products";
import { Work } from "features/marketing/work";
import { Services } from "features/services";
import type { MarketingProps } from "..";

export default function MarketingTablet({ cases, products }: MarketingProps) {
	return (
		<>
			<Hero
				hasWork={cases.length > 0}
				layout={{
					// Prefixed: they must win over the responsive padding of `section`.
					root: "min-h-[min(100svh,1100px)] pt-34 pb-0 sm:pt-34 sm:pb-0",
					copy: "relative z-1 max-w-140",
					heading: "max-w-[11ch] text-[clamp(52px,8.4vw,72px)]",
					lead: "max-w-82",
					art: "absolute top-[47%] right-10 w-[56%]",
				}}
			/>
			<Services layout={{ grid: "grid-cols-2", leading: "col-span-2 min-h-90", leadingTitle: "text-[44px] font-extrabold" }} />
			<Work cases={cases} />
			<Products products={products} />
		</>
	);
}
