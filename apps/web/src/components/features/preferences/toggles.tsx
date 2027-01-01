"use client";

import { Switch } from "@base-ui/react/switch";
import { Sparkles, Volume2, VolumeOff } from "lucide-react";
import { useEffect } from "react";
import { cn } from "lib/cn";
import { ICON_BUTTON } from "ui/menu";
import { sound, wakeAudio } from "./sound";
import { type Preference, setPreference, usePreference } from "shared/hooks/use-preference";

export type ToggleLabels = { sound: string; motion: string; on: string; off: string };

/** The icon alone tells the state: plain when on, struck through when off. */
function Glyph({ name, on }: { name: Preference; on: boolean }) {
	if (name === "sound") {
		const Icon = on ? Volume2 : VolumeOff;
		return <Icon aria-hidden size={20} />;
	}
	// Lucide has no crossed-out sparkles: this is the diagonal its `-off` icons use.
	return (
		<Sparkles aria-hidden size={20}>
			{!on && <path data-slash d="m2 2 20 20" />}
		</Sparkles>
	);
}

function Toggle({ name, labels, named }: { name: Preference; labels: ToggleLabels; named?: boolean }) {
	const on = usePreference(name);
	return (
		<Switch.Root
			checked={on}
			onCheckedChange={(value) => {
				setPreference(name, value);
				if (name === "sound" && value) {
					wakeAudio();
					setTimeout(sound.toggle, 40);
				}
			}}
			nativeButton
			render={<button type="button" />}
			className={cn(
				"inline-flex h-11 min-w-11 cursor-pointer touch-manipulation select-none items-center justify-center gap-2.5 rounded-full text-[15px] font-semibold transition-[opacity,background-color] duration-(--duration-feedback) active:opacity-60",
				named ? "h-13 w-full justify-start px-3.5" : ICON_BUTTON,
			)}
			aria-label={labels[name]}
			title={`${labels[name]}: ${on ? labels.on : labels.off}`}
			data-pref={name}
		>
			<Glyph name={name} on={on} />
			{named && (
				<>
					<span aria-hidden>{labels[name]}</span>
					<span
						aria-hidden
						className={cn(
							"relative ml-auto h-6 w-10 rounded-full inset-ring-[1.5px] inset-ring-current transition-colors duration-(--duration-feedback) after:absolute after:top-1 after:left-1 after:size-4 after:rounded-[30%_0_30%_0] after:bg-ink after:transition-transform after:duration-(--duration-transition) after:ease-brand",
							on && "bg-ink after:translate-x-4 after:bg-canvas",
						)}
					/>
				</>
			)}
		</Switch.Root>
	);
}

/** Sound and animations, on every page (FR-057). */
export function Toggles({ labels, named }: { labels: ToggleLabels; named?: boolean }) {
	useEffect(() => {
		addEventListener("pointerdown", wakeAudio, { capture: true });
		addEventListener("keydown", wakeAudio, { capture: true });
		return () => {
			removeEventListener("pointerdown", wakeAudio, { capture: true });
			removeEventListener("keydown", wakeAudio, { capture: true });
		};
	}, []);
	return (
		<>
			<Toggle name="sound" labels={labels} named={named} />
			<Toggle name="motion" labels={labels} named={named} />
		</>
	);
}
