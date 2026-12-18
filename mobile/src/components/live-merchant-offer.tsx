import { useEffect, useRef, useState } from "react";
import { Text, View } from "react-native";
import AsyncStorage from "@react-native-async-storage/async-storage";
import * as Crypto from "expo-crypto";
import { useRouter, type Href } from "expo-router";
import {
  ApiError,
  apiConfigured,
  apiOrigin,
  ckbFromShannons,
  getApiConfigurationError,
  getOffer,
  type CreateMerchantOfferInput,
  type Offer,
} from "../data/api";
import {
  buildMerchantOfferInput,
  emptyMerchantOfferForm,
  isPendingMerchantOffer,
  matchesMerchantOffer,
  merchantOfferPendingKey,
  validateMerchantOfferDetails,
  type MerchantOfferForm,
  type PendingMerchantOffer,
} from "../data/merchant-offer";
import { useCreateMerchantOffer } from "../hooks/use-account";
import { useSessionStore } from "../state/session";
import { useTheme } from "../theme";
import { Button, StatePanel } from "./ui";
import { ErrorText, Field, Page } from "./screens";

const activeSubmissions = new Set<string>();

function Detail({ label, value }: { label: string; value: string | null | undefined }) {
  const { ui } = useTheme();
  return <Text style={ui.body}>{label} · {value || "Not provided"}</Text>;
}

function redemptionDate(value: string | null) {
  return value ? new Date(value).toLocaleString() : "Not provided";
}

type MerchantSession = NonNullable<ReturnType<typeof useSessionStore.getState>["session"]>;
type MerchantSessionStatus = ReturnType<typeof useSessionStore.getState>["status"];

export function LiveMerchantOffer() {
  const session = useSessionStore((state) => state.session);
  const sessionStatus = useSessionStore((state) => state.status);
  return <MerchantOfferFlow key={session?.user.id ?? "anonymous"} session={session} sessionStatus={sessionStatus} />;
}

