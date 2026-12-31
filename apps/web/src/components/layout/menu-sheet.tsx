"use client";

import { Drawer } from "@base-ui/react/drawer";
import { Menu, X } from "lucide-react";
import { type ReactNode, useState } from "react";

/** Mobile menu: a bottom sheet that closes with a swipe, a button or Escape (US-003). */
export function MenuSheet({ label, closeLabel, showLabel, children }: { label: string; closeLabel: string; showLabel?: boolean; children: ReactNode }) {
	const [open, setOpen] = useState(false);
	return (
		<Drawer.Root open={open} onOpenChange={setOpen}>
			<Drawer.Trigger className={showLabel ? "btn btn-quiet" : "toggle"} aria-label={showLabel ? undefined : label}>
				<Menu aria-hidden size={showLabel ? 20 : 24} />
				{showLabel && label}
			</Drawer.Trigger>
			<Drawer.Portal>
				<Drawer.Backdrop className="sheet-backdrop" />
				<Drawer.Viewport className="sheet-viewport">
					<Drawer.Popup
						className="sheet"
						// A link to a section of this page does not unload it, so close by hand.
						onClick={(event) => {
							if ((event.target as HTMLElement).closest("a")) setOpen(false);
						}}
					>
						<div className="mx-auto mb-3 h-[5px] w-10 rounded-full bg-on-primary-muted" aria-hidden />
						<div className="flex items-center justify-between">
							<Drawer.Title className="text-sm font-semibold">{label}</Drawer.Title>
							<Drawer.Close className="toggle" aria-label={closeLabel}>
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
