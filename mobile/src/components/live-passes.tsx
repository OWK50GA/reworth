import { useEffect, useRef, useState } from "react";
import { Text, View } from "react-native";
import AsyncStorage from "@react-native-async-storage/async-storage";
import * as Crypto from "expo-crypto";
import { useLocalSearchParams, useRouter, type Href } from "expo-router";
import { useOwnedPass, useOwnedPasses, usePublishOffer } from "../hooks/use-account";
import { apiOrigin, ApiError, ckbFromShannons, isOfferId, shannonsFromCkb, type OwnedPass, type PublishOfferInput } from "../data/api";
import { useSessionStore } from "../state/session";
import { useTheme } from "../theme";
import { Button, StatePanel } from "./ui";
import { ErrorText, Field, Page } from "./screens";

type PendingPublication = {
  version: 1;
  accountId: string;
  apiOrigin: string;
  passId: string;
  key: string;
  input: PublishOfferInput;
};
function pendingKey(origin: string, accountId: string, passId: string) {
  return `reworth.pending-listing.v1:${encodeURIComponent(origin)}:${accountId}:${passId}`;
}
function validPending(value: unknown, accountId: string, passId: string): value is PendingPublication {
  if (typeof value !== "object" || value === null) return false;
  const data = value as Partial<PendingPublication>;
  return data.version === 1 && data.accountId === accountId && data.apiOrigin === apiOrigin && data.passId === passId &&
    typeof data.key === "string" && isOfferId(data.key) && typeof data.input === "object" && data.input !== null &&
    data.input.entitlement_id === passId && typeof data.input.amount_shannons === "string" &&
    /^\d{1,20}$/.test(data.input.amount_shannons) && typeof data.input.expires_at === "string" &&
    Number.isFinite(Date.parse(data.input.expires_at));
}
function passStatus(status: OwnedPass["status"]) {
  return status[0].toUpperCase() + status.slice(1);
}

export function LivePasses() {
  const { ui } = useTheme();
  const router = useRouter();
  const session = useSessionStore((state) => state.session);
  const query = useOwnedPasses();
  const passes = query.data?.pages.flatMap((page) => page.items) ?? [];
  return (
    <Page title="My Passes" showNotifications={false}>
      {!session ? (
        <StatePanel title="Sign in to view your Passes" message="Owned Passes are available to their account holder." action="Sign in" onAction={() => router.push("/sign-in")} />
      ) : query.isPending ? (
        <StatePanel title="Loading your Passes" message="One moment." />
      ) : query.isError && !query.data ? (
        <StatePanel title="Passes couldn’t be loaded" message={query.error.message} action="Retry" onAction={() => void query.refetch()} />
      ) : passes.length === 0 ? (
        <StatePanel title="No Passes yet" message="Passes owned by this account will appear here." action="Refresh" onAction={() => void query.refetch()} />
      ) : (
        <>
          {passes.map((pass) => (
            <View key={pass.id} style={ui.panel}>
              <Text style={ui.heading}>Pass · {pass.id.slice(0, 8).toUpperCase()}</Text>
              <Text style={ui.muted}>{passStatus(pass.status)}{pass.listing_id ? " · Offer created" : ""}</Text>
              <Button label="View Pass" secondary onPress={() => router.push(`/asset/${pass.id}` as Href)} />
            </View>
          ))}
          {query.hasNextPage && <Button label={query.isFetchingNextPage ? "Loading…" : "Load more Passes"} disabled={query.isFetchingNextPage} onPress={() => void query.fetchNextPage()} secondary />}
          <Button label="Refresh Passes" secondary onPress={() => void query.refetch()} />
        </>
      )}
    </Page>
  );
}

