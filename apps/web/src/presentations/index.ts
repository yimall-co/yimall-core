import type { Device } from "@/lib/device";

const loaders = {
	mobile: () => import("./mobile"),
	tablet: () => import("./tablet"),
	desktop: () => import("./desktop"),
} satisfies Record<Device, () => Promise<unknown>>;

/** Loads only the composition of the requested device. */
export const loadPresentation = async (device: Device) => (await loaders[device]()).default;
