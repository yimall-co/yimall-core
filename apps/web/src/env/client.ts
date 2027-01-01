import { createEnv } from "@t3-oss/env-nextjs";
import { z } from "zod";

export const clientEnv = createEnv({
	client: {
		/** E.164 digits without "+". Empty hides every WhatsApp link (OQ-002). */
		NEXT_PUBLIC_WHATSAPP_NUMBER: z.string().regex(/^\d{7,15}$/).optional(),
	},
	runtimeEnv: { NEXT_PUBLIC_WHATSAPP_NUMBER: process.env.NEXT_PUBLIC_WHATSAPP_NUMBER },
	emptyStringAsUndefined: true,
});
