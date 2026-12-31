/** The only official data (BR-003). */
export const SITE_URL = "https://yimall.co";
export const CONTACT_EMAIL = "hola@yimall.co";

/** Empty until the official number exists (OQ-002): then no WhatsApp link is rendered. */
export const whatsappUrl = () => {
	const number = process.env.NEXT_PUBLIC_WHATSAPP_NUMBER?.replace(/\D/g, "");
	return number ? `https://wa.me/${number}` : null;
};