function MerchantOfferFlow({ session, sessionStatus }: { session: MerchantSession | null; sessionStatus: MerchantSessionStatus }) {
  const { ui } = useTheme();
  const router = useRouter();
  const create = useCreateMerchantOffer();
  const [form, setForm] = useState<MerchantOfferForm>(emptyMerchantOfferForm);
  const [step, setStep] = useState<1 | 2 | 3>(1);
  const [review, setReview] = useState<CreateMerchantOfferInput | null>(null);
  const [record, setRecord] = useState<PendingMerchantOffer | null>(null);
  const [blocked, setBlocked] = useState(false);
  const [loadedScope, setLoadedScope] = useState("");
  const [loadError, setLoadError] = useState("");
  const [loadAttempt, setLoadAttempt] = useState(0);
  const [error, setError] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [completed, setCompleted] = useState<{ offer: Offer; storageKey: string } | null>(null);
  const accountId = session?.user.id ?? "";
  const lock = useRef(false);
  const storageKey = session ? merchantOfferPendingKey(apiOrigin, accountId) : "";
  const loadScope = session ? `${storageKey}:${session.id}:${loadAttempt}` : "";
  const storageReady = Boolean(session && loadedScope === loadScope);

  useEffect(() => {
    let active = true;
    if (!session) return () => { active = false; };

    AsyncStorage.getItem(storageKey).then((raw) => {
      if (!active) return;
      setRecord(null);
      setReview(null);
      setBlocked(false);
      setLoadError("");
      setCompleted(null);
      setError("");
      setStep(1);
      if (raw) {
        let value: unknown;
        try { value = JSON.parse(raw); } catch { value = null; }
        if (isPendingMerchantOffer(value, apiOrigin, accountId)) {
          setRecord(value);
          setReview(value.input);
          setStep(3);
        } else {
          setBlocked(true);
          setLoadError("A saved Offer retry record is invalid. It was kept so a possibly created Offer is not duplicated.");
        }
      }
      setLoadedScope(loadScope);
    }).catch(() => {
      if (active) {
        setRecord(null);
        setReview(null);
        setBlocked(false);
        setCompleted(null);
        setLoadError("A saved Offer request could not be checked on this device.");
        setLoadedScope(loadScope);
      }
    });
    return () => { active = false; };
  }, [storageKey, accountId, session, loadAttempt, loadScope]);

  function update<K extends keyof MerchantOfferForm>(field: K, value: MerchantOfferForm[K]) {
    setError("");
    setForm((current) => ({ ...current, [field]: value }));
  }

  function showReview() {
    try {
      setError("");
      setReview(buildMerchantOfferInput(form));
      setStep(3);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Check the Offer details.");
    }
  }

  function goToResult(offer: Offer) {
    if (offer.status === "available") router.replace(`/offers/${offer.id}` as Href);
    else router.replace("/(tabs)/assets" as Href);
  }

  async function finish(recordToFinish: PendingMerchantOffer, offer: Offer, key: string) {
    if (!matchesMerchantOffer(offer, recordToFinish, accountId)) {
      setError("The server response doesn’t match this saved request. The retry record is kept for a safe review.");
      return;
    }
    try {
      await AsyncStorage.removeItem(key);
      setRecord(null);
      setCompleted(null);
      goToResult(offer);
    } catch {
      setCompleted({ offer, storageKey: key });
      setError("Offer created. This device couldn’t clear the saved retry record yet; retry cleanup before creating another Offer.");
    }
  }

  async function retryCleanup() {
    if (!completed) return;
    try {
      await AsyncStorage.removeItem(completed.storageKey);
      const offer = completed.offer;
      setRecord(null);
      setCompleted(null);
      setError("");
      goToResult(offer);
    } catch {
      setError("The retry record still couldn’t be cleared. Try again before creating another Offer.");
    }
  }

  async function send(saved: PendingMerchantOffer, key: string, alreadyLocked = false) {
    if (!session || (!alreadyLocked && (lock.current || activeSubmissions.has(key)))) {
      setError("This saved Offer request is already being submitted. Wait for it to finish before retrying.");
      return;
    }
    if (!alreadyLocked) {
      lock.current = true;
      activeSubmissions.add(key);
      setSubmitting(true);
    }
    setError("");
    const previouslyAttempted = saved.attempted;
    const attempt = { ...saved, attempted: true };
    setRecord(attempt);
    try {
      await AsyncStorage.setItem(key, JSON.stringify(attempt));
    } catch {
      setRecord(saved);
      setError("This device couldn’t save the retry state, so the Offer was not sent.");
      lock.current = false;
      activeSubmissions.delete(key);
      setSubmitting(false);
      return;
    }

    try {
      if (useSessionStore.getState().session?.id !== session.id) throw new Error("This account session is no longer active.");
      const offer = await create.mutateAsync({ key: saved.key, input: saved.input });
      await finish(saved, offer, key);
    } catch (cause) {
      if (cause instanceof ApiError && cause.status === 409) {
        try {
          const existing = await getOffer(saved.key);
          await finish(saved, existing, key);
        } catch {
          setError("The Offer could not be matched to this saved request. It remains saved; retry with the same request after checking its status.");
        }
      } else if (!previouslyAttempted && cause instanceof ApiError && [400, 413, 422].includes(cause.status ?? 0)) {
        try {
          await AsyncStorage.removeItem(key);
          setRecord(null);
          setReview(null);
          setStep(2);
          setError(cause.message);
        } catch {
          setError("The server rejected this request, but the saved record couldn’t be cleared. Retry this exact request before editing it.");
        }
      } else {
        setError(cause instanceof Error ? cause.message : "The result is unclear. Retry the saved Offer request.");
      }
    } finally {
      lock.current = false;
      activeSubmissions.delete(key);
      setSubmitting(false);
    }
  }

  async function confirm() {
    if (!session || !review || record || !storageReady || lock.current) return;
    if (activeSubmissions.has(storageKey)) return;
    lock.current = true;
    activeSubmissions.add(storageKey);
    setSubmitting(true);
    const saved: PendingMerchantOffer = {
      version: 1,
      accountId,
      apiOrigin,
      key: Crypto.randomUUID(),
      input: review,
      attempted: false,
    };
    try {
      await AsyncStorage.setItem(storageKey, JSON.stringify(saved));
      setRecord(saved);
      await send(saved, storageKey, true);
    } catch {
      setError("This device couldn’t save a safe retry record, so the Offer was not submitted.");
    } finally {
      lock.current = false;
      activeSubmissions.delete(storageKey);
      setSubmitting(false);
    }
  }

  const detailsError = validateMerchantOfferDetails(form);
  const configurationError = getApiConfigurationError();
  return (
    <Page title="Create Offer" back showNotifications={false}>
      {!apiConfigured ? (
        <StatePanel title="Live publishing unavailable" message="Set EXPO_PUBLIC_API_URL to use merchant Offer publishing." />
      ) : configurationError ? (
        <StatePanel title="API URL needs attention" message={configurationError} />
      ) : !session ? (
        <StatePanel
          title={sessionStatus === "restoring" ? "Checking your account" : "Sign in to create an Offer"}
          message={sessionStatus === "restoring" ? "One moment." : "Sign in to publish a new Pass and Offer."}
          action={sessionStatus === "restoring" ? undefined : "Sign in"}
          onAction={sessionStatus === "restoring" ? undefined : () => router.push("/sign-in")}
        />
      ) : !storageReady ? (
        <StatePanel title="Checking saved Offer request" message="One moment." />
      ) : loadError ? (
        <StatePanel
          title={blocked ? "Saved Offer request needs recovery" : "Saved Offer request unavailable"}
          message={loadError}
          action={blocked ? undefined : "Retry"}
          onAction={blocked ? undefined : () => { setLoadedScope(""); setLoadAttempt((value) => value + 1); }}
        />
      ) : completed ? (
        <>
          <StatePanel title="Offer created" message="The saved retry record still needs cleanup before another Offer can be created." />
          <ErrorText text={error} />
          <Button label="Retry cleanup" onPress={() => void retryCleanup()} />
        </>
      ) : record ? (
        <>
          <Text style={ui.body}>This account has a saved Offer request. Review it and retry using the same request ID.</Text>
          {review ? <MerchantOfferReview input={review} /> : null}
          <ErrorText text={error} />
          <Button label={submitting ? "Checking Offer…" : "Retry saved Offer"} disabled={submitting} onPress={() => void send(record, storageKey)} />
          <Button label="My Passes" secondary disabled={submitting} onPress={() => router.replace("/(tabs)/assets" as Href)} />
        </>
      ) : step === 1 ? (
        <>
          <Text style={ui.muted}>Step 1 of 3 · Offer and merchant details</Text>
          <Field label="Offer title" value={form.title} onChange={(value) => update("title", value)} />
          <Field label="Description (optional)" value={form.description} onChange={(value) => update("description", value)} multiline />
          <Field label="Merchant name" value={form.merchantName} onChange={(value) => update("merchantName", value)} />
          <Field label="Merchant location (optional)" value={form.merchantLocation} onChange={(value) => update("merchantLocation", value)} />
          <Field label="City (optional)" value={form.city} onChange={(value) => update("city", value)} />
          <Field label="Categories (optional, comma-separated)" value={form.categories} onChange={(value) => update("categories", value)} />
          <Text style={ui.muted}>Merchant details are displayed as supplied and are not verified by Reworth.</Text>
          <ErrorText text={error || detailsError || ""} />
          <Button label="Continue to value and dates" disabled={Boolean(detailsError)} onPress={() => { setError(""); setStep(2); }} />
        </>
      ) : step === 2 ? (
        <>
          <Text style={ui.muted}>Step 2 of 3 · Pass value and redemption terms</Text>
          <Field label="Price (CKB)" value={form.price} onChange={(value) => update("price", value)} keyboardType="decimal-pad" autoCapitalize="none" autoCorrect={false} />
          <Field label="Currency shown with Pass details (optional)" value={form.currency} onChange={(value) => update("currency", value)} autoCapitalize="characters" autoCorrect={false} />
          <Field label="Pass unit" value={form.unit} onChange={(value) => update("unit", value)} />
          <Field label="Available quantity" value={form.remaining} onChange={(value) => update("remaining", value)} keyboardType="number-pad" autoCapitalize="none" autoCorrect={false} />
          <Text style={ui.body}>Offer validity</Text>
          <View style={[ui.row, { flexWrap: "wrap" }]}>
            {([1, 7, 30] as const).map((days) => (
              <Button key={days} label={`${days} day${days === 1 ? "" : "s"}`} secondary={form.validityDays !== days} onPress={() => update("validityDays", days)} />
            ))}
          </View>
          <Field label="Redemption instructions (optional)" value={form.redemption} onChange={(value) => update("redemption", value)} multiline />
          <Field label="Restrictions (optional)" value={form.restrictions} onChange={(value) => update("restrictions", value)} multiline />
          <Field label="Redemption starts (optional, RFC3339 with timezone)" value={form.redemptionStartAt} onChange={(value) => update("redemptionStartAt", value)} autoCapitalize="none" autoCorrect={false} />
          <Field label="Redemption ends (optional, RFC3339 with timezone)" value={form.redemptionEndAt} onChange={(value) => update("redemptionEndAt", value)} autoCapitalize="none" autoCorrect={false} />
          <Text style={ui.muted}>Example date: 2027-01-28T09:00:00+01:00. The Offer expires separately from its redemption window.</Text>
          <ErrorText text={error} />
          <Button label="Review Offer" onPress={showReview} />
          <Button label="Back to details" secondary onPress={() => { setError(""); setStep(1); }} />
        </>
      ) : review ? (
        <>
          <Text style={ui.muted}>Step 3 of 3 · Review before publishing</Text>
          <MerchantOfferReview input={review} />
          <Text style={ui.muted}>This creates a new unit-based Pass, its initial credential, and a public Offer. Merchant details remain unverified.</Text>
          <ErrorText text={error} />
          <Button label="Edit value and dates" secondary onPress={() => { setError(""); setStep(2); }} />
          <Button label="Edit Offer details" secondary onPress={() => { setError(""); setStep(1); }} />
          <Button label={submitting ? "Publishing Offer…" : "Confirm and publish"} disabled={submitting || !storageReady} onPress={() => void confirm()} />
        </>
      ) : null}
    </Page>
  );
}

function MerchantOfferReview({ input }: { input: CreateMerchantOfferInput }) {
  const { ui } = useTheme();
  return (
    <View style={[ui.panel, { gap: 8 }]}>
      <Text style={ui.heading}>{input.title}</Text>
      <Detail label="Description" value={input.description} />
      <Detail label="Merchant" value={input.merchant.name} />
      <Detail label="Location" value={input.merchant.location} />
      <Detail label="City" value={input.city} />
      <Detail label="Categories" value={input.categories.join(", ")} />
      <Detail label="Pass value" value={`${input.remaining} ${input.unit}`} />
      <Detail label="Price" value={`${ckbFromShannons(input.amount_shannons)} CKB`} />
      <Detail label="Pass currency" value={input.currency} />
      <Detail label="Offer expires" value={new Date(input.expires_at).toLocaleString()} />
      <Detail label="Redemption" value={input.redemption} />
      <Detail label="Restrictions" value={input.restrictions} />
      <Detail label="Redemption starts" value={redemptionDate(input.redemption_start_at)} />
      <Detail label="Redemption ends" value={redemptionDate(input.redemption_end_at)} />
    </View>
  );
}
