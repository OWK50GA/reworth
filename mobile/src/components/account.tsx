import { useCallback, useState } from "react";
import { Text, View } from "react-native";
import AsyncStorage from "@react-native-async-storage/async-storage";
import Constants from "expo-constants";
import { useFocusEffect, useRouter } from "expo-router";
import { ApiError, type OnboardingStatus } from "../data/api";
import { useOnboarding, useSavedSearches, useSaveOnboarding } from "../hooks/use-account";
import { useSessionStore } from "../state/session";
import { useTheme } from "../theme";
import { TradeRecoveryLinks } from "./live-checkout";
import { Page, Field, ErrorText } from "./screens";
import { Button, StatePanel } from "./ui";

const guestOnboardingKey = "reworth.guest-onboarding.v1";
type GuestOnboarding = { version: 1; status: OnboardingStatus };

export function AppearanceChoices({ showError = true }: { showError?: boolean }) {
  const { ui, appearance, setAppearance, storageError } = useTheme();
  return (
    <View style={{ gap: 10 }}>
      <View style={[ui.row, { flexWrap: "wrap" }]}>
        {(["system", "light", "dark"] as const).map((choice) => (
          <Button
            key={choice}
            secondary={appearance !== choice}
            label={`${appearance === choice ? "✓ " : ""}${choice[0].toUpperCase()}${choice.slice(1)}`}
            onPress={() => setAppearance(choice)}
          />
        ))}
      </View>
      {showError && !!storageError && <ErrorText text={storageError} />}
    </View>
  );
}

export function AccountAuthScreen({ mode }: { mode: "sign-in" | "register" }) {
  const { ui } = useTheme();
  const router = useRouter();
  const authenticate = useSessionStore((state) => state.authenticate);
  const status = useSessionStore((state) => state.status);
  const storeError = useSessionStore((state) => state.error);
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [validation, setValidation] = useState("");
  const signingIn = mode === "sign-in";
  async function submit() {
    setValidation("");
    const cleanEmail = email.trim();
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(cleanEmail)) {
      setValidation("Enter a valid email address.");
      return;
    }
    if (!password || (mode === "register" && Array.from(password).length < 6)) {
      setValidation(mode === "register" ? "Use a password with at least 6 characters." : "Enter your password.");
      return;
    }
    setBusy(true);
    try {
      await authenticate(mode, cleanEmail, password);
      if (useSessionStore.getState().session) {
        if (router.canGoBack()) router.back();
        else router.replace("/");
      }
    } catch {
      // The session store keeps the server's safe error message for this form.
    } finally { setBusy(false); }
  }
  return (
    <Page title={signingIn ? "Sign in" : "Create account"} back showNotifications={false}>
      <Text style={ui.body}>{signingIn ? "Sign in to manage your Reworth preferences and saved searches." : "Create an account to save preferences and searches across your devices."}</Text>
      <Field label="Email" value={email} onChange={setEmail} keyboardType="email-address" autoCapitalize="none" autoCorrect={false} />
      <Field label="Password" value={password} onChange={setPassword} secureTextEntry autoCapitalize="none" autoCorrect={false} />
      {!signingIn && <Text style={ui.muted}>Use at least 6 characters. Your password is sent only to Reworth for account authentication.</Text>}
      <ErrorText text={validation || (status === "anonymous" ? storeError : "")} />
      <Button label={busy ? "Please wait…" : signingIn ? "Sign in" : "Create account"} disabled={busy} onPress={() => void submit()} />
      <Button secondary label={signingIn ? "Create an account" : "I already have an account"} disabled={busy} onPress={() => router.replace(signingIn ? "/register" : "/sign-in")} />
    </Page>
  );
}

