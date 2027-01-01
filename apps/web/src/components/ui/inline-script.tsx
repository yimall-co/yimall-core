"use client";

/**
 * A script that runs while the HTML is parsed. React cannot run it when it
 * renders on the client (a language switch remounts `<head>`), so there it is an
 * inert data block. From Next's "preventing flash before hydration" guide.
 */
export function InlineScript({ html }: { html: string }) {
	return (
		<script
			type={typeof window === "undefined" ? "text/javascript" : "text/plain"}
			suppressHydrationWarning
			dangerouslySetInnerHTML={{ __html: html }}
		/>
	);
}
