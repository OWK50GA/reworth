import { useCallback, useEffect, useRef, useState } from "react";
import { AppState, Text, View } from "react-native";
import * as Crypto from "expo-crypto";
import { useFocusEffect, useLocalSearchParams, useRouter, type Href } from "expo-router";
import { apiOrigin, ApiError, formatShannons, isOfferId, type CreateTradeInput, type Trade } from "../data/api";
import { findTradeRecovery, listTradeRecoveries, readTradeRecovery, removeTradeRecovery, saveTradeRecovery } from "../data/trade-recovery";
import type { TradeRecovery } from "../data/trade-recovery";
import { accountKey, useCancelTrade, useCreateTrade, useTrade } from "../hooks/use-account";
import { useOffer } from "../hooks/use-offers";
import { useNow } from "../hooks/use-marketplace";
import { queryClient } from "../query-client";
import { useSessionStore } from "../state/session";
import { useTheme } from "../theme";
import { Button, StatePanel } from "./ui";
import { ErrorText, Page } from "./screens";

function signIn(router: ReturnType<typeof useRouter>) { router.push("/sign-in"); }
function belongsToTrade(trade: Trade, record: TradeRecovery, buyerId: string) {
  return trade.id === record.tradeId && trade.listing_id === record.listingId &&
    trade.amount_shannons === record.amountShannons && trade.buyer_id === buyerId;
}

