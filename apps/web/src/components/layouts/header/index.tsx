import { DeviceDetector } from "components/device-detector";
import { DesktopHeader } from "./desktop";
import { MobileHeader } from "./mobile";
import type { HeaderProps } from "./parts";
import { TabletHeader } from "./tablet";

export default function Header(props: HeaderProps) {
	return <DeviceDetector mobile={<MobileHeader {...props} />} tablet={<TabletHeader {...props} />} desktop={<DesktopHeader {...props} />} />;
}
