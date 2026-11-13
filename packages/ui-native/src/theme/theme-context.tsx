import { createContext, useContext, useMemo, type ReactElement, type ReactNode } from "react";
import type { ThemeName } from "@viewdocs/tokens";
import { createTheme, type Theme } from "./theme.js";

/** The context; it has no default because a component outside the provider is a programming error. */
const ThemeContext = createContext<Theme | undefined>(undefined);

/** Props of the provider. */
export interface ThemeProviderProps {
  readonly name: ThemeName;
  readonly children?: ReactNode;
}

/** Makes the theme of `name` available to the components below. */
export function ThemeProvider({ name, children }: ThemeProviderProps): ReactElement {
  // The object is rebuilt only when the theme name changes
  const theme = useMemo(() => createTheme(name), [name]);
  return <ThemeContext.Provider value={theme}>{children}</ThemeContext.Provider>;
}

/** The current theme; throws a clear error outside a provider. */
export function useTheme(): Theme {
  const theme = useContext(ThemeContext);
  if (!theme) throw new Error("ThemeProvider is missing above this component");
  return theme;
}