export function LiveCheckout() {
  const { id } = useLocalSearchParams<{ id?: string | string[] }>();
  const listingId = typeof id === "string" ? id : undefined;
  const { ui } = useTheme();
  const router = useRouter();
  const sessionState = useSessionStore((state) => state.status);
  const session = useSessionStore((state) => state.session);
  const now = useNow();
  const offerQuery = useOffer(listingId);
  const create = useCreateTrade();
  const [record, setRecord] = useState<TradeRecovery | null>(null);
  const [loadedScope, setLoadedScope] = useState("");
  const [storageIssue, setStorageIssue] = useState<{ scope: string; message: string } | null>(null);
  const [loadAttempt, setLoadAttempt] = useState(0);
  const [error, setError] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const lock = useRef(false);
  const scope = `${session?.user.id ?? ""}:${listingId ?? ""}`;
  const loadScope = `${scope}:${loadAttempt}`;
  const storageReady = loadedScope === loadScope;
  const storageError = storageIssue?.scope === loadScope ? storageIssue.message : "";

  useEffect(() => {
    let active = true;
    if (!session || !listingId || !isOfferId(listingId)) {
      void Promise.resolve().then(() => { if (active) setLoadedScope(loadScope); });
      return () => { active = false; };
    }
    findTradeRecovery(apiOrigin, session.user.id, listingId).then((saved) => {
      if (active) { setRecord(saved); setLoadedScope(loadScope); setStorageIssue(null); }
    }).catch(() => {
      if (active) { setStorageIssue({ scope: loadScope, message: "Saved checkout details couldn’t be read. Retry before starting a new checkout." }); setLoadedScope(loadScope); }
    });
    return () => { active = false; };
  }, [session, listingId, loadScope]);

  const offer = offerQuery.data;
  const expired = Boolean(offer && Date.parse(offer.expires_at) <= now);

  async function startCheckout() {
    if (!session || !offer || !listingId || lock.current) return;
    lock.current = true;
    setSubmitting(true);
    setError("");
    const saved: TradeRecovery = {
      version: 1, apiOrigin, accountId: session.user.id, tradeId: Crypto.randomUUID(),
      listingId, amountShannons: offer.amount_shannons, createdAt: new Date().toISOString(), acknowledged: false,
    };
    try {
      await saveTradeRecovery(saved);
      setRecord(saved);
    } catch {
      setError("This device couldn’t save a safe retry record, so checkout was not started.");
      lock.current = false;
      setSubmitting(false);
      return;
    }
    try { await sendCheckout(saved, session.user.id); }
    finally { lock.current = false; setSubmitting(false); }
  }

  async function sendCheckout(saved: TradeRecovery, buyerId: string) {
    const input: CreateTradeInput = { listing_id: saved.listingId, expected_amount_shannons: saved.amountShannons };
    try {
      const trade = await create.mutateAsync({ key: saved.tradeId, input });
      if (!belongsToTrade(trade, saved, buyerId)) {
        setError("The server response didn’t match this checkout. Open Resume checkout to reconcile it safely.");
        return;
      }
      const acknowledged = { ...saved, acknowledged: true };
      await saveTradeRecovery(acknowledged).catch(() => {});
      setRecord(acknowledged);
      router.replace(`/transaction/${saved.tradeId}` as Href);
    } catch (cause) {
      if (cause instanceof ApiError && cause.status === 409) {
        router.replace(`/transaction/${saved.tradeId}` as Href);
        return;
      }
      if (cause instanceof ApiError && cause.status !== undefined && cause.status < 500 && cause.status !== 401) {
        await removeTradeRecovery(saved).catch(() => {});
        setRecord(null);
      }
      setError(cause instanceof Error ? cause.message : "Checkout result is unclear. Resume checkout to check it.");
    }
  }

  return (
    <Page title="Checkout" back showNotifications={false}>
      {sessionState === "restoring" ? <StatePanel title="Checking sign-in" message="One moment." />
        : !session ? <StatePanel title="Sign in to buy" message="Your checkout and payment instructions are private to your account." action="Sign in" onAction={() => signIn(router)} />
          : !listingId || !isOfferId(listingId) ? <StatePanel title="Offer unavailable" message="This Offer link is invalid." />
          : !storageReady || offerQuery.isPending ? <StatePanel title="Loading checkout" message="One moment." />
            : storageError ? <StatePanel title="Saved checkout unavailable" message={storageError} action="Retry" onAction={() => { setStorageIssue(null); setLoadAttempt((attempt) => attempt + 1); }} />
              : offerQuery.isError ? <StatePanel title="Offer unavailable" message={offerQuery.error.message} action="Retry" onAction={() => void offerQuery.refetch()} />
                : !offer ? <StatePanel title="Offer unavailable" message="This Offer could not be found." />
                  : offer.seller_id === session.user.id ? <StatePanel title="This is your Offer" message="You can’t buy an Offer from your own account." />
                    : expired ? <StatePanel title="Offer expired" message="This Offer is no longer available." action="Refresh Offer" onAction={() => void offerQuery.refetch()} />
                      : record ? <View style={ui.panel}>
                        <Text style={ui.heading}>Checkout already started</Text>
                        <Text style={ui.body}>{formatShannons(record.amountShannons)}</Text>
                        <Text style={ui.muted}>{record.acknowledged ? "Resume checking this checkout." : "Check whether the server received your checkout request."}</Text>
                        <ErrorText text={error} />
                        <Button label="Resume checkout" onPress={() => router.replace(`/transaction/${record.tradeId}` as Href)} />
                      </View> : (
                        <>
                          <View style={ui.panel}>
                            <Text style={ui.heading}>Offer · {offer.id.slice(0, 8).toUpperCase()}</Text>
                            <Text style={ui.title}>{formatShannons(offer.amount_shannons)}</Text>
                            <Text style={ui.muted}>Available until {new Date(offer.expires_at).toLocaleString()}</Text>
                          </View>
                          <Text style={ui.body}>Confirming starts a reservation. If the invoice is ready, the app will show the Fiber payment request. Payment must be completed through your funded payer.</Text>
                          <ErrorText text={error} />
                          <Button label={create.isPending || submitting ? "Starting checkout…" : "Confirm checkout"} disabled={create.isPending || submitting} onPress={() => void startCheckout()} />
                        </>
                      )}
    </Page>
  );
}

