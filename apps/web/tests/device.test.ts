import { describe, expect, it } from "vitest";
import { detectDevice } from "@/lib/device";

const UA = {
	iphone: "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.0 Mobile/15E148 Safari/604.1",
	androidPhone: "Mozilla/5.0 (Linux; Android 16; Pixel 10) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/150.0 Mobile Safari/537.36",
	androidTablet: "Mozilla/5.0 (Linux; Android 16; SM-X910) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/150.0 Safari/537.36",
	ipad: "Mozilla/5.0 (iPad; CPU OS 19_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.0 Mobile/15E148 Safari/604.1",
	windows: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/150.0 Safari/537.36",
	mac: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.0 Safari/605.1.15",
	linux: "Mozilla/5.0 (X11; Linux x86_64; rv:150.0) Gecko/20100101 Firefox/150.0",
};

describe("detectDevice (FR-039, FR-040)", () => {
	it.each([
		[UA.iphone, "mobile"],
		[UA.androidPhone, "mobile"],
		[UA.androidTablet, "tablet"],
		[UA.ipad, "tablet"],
		[UA.windows, "desktop"],
		[UA.mac, "desktop"],
		[UA.linux, "desktop"],
		["", "mobile"],
		["curl/8.0", "mobile"],
		[null, "mobile"],
	])("%s → %s", (ua, device) => {
		expect(detectDevice(ua)).toBe(device);
	});
});
