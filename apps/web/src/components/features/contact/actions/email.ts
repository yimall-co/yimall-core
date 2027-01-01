import es from "messages/es.json";
import { CONTACT_EMAIL } from "lib/content/site";
import { isServiceId } from "lib/content/services";
import type { ContactData } from "../schema";

/** The person's address is only the reply-to, never the sender (WEB-ADR-012). */
export function buildContactEmail(contact: ContactData, from: string) {
	const service = isServiceId(contact.service)
		? es.services.items[contact.service].name
		: es.services.launch.name;
	return {
		from,
		to: CONTACT_EMAIL,
		replyTo: contact.email.trim(),
		subject: `Nuevo proyecto desde yimall.co: ${service}`,
		text: [
			`Servicio de interés: ${service}`,
			`Nombre: ${contact.name.trim()}`,
			`Correo: ${contact.email.trim()}`,
			`Empresa: ${contact.company.trim() || "—"}`,
			`Teléfono: ${contact.phone.trim() || "—"}`,
			`Autorización de tratamiento de datos: ${contact.consent ? "sí" : "no"}`,
			"",
			contact.message.trim(),
		].join("\n"),
	};
}
