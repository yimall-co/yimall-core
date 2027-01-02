import { Menu } from "@base-ui/react/menu";
import type { ComponentProps } from "react";
import { useTranslation } from "react-i18next";
import { setTheme, THEMES, type Theme, useTheme } from "../lib/theme";
import { Icon, ThemeIcon } from "./theme-select";

/** Same menu and look as the one of the portal. It takes the place of the button that asked for it, already open. */
export function ThemeMenu({ trigger }: { trigger: ComponentProps<typeof Menu.Trigger> }) {
	const { t } = useTranslation();
	const theme = useTheme();
	return (
		<Menu.Root defaultOpen>
			<Menu.Trigger {...trigger} />
			<Menu.Portal>
				<Menu.Positioner sideOffset={8} align="end" className="z-50">
					<Menu.Popup className="max-h-[min(60dvh,var(--available-height))] min-w-48 origin-(--transform-origin) overflow-y-auto overscroll-contain rounded-lg bg-card p-1.5 text-ink shadow-soft inset-ring inset-ring-ink/10 outline-none transition-[opacity,scale] duration-(--duration-transition) ease-brand data-ending-style:opacity-0 data-starting-style:scale-97 data-starting-style:opacity-0">
						<Menu.RadioGroup value={theme} onValueChange={(value) => setTheme(value as Theme)}>
							{THEMES.map((value) => (
								<Menu.RadioItem key={value} value={value} closeOnClick className="flex min-h-11 cursor-pointer items-center gap-3 rounded-md px-3 text-[15px] font-medium outline-none select-none data-highlighted:bg-ink/10">
									<ThemeIcon theme={value} className="size-4.5" />
									{t(`theme.${value}`)}
									<Menu.RadioItemIndicator className="ml-auto">
										<Icon path="M20 6 9 17l-5-5" className="size-4.5" />
									</Menu.RadioItemIndicator>
								</Menu.RadioItem>
							))}
						</Menu.RadioGroup>
					</Menu.Popup>
				</Menu.Positioner>
			</Menu.Portal>
		</Menu.Root>
	);
}
