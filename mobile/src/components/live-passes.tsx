import { useEffect, useRef, useState } from "react";
import { Text, View } from "react-native";
import AsyncStorage from "@react-native-async-storage/async-storage";
import * as Crypto from "expo-crypto";
import { useLocalSearchParams, useRouter, type Href } from "expo-router";
import { useOwnedPass, useOwnedPasses, usePublishOffer, useRedeemPass } from "../hooks/use-account";
import { apiOrigin, ApiError, ckbFromShannons, isOfferId, shannonsFromCkb, type OwnedPass, type PublishOfferInput } from "../data/api";
import { useSessionStore } from "../state/session";
import { useGuestSessionStore } from "../state/guest-session";
import { useGuestPass, useGuestPasses, useGuestRedeemPass } from "../hooks/use-guest";
import { listGuestTradeRecoveries, type GuestTradeRecovery } from "../data/trade-recovery";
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

function GuestCheckoutRecoveries({ sessionId }: { sessionId: string }) {
  const { ui } = useTheme();
  const router = useRouter();
  const [records, setRecords] = useState<GuestTradeRecovery[]>([]);
  const [loadedSession, setLoadedSession] = useState("");
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let active = true;
    listGuestTradeRecoveries(apiOrigin, sessionId).then((saved) => {
      if (active) { setRecords(saved); setError(""); setLoadedSession(sessionId); }
    }).catch(() => {
      if (active) { setError("Saved guest checkout details couldn’t be read."); setLoadedSession(sessionId); }
    });
    return () => { active = false; };
  }, [sessionId, attempt]);

  if (loadedSession !== sessionId) return <StatePanel title="Checking guest checkouts" message="One moment." />;
  if (error) return <StatePanel title="Guest checkouts unavailable" message={error} action="Retry" onAction={() => setAttempt((value) => value + 1)} />;
  if (!records.length) return null;
  return (
    <View style={{ gap: 10 }}>
      <Text style={ui.heading}>Guest checkouts</Text>
      {records.map((record) => (
        <View key={record.tradeId} style={ui.panel}>
          <Text style={ui.body}>Checkout · {record.tradeId.slice(0, 8).toUpperCase()}</Text>
          <Text style={ui.muted}>{new Date(record.createdAt).toLocaleString()}</Text>
          <Button label="Resume guest checkout" secondary onPress={() => router.push(`/guest-transaction/${record.tradeId}` as Href)} />
        </View>
      ))}
    </View>
  );
}

function LinkedGuestPasses() {
  const { ui } = useTheme();
  const router = useRouter();
  const guest = useGuestSessionStore((state) => state.session);
  const query = useGuestPasses(Boolean(guest));
  const passes = query.data?.pages.flatMap((page) => page.items) ?? [];
  if (!guest) return null;
  return (
    <View style={{ gap: 10 }}>
      <Text style={ui.heading}>Guest Passes</Text>
      {query.isPending ? <StatePanel title="Loading guest Passes" message="One moment." />
        : query.isError && !query.data ? <StatePanel title="Guest Passes unavailable" message={query.error.message} action="Retry" onAction={() => void query.refetch()} />
          : passes.length === 0 ? <Text style={ui.muted}>No Passes are attached to this guest checkout yet.</Text>
            : passes.map((pass) => (
              <View key={pass.id} style={ui.panel}>
                <Text style={ui.heading}>Pass · {pass.id.slice(0, 8).toUpperCase()}</Text>
                <Text style={ui.muted}>{passStatus(pass.status)}{pass.listing_id ? " · Offer created" : ""}</Text>
                <Button label="View guest Pass" secondary onPress={() => router.push({ pathname: "/asset/[id]", params: { id: pass.id, guest: "1" } })} />
              </View>
            ))}
      {query.hasNextPage ? <Button label={query.isFetchingNextPage ? "Loading…" : "Load more guest Passes"} disabled={query.isFetchingNextPage} onPress={() => void query.fetchNextPage()} secondary /> : null}
    </View>
  );
}

export function LivePasses() {
  const { ui } = useTheme();
  const router = useRouter();
  const session = useSessionStore((state) => state.session);
  const guest = useGuestSessionStore((state) => state.session);
  const guestState = useGuestSessionStore((state) => state.status);
  const accountQuery = useOwnedPasses();
  const guestQuery = useGuestPasses(!session);
  const query = session ? accountQuery : guestQuery;
  const passes = query.data?.pages.flatMap((page) => page.items) ?? [];
  return (
    <Page title="My Passes" showNotifications={false}>
      <Button label="Create Offer" onPress={() => router.push("/sell/new" as Href)} />
      {guest ? <GuestCheckoutRecoveries sessionId={guest.session_id} /> : null}
      {!session && guestState === "restoring" ? (
        <StatePanel title="Checking guest Passes" message="One moment." />
      ) : !session && !guest ? (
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
              <Button label="View Pass" secondary onPress={() => router.push(session ? `/asset/${pass.id}` as Href : { pathname: "/asset/[id]", params: { id: pass.id, guest: "1" } })} />
            </View>
          ))}
          {query.hasNextPage && <Button label={query.isFetchingNextPage ? "Loading…" : "Load more Passes"} disabled={query.isFetchingNextPage} onPress={() => void query.fetchNextPage()} secondary />}
          <Button label="Refresh Passes" secondary onPress={() => void query.refetch()} />
        </>
      )}
      {session && guest ? <LinkedGuestPasses /> : null}
    </Page>
  );
}

