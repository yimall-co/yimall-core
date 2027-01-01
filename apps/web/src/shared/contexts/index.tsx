"use client";

import { createContext, type ReactNode, useContext } from "react";

/** A provider plus its hook, from a function that builds the value. */
export function contextFactory<Value, Props>(useValue: (props: Props) => Value) {
	const Context = createContext<Value | null>(null);

	function Provider({ children, ...props }: Props & { children: ReactNode }) {
		return <Context.Provider value={useValue(props as Props)}>{children}</Context.Provider>;
	}
	const use = () => {
		const value = useContext(Context);
		if (value === null) throw new Error("Missing context provider");
		return value;
	};

	return { Provider, useContext: use };
}
