import { MobileHeader } from "@/components/layout/header-mobile";
import { createPresentation } from "./create";

const mobile = createPresentation({ Header: MobileHeader, symbol: "inline" });
export default mobile;
