import { clientEnv } from "env/client";

/** The only official data (BR-003). */
export const SITE_URL = "https://yimall.co";
export const CONTACT_EMAIL = "hola@yimall.co";

export const whatsappUrl = () =>
	clientEnv.NEXT_PUBLIC_WHATSAPP_NUMBER ? `https://wa.me/${clientEnv.NEXT_PUBLIC_WHATSAPP_NUMBER}` : null;
