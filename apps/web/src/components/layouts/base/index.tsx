"use client";

import { QueryClientProvider } from "@tanstack/react-query";
import { domAnimation, LazyMotion, MotionConfig } from "motion/react";
import { useLocale } from "next-intl";
import { type ReactNode, useLayoutEffect } from "react";
import { languageRendered } from "features/language/transition";
import type { Device } from "lib/device";
import { DURATION, EASE } from "lib/motion";
import { getQueryClient } from "lib/query-client";
import { DeviceProvider } from "shared/contexts/device";
import { applyTheme, getPreference, usePreference } from "shared/hooks/use-preference";

/** Client providers. With animations off, motion jumps to the final state (BR-011). */
export default function BaseLayout({ device, children }: { device: Device; children: ReactNode }) {
	const motion = usePreference("motion");
	const locale = useLocale();

	// Ends the transition of a language switch: the new texts are in the DOM.
	useLayoutEffect(() => languageRendered(), [locale]);

	// Switching the language remounts `<html>`, which drops the classes the
	// first-paint script added. Put them back before the next paint.
	useLayoutEffect(() => {
		document.documentElement.classList.add("js");
		document.documentElement.classList.toggle("still", !getPreference("motion"));
		applyTheme();
	}, []);

	return (
		<QueryClientProvider client={getQueryClient()}>
			<DeviceProvider initialDevice={device}>
				<LazyMotion features={domAnimation} strict>
					<MotionConfig reducedMotion={motion ? "never" : "always"} transition={motion ? { duration: DURATION.transition, ease: EASE } : { duration: 0 }}>
						{children}
					</MotionConfig>
				</LazyMotion>
			</DeviceProvider>
		</QueryClientProvider>
	);
}