export function LivePassDetails() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { ui } = useTheme();
  const router = useRouter();
  const query = useOwnedPass(id);
  const pass = query.data;
  return (
    <Page title="Your Pass" back showNotifications={false}>
      {query.isPending ? <StatePanel title="Loading Pass" message="One moment." /> : query.isError ? <StatePanel title="Pass unavailable" message="This Pass could not be loaded for your account." action="Retry" onAction={() => void query.refetch()} /> : pass ? (
        <>
          <View style={ui.panel}>
            <Text style={ui.heading}>Pass · {pass.id.toUpperCase()}</Text>
            <Text style={ui.body}>Status · {passStatus(pass.status)}</Text>
          </View>
          {pass.listing_id ? (
            <Button label="View Offer" onPress={() => router.push(`/offers/${pass.listing_id}` as Href)} />
          ) : pass.status === "available" ? (
            <Button label="Create Offer" onPress={() => router.push(`/sell/${pass.id}` as Href)} />
          ) : (
            <Text style={ui.muted}>An Offer can be created only from an available Pass without an existing Offer.</Text>
          )}
        </>
      ) : <StatePanel title="Pass unavailable" message="This Pass could not be found." />}
    </Page>
  );
}

export function LiveCreateOffer() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { ui } = useTheme();
  const router = useRouter();
  const session = useSessionStore((state) => state.session);
  const query = useOwnedPass(id);
  const publish = usePublishOffer();
  const [price, setPrice] = useState("");
  const [days, setDays] = useState<1 | 7 | 30>(7);
  const [review, setReview] = useState<PublishOfferInput | null>(null);
  const [pending, setPending] = useState<PendingPublication | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [loadAttempt, setLoadAttempt] = useState(0);
  const loadedKey = useRef("");
  const [error, setError] = useState("");
  const key = session && id ? pendingKey(apiOrigin, session.user.id, id) : "";

  useEffect(() => {
    let active = true;
    if (!key || !session || !id) {
      void Promise.resolve().then(() => { if (active) { loadedKey.current = key; setPending(null); setLoaded(true); } });
      return () => { active = false; };
    }
    AsyncStorage.getItem(key).then((raw) => {
      if (!active) return;
      if (raw) {
        try {
          const value: unknown = JSON.parse(raw);
          if (validPending(value, session.user.id, id)) {
            setPending(value);
            setPriceFromPending(value.input.amount_shannons);
          } else { setPending(null); void AsyncStorage.removeItem(key).catch(() => {}); }
        } catch { setPending(null); void AsyncStorage.removeItem(key).catch(() => {}); }
      } else setPending(null);
      loadedKey.current = key;
      setLoaded(true);
      setError("");
    }).catch(() => {
      if (active) setError("A pending Offer could not be checked on this device.");
    });
    return () => { active = false; };
  }, [key, session, id, loadAttempt]);

  function setPriceFromPending(shannons: string) {
    const whole = shannons.padStart(9, "0");
    const fraction = whole.slice(-8).replace(/0+$/, "");
    setPrice(`${whole.slice(0, -8)}${fraction ? `.${fraction}` : ""}`);
  }

  function reviewOffer() {
    if (!session || !id || !query.data || query.data.status !== "available" || query.data.listing_id) return;
    const amount = shannonsFromCkb(price);
    if (!amount || amount === "0") { setError("Enter a price greater than zero in CKB."); return; }
    setError("");
    setReview({
      entitlement_id: id,
      amount_shannons: amount,
      expires_at: new Date(Date.now() + days * 24 * 60 * 60 * 1000).toISOString(),
    });
  }

  async function confirmPublication() {
    if (!session || !id || !review || !query.data || query.data.status !== "available" || query.data.listing_id) return;
    const record: PendingPublication = { version: 1, accountId: session.user.id, apiOrigin, passId: id, key: Crypto.randomUUID(), input: review };
    try { await AsyncStorage.setItem(key, JSON.stringify(record)); }
    catch { setError("This device couldn’t save a safe retry record, so the Offer was not submitted."); return; }
    setPending(record);
    await send(record);
  }

  async function send(record: PendingPublication) {
    setError("");
    try {
      const offer = await publish.mutateAsync({ key: record.key, input: record.input });
      await AsyncStorage.removeItem(key).catch(() => {});
      router.replace(`/offers/${offer.id}` as Href);
    } catch (cause) {
      if (cause instanceof ApiError && cause.status === 409) {
        const refreshed = await query.refetch();
        const listingId = refreshed.data?.listing_id;
        if (listingId) {
          await AsyncStorage.removeItem(key).catch(() => {});
          router.replace(`/offers/${listingId}` as Href);
          return;
        }
      }
      if (cause instanceof ApiError && cause.status !== undefined && cause.status !== 401 && cause.status < 500) {
        await AsyncStorage.removeItem(key).catch(() => {});
        setPending(null);
      }
      setError(cause instanceof Error ? cause.message : "The result is unclear. Retry with the saved request.");
    }
  }

  const pass = query.data;
  const pendingReady = loaded && loadedKey.current === key;
  const currentPending = pendingReady ? pending : null;
  return (
    <Page title="Create Offer" back showNotifications={false}>
      {!session ? <StatePanel title="Sign in required" message="Sign in to publish a Pass you own." action="Sign in" onAction={() => router.push("/sign-in")} /> : !pendingReady ? error ? <StatePanel title="Saved request couldn’t be checked" message={error} action="Retry" onAction={() => { setError(""); setLoadAttempt((attempt) => attempt + 1); }} /> : <StatePanel title="Checking Pass" message="One moment." /> : query.isPending ? <StatePanel title="Checking Pass" message="One moment." /> : query.isError ? <StatePanel title="Pass unavailable" message={query.error.message} action="Retry" onAction={() => void query.refetch()} /> : !pass ? <StatePanel title="Pass unavailable" message="This Pass could not be found." /> : pass.listing_id ? <StatePanel title="Offer already exists" message="This Pass already has an Offer." action="View Offer" onAction={() => router.replace(`/offers/${pass.listing_id}` as Href)} /> : pass.status !== "available" ? <StatePanel title="Pass isn’t available" message={`This Pass is ${passStatus(pass.status).toLowerCase()} and cannot be published.`} /> : (
        <>
          <Text style={ui.heading}>Pass · {pass.id.toUpperCase()}</Text>
          {currentPending ? (
            <View style={ui.panel}>
              <Text style={ui.body}>A publication request is saved for this Pass.</Text>
              <Text style={ui.muted}>{`${ckbFromShannons(currentPending.input.amount_shannons)} CKB · Expires ${new Date(currentPending.input.expires_at).toLocaleString()}`}</Text>
            </View>
          ) : review ? (
            <View style={ui.panel}>
              <Text style={ui.heading}>Review your Offer</Text>
              <Text style={ui.body}>Price · {ckbFromShannons(review.amount_shannons)} CKB</Text>
              <Text style={ui.body}>Expires · {new Date(review.expires_at).toLocaleString()}</Text>
              <Button secondary label="Edit Offer" onPress={() => setReview(null)} />
            </View>
          ) : (
            <>
              <Field label="Offer price (CKB)" value={price} onChange={(value) => { setPrice(value); setReview(null); }} keyboardType="decimal-pad" />
              <Text style={ui.body}>Offer validity</Text>
              <View style={[ui.row, { flexWrap: "wrap" }]}>
                {([1, 7, 30] as const).map((value) => <Button key={value} label={`${value} day${value === 1 ? "" : "s"}`} secondary={days !== value} onPress={() => { setDays(value); setReview(null); }} />)}
              </View>
              <Text style={ui.muted}>The Offer expires {new Date(Date.now() + days * 24 * 60 * 60 * 1000).toLocaleString()}.</Text>
            </>
          )}
          <ErrorText text={error} />
          {currentPending ? <Button label={publish.isPending ? "Retrying…" : "Retry publishing"} disabled={publish.isPending} onPress={() => void send(currentPending)} /> : review ? <Button label={publish.isPending ? "Publishing…" : "Confirm and publish"} disabled={publish.isPending} onPress={() => void confirmPublication()} /> : <Button label="Review Offer" onPress={reviewOffer} />}
        </>
      )}
    </Page>
  );
}
