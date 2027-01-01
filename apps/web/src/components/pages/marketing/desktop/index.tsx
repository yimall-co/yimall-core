import { Hero } from "features/hero";
import { Products } from "features/marketing/products";
import { Work } from "features/marketing/work";
import { Services } from "features/services";
import type { MarketingProps } from "..";

/** Columns start at `lg`, so the server guess stays usable in a narrow window before hydration. */
export default function MarketingDesktop({ cases, products }: MarketingProps) {
	return (
		<>
			<Hero
				hasWork={cases.length > 0}
				layout={{
					root: "grid min-h-[min(100svh,900px)] items-center gap-10 lg:grid-cols-[7fr_5fr] lg:gap-6 lg:pt-32 lg:pb-32",
					heading: "text-[clamp(34px,5.5vw,80px)]",
					art: "w-full lg:-mt-22 lg:w-[112%] lg:self-start",
				}}
			/>
			<Services
				layout={{
					grid: "lg:grid-cols-[7fr_5fr] lg:grid-rows-2",
					leading: "lg:row-span-2",
					leadingTitle: "text-4xl font-extrabold tracking-[-0.02em] lg:text-[56px]",
					demo: "xl:absolute xl:right-6 xl:bottom-6 xl:m-0",
				}}
			/>
			<Work cases={cases} />
			<Products products={products} />
		</>
	);
}
