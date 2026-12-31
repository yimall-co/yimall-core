import Link from "next/link";
import { getDictionary } from "@/content";
import type { Locale } from "@/content/locales";
import { pathFor } from "@/content/routes";

export function NotFoundContent({ locale }: { locale: Locale }) {
	const t = getDictionary(locale);
	return (
		<section className="section inner mesh min-h-[620px]">
			<h1>{t.notFound.title}</h1>
			<p className="lead">{t.notFound.text}</p>
			<Link className="btn btn-accent" href={pathFor("home", locale)}>
				{t.notFound.home}
			</Link>
		</section>
	);
}
