import Image from "next/image";
import { useLocale, useTranslations } from "next-intl";
import { section } from "components/ui/section";
import { display, title } from "components/ui/typography";
import { cn } from "lib/cn";
import type { Product } from "lib/content/products";
import type { Locale } from "lib/i18n/constants";

/** Large tiles with one or two products, bento from three. Hidden without any (FR-018). */
export function Products({ products }: { products: Product[] }) {
	const t = useTranslations("products");
	const locale = useLocale() as Locale;
	if (products.length === 0) return null;
	const bento = products.length >= 3;
	return (
		<section id="productos" className={section}>
			<h2 className={display}>{t("title")}</h2>
			<div className="mt-10 grid gap-4 sm:grid-cols-2 sm:gap-6 lg:grid-cols-[7fr_5fr]">
				{products.map((product, i) => (
					<div
						key={product.id}
						className={cn(
							"flex min-h-55 flex-col rounded-lg bg-raised p-6 shadow-soft",
							bento && i === 0 && "rounded-[40px_0_40px_0] bg-secondary text-neutral sm:col-span-2 sm:rounded-[64px_0_64px_0] sm:p-10 lg:col-span-1 lg:row-span-2",
						)}
					>
						<Image src={product.icon.src} alt="" width={56} height={56} className="mb-5" />
						<h3 className={title}>{product.text[locale].name}</h3>
						<p>{product.text[locale].description}</p>
						<span className="mt-auto pt-5 text-sm font-semibold">{t("by")}</span>
					</div>
				))}
			</div>
		</section>
	);
}
