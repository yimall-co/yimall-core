// Before the first paint, and a file of its own: the policy allows no inline
// scripts. It applies the theme that `src/lib/theme.ts` keeps (FR-076).
try {
	const theme = localStorage.getItem("yimall-theme");
	if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme;
} catch {
	// Without storage, the theme of the system.
}
