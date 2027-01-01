"use client";

import { Menu } from "@base-ui/react/menu";
import { Radio } from "@base-ui/react/radio";
import { RadioGroup } from "@base-ui/react/radio-group";
import { Check, Monitor, Moon, Sun } from "lucide-react";
import { useTranslations } from "next-intl";
import { cn } from "lib/cn";
import { setTheme, THEMES, type Theme, useTheme } from "shared/hooks/use-preference";
import { unveil } from "features/language/transition";
import { ICON_BUTTON, MENU_ITEM, MENU_POPUP } from "ui/menu";

const ICONS = { system: Monitor, light: Sun, dark: Moon } as const;
const choose = (theme: Theme) => unveil(() => setTheme(theme));

/** Header: one button, the three themes in a menu. */
export function ThemeMenu() {
	const t = useTranslations("theme");
	const theme = useTheme();
	const Current = ICONS[theme];
	return (
		<Menu.Root>
			<Menu.Trigger className={cn("inline-grid size-11 cursor-pointer place-items-center rounded-full transition-[background-color] duration-(--duration-feedback) active:opacity-60", ICON_BUTTON)} aria-label={`${t("label")}: ${t(theme)}`}>
				<Current aria-hidden size={20} />
			</Menu.Trigger>
			<Menu.Portal>
				<Menu.Positioner sideOffset={8} align="end" className="z-50">
					<Menu.Popup className={MENU_POPUP}>
						<Menu.RadioGroup value={theme} onValueChange={(value) => choose(value as Theme)}>
							{THEMES.map((value) => {
								const Icon = ICONS[value];
								return (
									<Menu.RadioItem key={value} value={value} closeOnClick className={MENU_ITEM}>
										<Icon aria-hidden size={18} />
										{t(value)}
										<Menu.RadioItemIndicator className="ml-auto">
											<Check aria-hidden size={18} />
										</Menu.RadioItemIndicator>
									</Menu.RadioItem>
								);
							})}
						</Menu.RadioGroup>
					</Menu.Popup>
				</Menu.Positioner>
			</Menu.Portal>
		</Menu.Root>
	);
}

/** Bottom sheet: there is room to show the three at once. */
export function ThemeOptions() {
	const t = useTranslations("theme");
	const theme = useTheme();
	return (
		<RadioGroup value={theme} onValueChange={(value) => choose(value as Theme)} aria-label={t("label")} className="grid grid-cols-3 gap-2">
			{THEMES.map((value) => {
				const Icon = ICONS[value];
				return (
					// The radio is the whole tile, so it takes the tap and shows the focus.
					<Radio.Root
						key={value}
						value={value}
						className="flex min-h-13 cursor-pointer flex-col items-center justify-center gap-1 rounded-md text-sm font-semibold inset-ring inset-ring-ink/25 data-checked:bg-ink data-checked:text-canvas"
					>
						<Icon aria-hidden size={18} />
						{t(value)}
					</Radio.Root>
				);
			})}
		</RadioGroup>
	);
}
