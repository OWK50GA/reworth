import {
  createContext,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from "react";
import { AccessibilityInfo, StyleSheet, useColorScheme } from "react-native";
import AsyncStorage from "@react-native-async-storage/async-storage";
export type Appearance = "system" | "light" | "dark";
const palettes = {
  light: {
    background: "#F7F3E9",
    surface: "#FFFDF9",
    ink: "#161B17",
    muted: "#464D47",
    teal: "#14281D",
    pale: "#E3E8DC",
    line: "#D8D1C1",
    amber: "#855000",
    amberPale: "#FFF0D6",
    disabled: "#E5E2DB",
    onPrimary: "#FCF9F2",
    accent: "#C5D438",
  },
  dark: {
    background: "#0B130F",
    surface: "#121E18",
    ink: "#F4F0E6",
    muted: "#B3C0B6",
    teal: "#F4F0E6",
    pale: "#20342A",
    line: "#293D32",
    amber: "#FFD89B",
    amberPale: "#3B2B13",
    disabled: "#293D32",
    onPrimary: "#0B130F",
    accent: "#C5D438",
  },
};
function makeTheme(dark: boolean) {
  const colors = dark ? palettes.dark : palettes.light;
  const ui = StyleSheet.create({
    page: { flex: 1, backgroundColor: colors.background },
    content: {
      padding: 20,
      gap: 24,
      width: "100%",
      maxWidth: 620,
      alignSelf: "center",
    },
    row: { flexDirection: "row", alignItems: "center", gap: 8 },
    between: {
      flexDirection: "row",
      alignItems: "center",
      justifyContent: "space-between",
      gap: 12,
    },
    title: {
      fontFamily: "CrimsonPro",
      fontSize: 34,
      lineHeight: 40,
      color: colors.ink,
    },
    heading: {
      fontFamily: "CrimsonPro",
      fontSize: 25,
      lineHeight: 31,
      color: colors.ink,
    },
    body: {
      fontFamily: "Commissioner",
      fontSize: 16,
      lineHeight: 24,
      color: colors.ink,
    },
    muted: {
      fontFamily: "Commissioner",
      fontSize: 13,
      lineHeight: 20,
      color: colors.muted,
    },
    eyebrow: {
      fontFamily: "Commissioner",
      fontSize: 11,
      lineHeight: 17,
      letterSpacing: 1.4,
      color: colors.teal,
    },
    panel: {
      backgroundColor: colors.surface,
      borderRadius: 16,
      borderWidth: 1,
      borderColor: colors.line,
      padding: 16,
      gap: 12,
    },
  });
  return { colors, ui, dark };
}
const Context = createContext<
  | (ReturnType<typeof makeTheme> & {
      reducedMotion: boolean | null;
      appearance: Appearance;
      setAppearance: (a: Appearance) => void;
      ready: boolean;
      onboarded: boolean;
      completeOnboarding: () => void;
      storageError: string;
    })
  | null
>(null);
export function ThemeProvider({ children }: { children: ReactNode }) {
  const system = useColorScheme();
  const [reducedMotion, setReducedMotion] = useState<boolean | null>(null);
  useEffect(() => {
    let active = true;
    AccessibilityInfo.isReduceMotionEnabled()
      .then((value) => {
        if (active) setReducedMotion(value);
      })
      .catch(() => {
        if (active) setReducedMotion(true);
      });
    const sub = AccessibilityInfo.addEventListener(
      "reduceMotionChanged",
      setReducedMotion,
    );
    return () => {
      active = false;
      sub.remove();
    };
  }, []);
  const [appearance, setChoice] = useState<Appearance>("system");
  const [ready, setReady] = useState(false);
  const [onboarded, setOnboarded] = useState(false);
  const [storageError, setError] = useState("");
  useEffect(() => {
    let active = true;
    AsyncStorage.multiGet(["appearance", "onboarded"])
      .then((values) => {
        if (!active) return;
        const a = values[0][1];
        if (a === "light" || a === "dark" || a === "system") setChoice(a);
        setOnboarded(values[1][1] === "yes");
      })
      .catch(() => {
        if (active)
          setError(
            "Preferences could not be restored. Changes apply for this session.",
          );
      })
      .finally(() => {
        if (active) setReady(true);
      });
    return () => {
      active = false;
    };
  }, []);
  function save(key: string, value: string) {
    AsyncStorage.setItem(key, value).catch(() =>
      setError(
        "Preferences could not be saved. Changes apply for this session.",
      ),
    );
  }
  return (
    <Context.Provider
      value={{
        ...makeTheme(
          appearance === "dark" ||
            (appearance === "system" && system === "dark"),
        ),
        reducedMotion,
        appearance,
        ready,
        onboarded,
        storageError,
        setAppearance: (a) => {
          setChoice(a);
          save("appearance", a);
        },
        completeOnboarding: () => {
          setOnboarded(true);
          save("onboarded", "yes");
        },
      }}
    >
      {children}
    </Context.Provider>
  );
}
export function useTheme() {
  const value = useContext(Context);
  if (!value) throw new Error("Missing theme provider");
  return value;
}