export function LiveProfile() {
  const { ui } = useTheme();
  const router = useRouter();
  const status = useSessionStore((state) => state.status);
  const session = useSessionStore((state) => state.session);
  const error = useSessionStore((state) => state.error);
  const restore = useSessionStore((state) => state.restoreSession);
  const signOut = useSessionStore((state) => state.signOut);
  const onboarding = useOnboarding();
  const searches = useSavedSearches();
  const applyProgress = useSaveOnboarding();
  const [guestProgress, setGuestProgress] = useState<GuestOnboarding | null>(null);
  useFocusEffect(useCallback(() => {
    let active = true;
    AsyncStorage.getItem(guestOnboardingKey).then((value) => {
      if (!active) return;
      if (!value) { setGuestProgress(null); return; }
      try {
        const parsed: unknown = JSON.parse(value);
        if (typeof parsed === "object" && parsed !== null && "version" in parsed && "status" in parsed && parsed.version === 1 && ["not_started", "in_progress", "completed", "skipped"].includes(String(parsed.status))) setGuestProgress(parsed as GuestOnboarding);
        else setGuestProgress(null);
      } catch { /* Ignore an unreadable guest-only progress record. */ }
    }).catch(() => {});
    return () => { active = false; };
  }, []));
  async function applyGuestProgress() {
    if (!guestProgress) return;
    try {
      await applyProgress.mutateAsync(guestProgress.status);
      await AsyncStorage.removeItem(guestOnboardingKey);
      setGuestProgress(null);
    } catch { /* The screen keeps the guest choice and exposes retry. */ }
  }
  return (
    <Page title="Profile" showNotifications={false}>
      <View style={ui.panel}>
        <Text style={ui.heading}>Appearance</Text>
        <AppearanceChoices />
      </View>
      {status === "restoring" ? (
        <StatePanel title="Checking your account" message="Your saved session is being checked securely." />
      ) : status === "error" ? (
        <View style={ui.panel}>
          <Text style={ui.heading}>Your session couldn’t be checked</Text>
          <Text style={ui.body}>{error}</Text>
          <Button label="Retry" onPress={() => void restore()} />
          <Button secondary label="Sign out on this device" onPress={() => void signOut()} />
        </View>
      ) : !session ? (
        <View style={ui.panel}>
          <Text style={ui.heading}>Your Reworth account</Text>
          <Text style={ui.body}>Sign in to manage your preferences and saved searches. You can browse Offers without an account.</Text>
          {!!error && <ErrorText text={error} />}
          <Button label="Sign in" onPress={() => router.push("/sign-in")} />
          <Button secondary label="Create account" onPress={() => router.push("/register")} />
          <Button secondary label="Review how Reworth works" onPress={() => router.push("/onboarding")} />
        </View>
      ) : (
        <>
          <TradeRecoveryLinks />
          <View style={ui.panel}>
            <Text style={ui.heading}>{session.user.email}</Text>
            <Text style={ui.muted}>Signed in</Text>
            {!!error && <ErrorText text={error} />}
            <Button secondary label="Sign out" onPress={() => void signOut()} />
          </View>
          <View style={ui.panel}>
            <Text style={ui.heading}>Your account</Text>
            <Button secondary label="Preferences" onPress={() => router.push("/preferences")} />
            <Button secondary label={searches.data ? `Saved searches · ${searches.data.length}` : "Saved searches"} onPress={() => router.push("/saved-searches")} />
            <Button secondary label="Review how Reworth works" onPress={() => router.push("/onboarding")} />
          </View>
          {guestProgress && onboarding.data?.status === "not_started" && (
            <View style={ui.panel}>
              <Text style={ui.heading}>Saved onboarding choice</Text>
              <Text style={ui.body}>You made this choice before signing in. Apply it to this account?</Text>
              <Button label={applyProgress.isPending ? "Saving…" : "Apply saved choice"} disabled={applyProgress.isPending} onPress={() => void applyGuestProgress()} />
              {applyProgress.isError && <ErrorText text="Couldn’t save that choice. Your saved copy is still on this device." />}
            </View>
          )}
        </>
      )}
      <View style={ui.panel}>
        <Text style={ui.heading}>Help</Text>
        <Text style={ui.body}>My Passes shows Passes owned by this account. Open an available Pass without an Offer to publish it as an Offer.</Text>
        <Text style={ui.body}>Appearance is stored on this device. Account preferences, currency choices, and saved searches are stored with your account.</Text>
        <Text style={ui.body}>Checkout and Offer cancellation are not available yet.</Text>
        <Text style={ui.muted}>Merchant following is not available until a merchant catalogue is connected.</Text>
      </View>
      <View style={ui.panel}>
        <Text style={ui.heading}>About Reworth</Text>
        <Text style={ui.body}>Reworth {Constants.expoConfig?.version ?? ""}</Text>
        <Text style={ui.muted}>Discover and pass on unused prepaid services.</Text>
      </View>
    </Page>
  );
}

