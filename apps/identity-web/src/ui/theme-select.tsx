import { useTranslation } from "react-i18next";
import { setTheme, THEMES, type Theme, useTheme } from "../lib/theme";
import { cn } from "./cn";

const ICONS: Record<Theme, string> = {
	system: "M4 4h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1ZM8 20h8M12 16v4",
	light: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8ZM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4",
	dark: "M20.5 14.5A8.5 8.5 0 0 1 9.5 3.5a8.5 8.5 0 1 0 11 11Z",
};

/** The list of the system over an icon: it works with any input and weighs nothing (FR-076). */
export function ThemeSelect({ className }: { className?: string }) {
	const { t } = useTranslation();
	const theme = useTheme();
	return (
		<div className={cn("relative grid size-11 flex-none place-items-center rounded-full text-ink hover:bg-ink/12 has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-ink", className)}>
			<svg viewBox="0 0 24 24" aria-hidden="true" className="size-5 fill-none stroke-current stroke-2 [stroke-linecap:round] [stroke-linejoin:round]">
				<path d={ICONS[theme]} />
			</svg>
			<select aria-label={t("theme.label")} value={theme} onChange={(event) => setTheme(event.target.value as Theme)} className="absolute inset-0 size-full appearance-none rounded-full opacity-0">
				{THEMES.map((name) => (
					<option key={name} value={name}>
						{t(`theme.${name}`)}
					</option>
				))}
			</select>
		</div>
	);
}
