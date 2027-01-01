"use client";

import { useEffect } from "react";
import { contextFactory } from "shared/contexts";
import { useMediaQuery } from "shared/hooks/use-media-query";
import { type Device, DEVICE_QUERIES } from "lib/device";

/**
 * The server guesses from the user agent; once hydrated the viewport decides,
 * so resizing the window changes the composition. Touch, pointer and motion
 * are still media queries, never guessed from the device.
 */
function useDeviceValue({ initialDevice }: { initialDevice: Device }) {
	const phone = useMediaQuery(DEVICE_QUERIES.mobile, initialDevice === "mobile");
	const wide = useMediaQuery(DEVICE_QUERIES.desktop, initialDevice === "desktop");
	const device: Device = phone ? "mobile" : wide ? "desktop" : "tablet";

	useEffect(() => {
		document.body.dataset.device = device;
	}, [device]);

	return { device, isMobile: device === "mobile", isTablet: device === "tablet", isDesktop: device === "desktop" };
}

export const { Provider: DeviceProvider, useContext: useDevice } = contextFactory(useDeviceValue);