export function LivePassDetails() {
  const { id, guest: guestParam } = useLocalSearchParams<{ id: string; guest?: string }>();
  const { ui } = useTheme();
  const router = useRouter();
  const guestMode = guestParam === "1";
  const accountQuery = useOwnedPass(id, !guestMode);
  const guestQuery = useGuestPass(id, guestMode);
  const query = guestMode ? guestQuery : accountQuery;
  const pass = query.data;
  const redeemPath = guestMode ? `/redeem/${id}?guest=1` : `/redeem/${id}`;
  return (
    <Page title="Your Pass" back showNotifications={false}>
      {query.isPending ? <StatePanel title="Loading Pass" message="One moment." /> : query.isError ? <StatePanel title="Pass unavailable" message="This Pass could not be loaded for your account." action="Retry" onAction={() => void query.refetch()} /> : pass ? (
        <>
          <View style={ui.panel}>
            <Text style={ui.heading}>Pass · {pass.id.toUpperCase()}</Text>
            <Text style={ui.body}>Status · {passStatus(pass.status)}</Text>
          </View>
          {pass.listing_id ? <Button label="View Offer" onPress={() => router.push(`/offers/${pass.listing_id}` as Href)} /> : null}
          {!guestMode && pass.status === "available" ? (
            <>
              {!pass.listing_id ? <Button label="Create Offer" onPress={() => router.push(`/sell/${pass.id}` as Href)} /> : null}
            </>
          ) : null}
          {pass.status === "available" || pass.status === "sold" ? <Button secondary label="Redeem Pass" onPress={() => router.push(redeemPath as Href)} /> : !pass.listing_id && !guestMode ? (
            <Text style={ui.muted}>Only an available Pass can be published or redeemed.</Text>
          ) : null}
        </>
      ) : <StatePanel title="Pass unavailable" message="This Pass could not be found." />}
    </Page>
  );
}

export function LiveRedeemPass() {
  const { id: rawId, guest: guestParam } = useLocalSearchParams<{ id?: string | string[]; guest?: string }>();
  const id = typeof rawId === "string" && isOfferId(rawId) ? rawId : undefined;
  const guestMode = guestParam === "1";
  const { ui } = useTheme();
  const router = useRouter();
  const session = useSessionStore((state) => state.session);
  const guestSession = useGuestSessionStore((state) => state.session);
  const accountQuery = useOwnedPass(id, !guestMode);
  const guestQuery = useGuestPass(id, guestMode);
  const query = guestMode ? guestQuery : accountQuery;
  const accountRedeem = useRedeemPass();
  const guestRedeem = useGuestRedeemPass();
  const redeem = guestMode ? guestRedeem : accountRedeem;
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState("");
  const pass = query.data;

  async function confirmRedemption() {
    if ((!guestMode && !session) || (guestMode && !guestSession) || !id || !pass || !["available", "sold"].includes(pass.status) || redeem.isPending) return;
    setError("");
    try {
      const result = await redeem.mutateAsync(id);
      if (result.status !== "redeemed") {
        const refreshed = await query.refetch();
        if (refreshed.data?.status !== "redeemed") setError("The server did not confirm that this Pass was redeemed.");
      }
    } catch (cause) {
      const refreshed = await query.refetch();
      if (refreshed.data?.status === "redeemed") return;
      setError(cause instanceof ApiError && cause.status === 409
        ? cause.message || "This Pass cannot be redeemed again."
        : cause instanceof Error ? cause.message : "Redemption could not be confirmed. Check this Pass status and try again.");
    }
  }

  return (
    <Page title="Redeem Pass" back showNotifications={false}>
      {!guestMode && !session ? (
        <StatePanel title="Sign in required" message="Only the Pass owner can redeem it." action="Sign in" onAction={() => router.push("/sign-in")} />
      ) : guestMode && !guestSession ? (
        <StatePanel title="Guest session unavailable" message="Sign in or return to the guest checkout on this device." action="Sign in" onAction={() => router.push("/sign-in")} />
      ) : !id ? (
        <StatePanel title="Pass unavailable" message="This Pass link is invalid." />
      ) : query.isPending ? (
        <StatePanel title="Checking Pass" message="One moment." />
      ) : query.isError ? (
        <StatePanel title="Pass unavailable" message={query.error.message} action="Retry" onAction={() => void query.refetch()} />
      ) : !pass ? (
        <StatePanel title="Pass unavailable" message="This Pass could not be found for your account." />
      ) : pass.status === "redeemed" ? (
        <StatePanel title="Pass already redeemed" message="This Pass has already been marked as redeemed." />
      ) : pass.status !== "available" && pass.status !== "sold" ? (
        <StatePanel title="Pass can’t be redeemed" message={`This Pass is ${pass.status} and is not available for redemption.`} />
      ) : (
        <>
          <View style={ui.panel}>
            <Text style={ui.heading}>Pass · {pass.id.toUpperCase()}</Text>
            <Text style={ui.body}>Confirm that you want to mark this Pass as redeemed. This action cannot be undone.</Text>
            <Text style={ui.muted}>This records redemption with Reworth. It is not a merchant credential or entry code.</Text>
          </View>
          <ErrorText text={error} />
          {!confirming ? (
            <Button label="Redeem Pass" onPress={() => { setError(""); setConfirming(true); }} />
          ) : (
            <>
              <Button label={redeem.isPending ? "Redeeming…" : "Confirm redemption"} disabled={redeem.isPending} onPress={() => void confirmRedemption()} />
              <Button secondary label="Go back" disabled={redeem.isPending} onPress={() => setConfirming(false)} />
            </>
          )}
        </>
      )}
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
