import Image from "next/image";
import type { Dictionary } from "@/content";
import type { Locale } from "@/content/locales";
import type { Product } from "@/content/products";
import { cn } from "@/lib/cn";

/** Large tiles with one or two products, bento from three. Hidden without any (FR-018). */
export function Products({ t, locale, products }: { t: Dictionary; locale: Locale; products: Product[] }) {
	if (products.length === 0) return null;
	const bento = products.length >= 3;
	return (
		<section id="productos" className="section">
			<h2 className="display">{t.products.title}</h2>
			<div className="bento products">
				{products.map((product, i) => (
					<div key={product.id} className={cn("cell", bento && i === 0 && "lead-cell med")}>
						<span className="light" aria-hidden="true" />
						<Image src={product.icon.src} alt="" width={56} height={56} className="mb-5" />
						<h3 className="title">{product.text[locale].name}</h3>
						<p>{product.text[locale].description}</p>
						<span className="mt-auto pt-5 text-sm font-semibold">{t.products.by}</span>
					</div>
				))}
			</div>
		</section>
	);
}
