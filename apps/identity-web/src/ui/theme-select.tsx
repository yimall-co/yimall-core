import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { type Theme, useTheme } from "../lib/theme";
import { cn } from "./cn";

const ICONS: Record<Theme, string> = {
	system: "M4 4h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1ZM8 20h8M12 16v4",
	light: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8ZM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4",
	dark: "M20.5 14.5A8.5 8.5 0 0 1 9.5 3.5a8.5 8.5 0 1 0 11 11Z",
};

export const Icon = ({ path, className }: { path: string; className: string }) => (
	<svg viewBox="0 0 24 24" aria-hidden="true" className={cn("flex-none fill-none stroke-current stroke-2 [stroke-linecap:round] [stroke-linejoin:round]", className)}>
		<path d={path} />
	</svg>
);
export const ThemeIcon = ({ theme, className }: { theme: Theme; className: string }) => <Icon path={ICONS[theme]} className={className} />;

const load = () => import("./theme-menu").then((m) => m.ThemeMenu);

/**
 * One button, the three themes in a menu, as in the portal (FR-076). The menu is
 * downloaded when the person reaches for it, to keep the sign-in light (NFR-004).
 */
export function ThemeSelect({ className }: { className?: string }) {
	const { t } = useTranslation();
	const theme = useTheme();
	const [Menu, setMenu] = useState<Awaited<ReturnType<typeof load>>>();
	const mounted = useRef(false);
	useEffect(() => {
		mounted.current = true;
		return () => {
			mounted.current = false;
		};
	}, []);
	const trigger = {
		"aria-label": `${t("theme.label")}: ${t(`theme.${theme}`)}`,
		className: cn("grid size-11 flex-none place-items-center rounded-full text-ink transition-colors duration-(--duration-feedback) hover:bg-ink/12 data-popup-open:bg-ink/15", className),
		children: <ThemeIcon theme={theme} className="size-5" />,
	};
	if (Menu) return <Menu trigger={trigger} />;
	// A download that fails leaves the button as it was: the next press asks again.
	const prepare = () => void load().catch(() => {});
	const open = () =>
		void load().then(
			(Loaded) => mounted.current && setMenu(() => Loaded),
			() => {},
		);
	return <button type="button" aria-haspopup="menu" aria-expanded={false} onPointerEnter={prepare} onFocus={prepare} onClick={open} {...trigger} />;
}
