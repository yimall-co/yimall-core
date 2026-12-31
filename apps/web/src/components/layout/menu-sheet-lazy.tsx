"use client";

import dynamic from "next/dynamic";

/** Its own chunk, so only the presentation that renders the menu downloads it (FR-039). */
export const MenuSheet = dynamic(() => import("./menu-sheet").then((module) => module.MenuSheet));
