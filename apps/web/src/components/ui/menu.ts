/** Popup and item of the header menus (language, theme). */
export const MENU_POPUP =
	"min-w-48 max-h-[min(60dvh,var(--available-height))] overflow-y-auto overscroll-contain rounded-lg bg-card p-1.5 text-ink shadow-soft inset-ring inset-ring-ink/10 outline-none origin-(--transform-origin) transition-[opacity,scale] duration-(--duration-transition) ease-brand data-starting-style:scale-97 data-starting-style:opacity-0 data-ending-style:opacity-0";
export const MENU_ITEM = "flex min-h-11 cursor-pointer items-center gap-3 rounded-md px-3 text-[15px] font-medium outline-none select-none data-highlighted:bg-ink/10";
/** Header buttons: the circle means "pointing at it" or "its menu is open", never "on". */
export const ICON_BUTTON = "hover:bg-ink/10 data-popup-open:bg-ink/15";
