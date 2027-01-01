import { SITE_URL } from "./site";

/**
 * What the hero pieces show until real work exists (OQ-003): samples made from
 * the brand, shared by the still drawing and the 3D scene so both always match.
 */
export const SAMPLE_CODE = ["pub struct Product {", "  name: Name,", "  owner: Client,", "}", "", "impl Product {", "  pub fn build() {", "    let idea =", "      listen();", "    let plan =", "      design(idea);", "", "    test(&plan);", "    ship(plan)", "  }", "}"];
export const SAMPLE_DOMAIN = new URL(SITE_URL).host;
