"use client";

import { getPreference } from "shared/hooks/use-preference";

/** Short synthesized notes, one per piece of the symbol: nothing to download, never ambient. */
const PIECES = [196, 294, 392] as const;
let audio: AudioContext | undefined;

export function wakeAudio() {
	if (!getPreference("sound")) return;
	audio ??= new AudioContext();
	if (audio.state === "suspended") void audio.resume();
}

function note(frequency: number, at = 0, length = 0.09, level = 0.05) {
	if (!getPreference("sound") || !audio || audio.state !== "running") return;
	const start = audio.currentTime + at;
	const oscillator = audio.createOscillator();
	const gain = audio.createGain();
	oscillator.type = "triangle";
	oscillator.frequency.value = frequency;
	gain.gain.setValueAtTime(0, start);
	gain.gain.linearRampToValueAtTime(level, start + 0.006);
	gain.gain.exponentialRampToValueAtTime(0.0001, start + length);
	oscillator.connect(gain).connect(audio.destination);
	oscillator.start(start);
	oscillator.stop(start + length);
}

export const sound = {
	lock: (piece: number) => note(PIECES[piece] ?? PIECES[0], 0, 0.14, 0.06),
	next: () => note(PIECES[2]),
	back: () => note(PIECES[1]),
	error: () => note(147, 0, 0.16),
	done: () => PIECES.forEach((f, i) => note(f, i * 0.09, 0.22, 0.06)),
	toggle: () => note(330),
};