// The public Offer query remains independent from account authentication.
export function LiveTransaction() {
  const { id } = useLocalSearchParams<{ id?: string | string[] }>();
  const tradeId = typeof id === "string" ? id : undefined;
  const { ui } = useTheme();
  const router = useRouter();
  const sessionState = useSessionStore((state) => state.status);
  const session = useSessionStore((state) => state.session);
  const [focused, setFocused] = useState(false);
  const [appActive, setAppActive] = useState(AppState.currentState !== "background" && AppState.currentState !== "inactive");
  const [record, setRecord] = useState<TradeRecovery | null>(null);
  const [loadedScope, setLoadedScope] = useState("");
  const [recordIssue, setRecordIssue] = useState<{ scope: string; message: string } | null>(null);
  const [recordAttempt, setRecordAttempt] = useState(0);
  const [retrying, setRetrying] = useState(false);
  const [error, setError] = useState("");
  const query = useTrade(tradeId, Boolean(session && focused && appActive), focused && appActive);
  const refetchTrade = query.refetch;
  const create = useCreateTrade();
  const cancel = useCancelTrade();
  const now = useNow();
  const recordScope = `${session?.user.id ?? ""}:${tradeId ?? ""}`;
  const recordLoadScope = `${recordScope}:${recordAttempt}`;
  const recordReady = loadedScope === recordLoadScope;
  const recordError = recordIssue?.scope === recordLoadScope ? recordIssue.message : "";

  useFocusEffect(useCallback(() => {
    setFocused(true);
    return () => setFocused(false);
  }, []));
  useEffect(() => {
    const subscription = AppState.addEventListener("change", (state) => setAppActive(state === "active"));
    return () => subscription.remove();
  }, []);
  useEffect(() => {
    if (focused && appActive && session?.id) void refetchTrade();
  }, [focused, appActive, session?.id, refetchTrade]);
  useEffect(() => {
    let active = true;
    if (!session || !tradeId) {
      void Promise.resolve().then(() => { if (active) setLoadedScope(recordLoadScope); });
      return () => { active = false; };
    }
    readTradeRecovery(apiOrigin, session.user.id, tradeId).then((saved) => {
      if (active) { setRecord(saved); setLoadedScope(recordLoadScope); setRecordIssue(null); }
    }).catch(() => {
      if (active) { setRecordIssue({ scope: recordLoadScope, message: "Saved checkout details couldn’t be read." }); setLoadedScope(recordLoadScope); }
    });
    return () => { active = false; };
  }, [session, tradeId, recordLoadScope]);

  const trade = query.data;
  const validForAccount = Boolean(session && trade && trade.buyer_id === session.user.id);
  const validForRecord = Boolean(record && trade && belongsToTrade(trade, record, record.accountId));
  const expiresAt = trade ? Date.parse(trade.reservation_expires_at) : 0;
  const expired = expiresAt > 0 && expiresAt <= now;
  const canShowPayment = Boolean(validForAccount && !query.error && !query.isFetching && !error && trade?.status === "awaiting_payment" && trade.payment_request && !trade.unresolved && !trade.cancellation_requested && !expired);
  const canCancel = Boolean(validForAccount && trade && (trade.status === "creating_invoice" || trade.status === "awaiting_payment") && !trade.cancellation_requested && !trade.unresolved);

  useEffect(() => {
    if (!session || !trade || !validForAccount || trade.status !== "completed" && trade.status !== "cancelled") return;
    const recovery = record ?? { version: 1 as const, apiOrigin, accountId: session.user.id, tradeId: trade.id, listingId: trade.listing_id, amountShannons: trade.amount_shannons, createdAt: new Date().toISOString(), acknowledged: true };
    void removeTradeRecovery(recovery).catch(() => {});
    if (trade.status === "completed") {
      void queryClient.invalidateQueries({ queryKey: accountKey(session.id, "passes") });
      void queryClient.invalidateQueries({ queryKey: accountKey(session.id, `pass:${trade.entitlement_id}`) });
    }
    void queryClient.invalidateQueries({ queryKey: ["offers"] });
  }, [session, trade, record, validForAccount]);

  async function retrySavedCheckout() {
    if (!record || !session || retrying || record.acknowledged) return;
    setRetrying(true); setError("");
    try {
      const checked = await query.refetch();
      if (checked.error) throw checked.error;
      const trade = checked.data;
      if (!trade) throw new ApiError("Checkout status is unavailable.");
      if (!belongsToTrade(trade, record, session.user.id)) throw new ApiError("The saved checkout did not match this account.");
      const acknowledged = { ...record, acknowledged: true };
      await saveTradeRecovery(acknowledged).catch(() => {});
      setRecord(acknowledged);
    } catch (cause) {
      if (cause instanceof ApiError && cause.status === 404 && !record.acknowledged) {
        try {
          const trade = await create.mutateAsync({ key: record.tradeId, input: { listing_id: record.listingId, expected_amount_shannons: record.amountShannons } });
          if (!belongsToTrade(trade, record, session.user.id)) throw new ApiError("The server response didn’t match this account.");
          const acknowledged = { ...record, acknowledged: true };
          await saveTradeRecovery(acknowledged).catch(() => {});
          setRecord(acknowledged);
        } catch (retryError) {
          if (retryError instanceof ApiError && retryError.status !== undefined && retryError.status < 500 && retryError.status !== 401 && retryError.status !== 409) {
            await removeTradeRecovery(record).catch(() => {}); setRecord(null);
          }
          setError(retryError instanceof Error ? retryError.message : "Couldn’t retry checkout.");
        }
      } else setError(cause instanceof Error ? cause.message : "Couldn’t check checkout status.");
    } finally { setRetrying(false); }
  }

  async function cancelCheckout() {
    if (!trade || !canCancel) return;
    setError("");
    try { await cancel.mutateAsync(trade.id); setError(""); }
    catch (cause) {
      if (cause instanceof ApiError && cause.status === 409) { await query.refetch(); }
      else { setError(cause instanceof Error ? cause.message : "Cancellation result is unclear."); const result = await query.refetch(); if (!result.error) setError(""); }
    }
  }

  const [confirmCancel, setConfirmCancel] = useState(false);
  const statusText: Record<string, string> = {
    creating_invoice: "Preparing payment request", awaiting_payment: "Waiting for payment",
    settling: "Confirming payment", completing: "Transferring your Pass",
    completed: "Checkout complete", cancelling: "Cancellation in progress", cancelled: "Checkout cancelled",
  };
  const missingAcknowledgedTrade = query.error instanceof ApiError && query.error.status === 404 && record?.acknowledged;

  return (
    <Page title="Checkout status" back showNotifications={false}>
      {sessionState === "restoring" || !recordReady ? <StatePanel title="Restoring checkout" message="One moment." />
        : !session ? <StatePanel title="Sign in to view checkout" message="Payment instructions are private to the buyer’s account." action="Sign in" onAction={() => signIn(router)} />
          : recordError ? <StatePanel title="Saved checkout unavailable" message={recordError} action="Retry" onAction={() => { setRecordIssue(null); setRecordAttempt((attempt) => attempt + 1); }} />
            : missingAcknowledgedTrade ? <StatePanel title="Checkout unavailable" message="The server can’t find this confirmed checkout. No replacement checkout was created." action="Browse Offers" onAction={() => router.replace("/" as Href)} />
              : query.isError && query.error instanceof ApiError && [403, 404].includes(query.error.status ?? 0) && record?.acknowledged ? <StatePanel title="Checkout unavailable" message="This checkout is no longer available to this account." action="Browse Offers" onAction={() => router.replace("/" as Href)} />
                : query.isPending && !trade ? <StatePanel title="Loading checkout" message="One moment." />
                  : query.isError && query.error instanceof ApiError && query.error.status === 404 && record && !record.acknowledged ? <View style={ui.panel}>
                    <Text style={ui.heading}>Checkout needs confirmation</Text>
                    <Text style={ui.body}>The server hasn’t recorded this request yet. Check again, or retry the exact saved request.</Text>
                    <Button label={retrying ? "Checking…" : "Check and retry checkout"} disabled={retrying} onPress={() => void retrySavedCheckout()} />
                  </View>
                    : query.isError && !trade ? <StatePanel title="Checkout couldn’t be loaded" message={query.error.message} action="Retry" onAction={() => void query.refetch()} />
                      : trade && !validForAccount ? <StatePanel title="Checkout unavailable" message="This checkout does not belong to the signed-in buyer." />
                        : trade && record && !validForRecord ? <StatePanel title="Checkout details changed" message="The saved request doesn’t match the server checkout. Payment instructions are hidden." />
                          : trade ? <>
                            <View style={ui.panel}>
                              <Text style={ui.heading}>{statusText[trade.status]}</Text>
                              <Text style={ui.body}>{formatShannons(trade.amount_shannons)}</Text>
                              <Text style={ui.muted}>Checkout · {trade.id.slice(0, 8).toUpperCase()}</Text>
                            </View>
                            {trade.unresolved ? <StatePanel title="Payment status needs confirmation" message="The server is reconciling this checkout. Don’t send another payment while it is unresolved." />
                              : expired && trade.status === "awaiting_payment" ? <StatePanel title="Checking reservation status" message="The reservation deadline passed. The server will confirm whether checkout completed or was cancelled." />
                                : canShowPayment ? <View style={ui.panel}>
                                  <Text style={ui.heading}>Fiber payment request</Text>
                                  <Text selectable accessibilityLabel="Fiber payment request" style={ui.body}>{trade.payment_request}</Text>
                                  <Text style={ui.muted}>Send exactly {formatShannons(trade.amount_shannons)} using your funded payer before the reservation expires.</Text>
                                </View> : trade.status === "awaiting_payment" && !trade.payment_request ? <StatePanel title="Payment request unavailable" message="Refresh checkout status before taking any payment action." /> : null}
                            {!!query.error && <ErrorText text="Couldn’t refresh checkout status. Payment instructions are hidden until status is checked again." />}
                            <ErrorText text={error} />
                            {(trade.status === "completed") && <Button label="View Pass" onPress={() => router.replace(`/asset/${trade.entitlement_id}` as Href)} />}
                            {trade.status === "cancelled" && <Button label="Browse Offers" onPress={() => router.replace("/" as Href)} />}
                            {canCancel && !confirmCancel && <Button secondary label="Cancel checkout" disabled={cancel.isPending} onPress={() => setConfirmCancel(true)} />}
                            {canCancel && confirmCancel && <View style={ui.panel}>
                              <Text style={ui.body}>Request cancellation? Checkout remains reserved until the server confirms cancellation.</Text>
                              <Button label={cancel.isPending ? "Requesting…" : "Confirm cancellation"} disabled={cancel.isPending} onPress={() => void cancelCheckout()} />
                              <Button secondary label="Keep checkout" onPress={() => setConfirmCancel(false)} />
                            </View>}
                            <Button secondary label={query.isFetching ? "Refreshing…" : "Refresh status"} disabled={query.isFetching} onPress={() => { setError(""); void query.refetch(); }} />
                          </> : <StatePanel title="Checkout unavailable" message="Could not load this checkout." />}
    </Page>
  );
}

export function TradeRecoveryLinks() {
  const { ui } = useTheme();
  const router = useRouter();
  const session = useSessionStore((state) => state.session);
  const [records, setRecords] = useState<TradeRecovery[]>([]);
  const [error, setError] = useState("");
  useFocusEffect(useCallback(() => {
    let active = true;
    if (!session) { setRecords([]); return () => { active = false; }; }
    listTradeRecoveries(apiOrigin, session.user.id).then((items) => { if (active) setRecords(items); })
      .catch(() => { if (active) setError("Saved checkout references couldn’t be loaded."); });
    return () => { active = false; };
  }, [session]));
  if (!session || !records.length && !error) return null;
  return <View style={ui.panel}>
    <Text style={ui.heading}>Resume checkout</Text>
    {!!error && <ErrorText text={error} />}
    {records.map((record) => <Button key={record.tradeId} secondary label={`${formatShannons(record.amountShannons)} · ${record.acknowledged ? "Check status" : "Confirm request"}`} onPress={() => router.push(`/transaction/${record.tradeId}` as Href)} />)}
  </View>;
}
