import { DesktopHeader } from "@/components/layout/header-bar";
import { createPresentation } from "./create";

const desktop = createPresentation({ Header: DesktopHeader, symbol: "aside" });
export default desktop;
