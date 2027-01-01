"use client";

import { Drawer } from "@base-ui/react/drawer";
import { Menu, X } from "lucide-react";
import { type ReactNode, useState } from "react";
import { button } from "components/ui/button";
import { ICON_BUTTON } from "components/ui/menu";
import { cn } from "lib/cn";

/** Mobile menu: a bottom sheet that closes with a swipe, a button or Escape (US-003). */
export function MenuSheet({ label, closeLabel, showLabel, children }: { label: string; closeLabel: string; showLabel?: boolean; children: ReactNode }) {
	const [open, setOpen] = useState(false);
	return (
		<Drawer.Root open={open} onOpenChange={setOpen}>
			<Drawer.Trigger className={showLabel ? button({ variant: "quiet", className: "m-0 flex-none bg-transparent px-5 text-ink" }) : cn("grid size-11 cursor-pointer place-items-center rounded-full active:opacity-60", ICON_BUTTON)} aria-label={showLabel ? undefined : label}>
				<Menu aria-hidden size={showLabel ? 20 : 24} />
				{showLabel && label}
			</Drawer.Trigger>
			<Drawer.Portal>
				<Drawer.Backdrop className="fixed inset-0 z-40 bg-primary/45 opacity-[calc(1-var(--drawer-swipe-progress,0))] transition-opacity duration-(--duration-transition) ease-brand data-starting-style:opacity-0 data-ending-style:opacity-0" />
				<Drawer.Viewport className="fixed inset-0 z-41 flex items-end">
					<Drawer.Popup
						data-sheet="menu"
						className="max-h-[90dvh] w-full translate-y-(--drawer-swipe-movement-y,0px) overflow-y-auto overscroll-contain rounded-t-xl bg-card px-6 pt-3 pb-[calc(32px+env(safe-area-inset-bottom))] text-ink transition-[translate] duration-(--duration-transition) ease-brand data-starting-style:translate-y-full data-ending-style:translate-y-full data-swiping:select-none data-swiping:transition-none"
						// A link to a section of this page does not unload it, so close by hand.
						onClick={(event) => {
							if ((event.target as HTMLElement).closest("a")) setOpen(false);
						}}
					>
						<div className="mx-auto mb-3 h-[5px] w-10 rounded-full bg-ink/30" aria-hidden />
						<div className="flex items-center justify-between">
							<Drawer.Title className="text-sm font-semibold">{label}</Drawer.Title>
							<Drawer.Close className="grid size-11 cursor-pointer place-items-center rounded-full active:opacity-60" aria-label={closeLabel}>
								<X aria-hidden size={24} />
							</Drawer.Close>
						</div>
						<Drawer.Content>{children}</Drawer.Content>
					</Drawer.Popup>
				</Drawer.Viewport>
			</Drawer.Portal>
		</Drawer.Root>
	);
}