export function AccountOnboarding() {
  const { ui } = useTheme();
  const router = useRouter();
  const session = useSessionStore((state) => state.session);
  const query = useOnboarding();
  const save = useSaveOnboarding();
  const [step, setStep] = useState(0);
  const [error, setError] = useState("");
  const cards = [
    ["Passes", "A Pass is a prepaid service, ticket, membership, subscription, or credit that you can use later."],
    ["Offers", "An Offer is a Pass someone has made available for another member to buy."],
    ["Resale", "Resale lets you transfer an eligible Pass you own to someone else through Reworth. The seller’s access is changed only after the payment flow is confirmed."],
    ["Redemption", "Redemption is using a Pass. A redeemed Pass cannot be used again in this MVP."],
  ];
  async function finish(value: OnboardingStatus) {
    setError("");
    const alreadyTerminal = query.data?.status === "completed" || query.data?.status === "skipped";
    if (session && !alreadyTerminal) {
      try { await save.mutateAsync(value); }
      catch (e) {
        await AsyncStorage.setItem(guestOnboardingKey, JSON.stringify({ version: 1, status: value })).catch(() => {});
        setError(e instanceof Error ? `${e.message} Your choice is saved on this device; you can apply it from Profile later.` : "Your choice is saved on this device; you can apply it from Profile later.");
      }
    } else if (!session) {
      await AsyncStorage.setItem(guestOnboardingKey, JSON.stringify({ version: 1, status: value })).catch(() => setError("Couldn’t save this choice on your device."));
    }
    if (router.canGoBack()) router.back();
    else router.replace("/");
  }
  async function next() {
    setError("");
    if (step === cards.length - 1) return finish("completed");
    if (session && query.data?.status !== "completed" && query.data?.status !== "skipped") {
      try { await save.mutateAsync("in_progress"); }
      catch (e) { setError(e instanceof Error ? e.message : "Couldn’t save your progress."); return; }
    } else if (!session) {
      await AsyncStorage.setItem(guestOnboardingKey, JSON.stringify({ version: 1, status: "in_progress" })).catch(() => {});
    }
    setStep((current) => current + 1);
  }
  if (session && query.isPending) return <Page title="How Reworth works" back><StatePanel title="Loading your progress" message="One moment." /></Page>;
  if (session && query.isError) return <Page title="How Reworth works" back><StatePanel title="Progress couldn’t be loaded" message={query.error.message} action="Retry" onAction={() => void query.refetch()} /></Page>;
  return (
    <Page title="How Reworth works" back showNotifications={false}>
      <Text accessibilityRole="text" style={ui.eyebrow}>STEP {step + 1} OF {cards.length}</Text>
      <View accessibilityRole="progressbar" accessibilityValue={{ min: 1, max: cards.length, now: step + 1 }} style={{ height: 5, backgroundColor: "#D8D1C1", borderRadius: 4 }}><View style={{ height: 5, width: `${((step + 1) / cards.length) * 100}%`, backgroundColor: "#14281D", borderRadius: 4 }} /></View>
      <Text style={ui.title}>{cards[step][0]}</Text>
      <Text style={ui.body}>{cards[step][1]}</Text>
      <ErrorText text={error} />
      <Button label={save.isPending ? "Saving…" : step === cards.length - 1 ? "Finish" : "Continue"} disabled={save.isPending} onPress={() => void next()} />
      <Button secondary label="Skip" disabled={save.isPending} onPress={() => void finish("skipped")} />
      {session && <Text style={ui.muted}>You can browse Offers without completing this introduction.</Text>}
    </Page>
  );
}

export function formatApiError(error: unknown) {
  if (error instanceof ApiError && error.status === 422) return error.message;
  return error instanceof Error ? error.message : "Couldn’t save your changes. Try again.";
}
