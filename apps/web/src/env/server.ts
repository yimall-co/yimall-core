import { createEnv } from "@t3-oss/env-nextjs";
import { z } from "zod";

export const serverEnv = createEnv({
	server: {
		RESEND_API_KEY: z.string().optional(),
		RESEND_FROM: z.string().optional(),
		CONTACT_DELIVERY_FAKE: z.enum(["accept", "fail"]).optional(),
		VERCEL_ENV: z.string().optional(),
		/** `organization/project` of Better i18n. Without it the repository messages are used. */
		BETTER_I18N_PROJECT: z.string().regex(/^[\w-]+\/[\w-]+$/).optional(),
	},
	experimental__runtimeEnv: process.env,
	emptyStringAsUndefined: true,
});
