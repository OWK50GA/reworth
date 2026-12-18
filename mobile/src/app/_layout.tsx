import { useCallback, useRef, useState } from "react";
import { Stack } from "expo-router";
import { StatusBar } from "expo-status-bar";
import { useFonts } from "expo-font";
import * as SplashScreen from "expo-splash-screen";
import { ThemeProvider, useTheme } from "../theme";
import { DemoProvider, useAccount } from "../state";
import { Launch, Onboarding } from "../components/launch";
import { StyleSheet, View } from "react-native";
import { StatePanel } from "../components/ui";
import { apiConfigured } from "../data/api";
import { QueryClientProvider } from "@tanstack/react-query";
import { queryClient } from "../query-client";
import { SessionRuntime } from "../hooks/use-account";
import { GuestSessionRuntime } from "../hooks/use-guest";
SplashScreen.preventAutoHideAsync().catch(() => {});
function Content() {
  const { colors, dark, ready, onboarded, reducedMotion } = useTheme();
  const { snapshot, loadError, reload } = useAccount();
  const hiding = useRef(false);
  const [visible, setVisible] = useState(false);
  const [launched, setLaunched] = useState(false);
  const done = useCallback(() => setLaunched(true), []);
  const [fonts, error] = useFonts({
    CrimsonPro: require("../../assets/fonts/CrimsonPro.ttf"),
    Commissioner: require("../../assets/fonts/Commissioner.ttf"),
    SourceCodePro: require("../../assets/fonts/SourceCodePro.ttf"),
  });
  if (
    !ready ||
    reducedMotion === null ||
    (!fonts && !error) ||
    (!apiConfigured && !snapshot && !loadError)
  )
    return null;
  return (
    <View
      style={{ flex: 1, backgroundColor: colors.background }}
      onLayout={() => {
        if (hiding.current) return;
        hiding.current = true;
        SplashScreen.hideAsync()
          .catch(() => {})
          .finally(() => requestAnimationFrame(() => setVisible(true)));
      }}
    >
      <StatusBar style={dark ? "light" : "dark"} />
      {loadError && !apiConfigured ? (
        <View style={{ flex: 1, padding: 24, justifyContent: "center" }}>
          <StatePanel
            title="Your passes couldn’t be opened"
            message="Your saved data is still on this device. Try opening it again."
            action="Retry"
            onAction={reload}
          />
        </View>
      ) : (
        <>
          <View
            style={{ flex: 1 }}
            accessibilityElementsHidden={!launched}
            importantForAccessibility={
              launched ? "auto" : "no-hide-descendants"
            }
            aria-hidden={!launched}
          >
            {!apiConfigured && !onboarded ? (
              <Onboarding />
            ) : (
              <Stack
                screenOptions={{
                  headerShown: false,
                  contentStyle: { backgroundColor: colors.background },
                }}
              />
            )}
          </View>
          {!launched && (
            <View style={StyleSheet.absoluteFill}>
              <Launch started={visible} onDone={done} />
            </View>
          )}
        </>
      )}
    </View>
  );
}
export default function RootLayout() {
  return (
    <ThemeProvider>
      <QueryClientProvider client={queryClient}>
        {apiConfigured && <SessionRuntime />}
        {apiConfigured && <GuestSessionRuntime />}
        <DemoProvider>
          <Content />
        </DemoProvider>
      </QueryClientProvider>
    </ThemeProvider>
  );
}
