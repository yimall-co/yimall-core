"use client";

import { Fragment, type ReactNode } from "react";
import { useDevice } from "shared/contexts/device";

/** Shows one composition. The others stay as data: nothing of them is mounted. */
export function DeviceDetector({ mobile, tablet, desktop }: { mobile: ReactNode; tablet: ReactNode; desktop: ReactNode }) {
	const { device } = useDevice();
	return <Fragment key={device}>{{ mobile, tablet, desktop }[device]}</Fragment>;
}
