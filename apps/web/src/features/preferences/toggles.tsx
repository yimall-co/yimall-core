"use client";

import { Switch } from "@base-ui/react/switch";
import { CirclePause, Sparkles, Volume2, VolumeX } from "lucide-react";
import { useEffect } from "react";
import { cn } from "@/lib/cn";
import { sound, wakeAudio } from "./sound";
import { type Preference, setPreference, usePreference } from "./store";

export type ToggleLabels = { sound: string; motion: string; on: string; off: string };

const ICONS = { sound: [Volume2, VolumeX], motion: [Sparkles, CirclePause] } as const;

function Toggle({ name, labels, named }: { name: Preference; labels: ToggleLabels; named?: boolean }) {
	const on = usePreference(name);
	const Icon = ICONS[name][on ? 0 : 1];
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
			className={cn("toggle", named && "named")}
			aria-label={labels[name]}
			title={`${labels[name]}: ${on ? labels.on : labels.off}`}
			data-pref={name}
		>
			<Icon aria-hidden size={20} />
			{named && (
				<>
					<span aria-hidden>{labels[name]}</span>
					<span className="track" aria-hidden />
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
