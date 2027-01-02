import "./styles/index.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app";
import { i18n } from "./i18n";

/** Screen readers and the browser follow the language of the texts. */
const tellLanguage = () => {
	document.documentElement.lang = i18n.language;
};
tellLanguage();
i18n.on("languageChanged", tellLanguage);

const root = document.getElementById("root");
if (root) {
	createRoot(root).render(
		<StrictMode>
			<App />
		</StrictMode>,
	);
}
