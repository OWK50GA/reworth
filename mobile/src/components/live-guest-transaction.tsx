import { useCallback, useEffect, useState } from "react";
import { AppState, Text, View } from "react-native";
import { useFocusEffect, useLocalSearchParams, useRouter, type Href } from "expo-router";
import { ApiError, apiOrigin, formatShannons, isOfferId, type Trade } from "../data/api";
import { readGuestTradeRecovery, removeGuestTradeRecovery, saveGuestTradeRecovery, type GuestTradeRecovery } from "../data/trade-recovery";
import { useCancelGuestTrade, useCreateGuestTrade, useGuestTrade } from "../hooks/use-guest";
import { useGuestSessionStore } from "../state/guest-session";
import { useTheme } from "../theme";
import { Button, StatePanel } from "./ui";
import { ErrorText, Page } from "./screens";

function matchesRecord(trade: Trade, record: GuestTradeRecovery) {
  return trade.id === record.tradeId && trade.listing_id === record.listingId &&
    trade.amount_shannons === record.amountShannons && trade.buyer_id === record.guestSessionId;
}

export function LiveGuestTransaction() {
  const { id: rawId } = useLocalSearchParams<{ id?: string | string[] }>();
  const tradeId = typeof rawId === "string" && isOfferId(rawId) ? rawId : undefined;
  const guest = useGuestSessionStore((state) => state.session);
  const { ui } = useTheme();
  const router = useRouter();
  const [focused, setFocused] = useState(false);
  const [active, setActive] = useState(AppState.currentState !== "background" && AppState.currentState !== "inactive");
  const [record, setRecord] = useState<GuestTradeRecovery | null>(null);
  const [recordReady, setRecordReady] = useState(false);
  const [recordError, setRecordError] = useState("");
  const [error, setError] = useState("");
  const [retrying, setRetrying] = useState(false);
  const [confirmCancel, setConfirmCancel] = useState(false);
  const query = useGuestTrade(tradeId, Boolean(guest && focused && active), focused && active);
  const create = useCreateGuestTrade();
  const cancel = useCancelGuestTrade();

  useFocusEffect(useCallback(() => {
    setFocused(true);
    return () => setFocused(false);
  }, []));
  useEffect(() => {
    const subscription = AppState.addEventListener("change", (state) => setActive(state === "active"));
    return () => subscription.remove();
  }, []);
  useEffect(() => {
    let mounted = true;
    if (!guest || !tradeId) {
      void Promise.resolve().then(() => { if (mounted) setRecordReady(true); });
      return () => { mounted = false; };
    }
    readGuestTradeRecovery(apiOrigin, guest.session_id, tradeId).then((saved) => {
      if (mounted) { setRecord(saved); setRecordReady(true); setRecordError(""); }
    }).catch(() => {
      if (mounted) { setRecordError("Saved guest checkout details couldn’t be read."); setRecordReady(true); }
    });
    return () => { mounted = false; };
  }, [guest, tradeId]);

  async function retrySavedTrade() {
    if (!record || !guest || retrying || record.acknowledged) return;
    setRetrying(true);
    setError("");
    try {
      const checked = await query.refetch();
      if (checked.error) throw checked.error;
      if (checked.data && matchesRecord(checked.data, record)) {
        const acknowledged = { ...record, acknowledged: true };
        await saveGuestTradeRecovery(acknowledged);
        setRecord(acknowledged);
        return;
      }
      throw new ApiError("Guest checkout status could not be confirmed.");
    } catch (cause) {
      if (cause instanceof ApiError && cause.status === 404 && !record.acknowledged) {
        try {
          const trade = await create.mutateAsync({
            key: record.tradeId,
            input: { listing_id: record.listingId, expected_amount_shannons: record.amountShannons },
            guestSession: guest.guest_session,
            guestSessionId: guest.session_id,
          });
          if (!matchesRecord(trade, record)) throw new ApiError("The server response didn’t match this guest checkout.");
          const acknowledged = { ...record, acknowledged: true };
          await saveGuestTradeRecovery(acknowledged);
          setRecord(acknowledged);
        } catch (retryError) {
          if (retryError instanceof ApiError && retryError.status !== undefined && retryError.status < 500 && retryError.status !== 401 && retryError.status !== 409) {
            await removeGuestTradeRecovery(record).catch(() => {});
            setRecord(null);
          }
          setError(retryError instanceof Error ? retryError.message : "Couldn’t resume guest checkout.");
        }
      } else setError(cause instanceof Error ? cause.message : "Couldn’t check guest checkout status.");
    } finally { setRetrying(false); }
  }

  async function cancelCheckout() {
    if (!guest || !trade || !canCancel) return;
    setError("");
    try { await cancel.mutateAsync({ id: trade.id, guestSession: guest.guest_session, guestSessionId: guest.session_id }); }
    catch (cause) {
      setError(cause instanceof Error ? cause.message : "Cancellation result is unclear.");
      await query.refetch();
    }
  }

  const trade = query.data;
  const valid = Boolean(guest && trade && trade.buyer_id === guest.session_id);
  const recordMatches = Boolean(record && trade && matchesRecord(trade, record));
  const canCancel = Boolean(valid && trade && (trade.status === "creating_invoice" || trade.status === "awaiting_payment") && !trade.cancellation_requested && !trade.unresolved);
  const statusText: Record<string, string> = {
    creating_invoice: "Preparing payment request", awaiting_payment: "Waiting for payment",
    settling: "Confirming payment", completing: "Transferring your Pass",
    completed: "Checkout complete", cancelling: "Cancellation in progress", cancelled: "Checkout cancelled",
  };
  const missingTrade = query.error instanceof ApiError && query.error.status === 404 && record?.acknowledged;

  return (
    <Page title="Guest checkout" back showNotifications={false}>
      {!guest ? <StatePanel title="Guest session unavailable" message="This checkout can only be opened on the device that started it." action="Browse Offers" onAction={() => router.replace("/" as Href)} />
        : !tradeId ? <StatePanel title="Checkout unavailable" message="This checkout link is invalid." />
          : !recordReady || query.isPending && !trade ? <StatePanel title="Restoring guest checkout" message="One moment." />
            : recordError ? <StatePanel title="Saved checkout unavailable" message={recordError} action="Retry" onAction={() => { setRecordError(""); setRecordReady(false); }} />
              : missingTrade ? <StatePanel title="Checkout unavailable" message="The server can’t find this confirmed guest checkout." action="Browse Offers" onAction={() => router.replace("/" as Href)} />
                : query.error instanceof ApiError && query.error.status === 404 && record && !record.acknowledged ? <View style={ui.panel}>
                  <Text style={ui.heading}>Checkout needs confirmation</Text>
                  <Text style={ui.body}>Check whether the server received this request, then retry with the same idempotency key.</Text>
                  <Button label={retrying ? "Checking…" : "Check and resume checkout"} disabled={retrying} onPress={() => void retrySavedTrade()} />
                  <ErrorText text={error} />
                </View>
                  : query.isError && !trade ? <StatePanel title="Checkout couldn’t be loaded" message={query.error.message} action="Retry" onAction={() => void query.refetch()} />
                    : trade && !valid ? <StatePanel title="Checkout unavailable" message="This checkout doesn’t belong to this guest session." />
                      : trade && record && !recordMatches ? <StatePanel title="Checkout details changed" message="The saved request doesn’t match the server checkout. Payment details are hidden." />
                        : trade ? <>
                          <View style={ui.panel}>
                            <Text style={ui.heading}>{statusText[trade.status] ?? "Checkout status"}</Text>
                            <Text style={ui.body}>{formatShannons(trade.amount_shannons)}</Text>
                            <Text style={ui.muted}>Checkout · {trade.id.slice(0, 8).toUpperCase()}</Text>
                          </View>
                          {trade.unresolved ? <StatePanel title="Payment status needs confirmation" message="The server is reconciling this checkout. Don’t send another payment while it is unresolved." /> : null}
                          {trade.status === "awaiting_payment" && trade.payment_request && !trade.unresolved && !trade.cancellation_requested ? <View style={ui.panel}>
                            <Text style={ui.heading}>Fiber payment request</Text>
                            <Text selectable accessibilityLabel="Fiber payment request" style={ui.body}>{trade.payment_request}</Text>
                            <Text style={ui.muted}>Send exactly {formatShannons(trade.amount_shannons)} using your funded payer before the reservation expires.</Text>
                          </View> : null}
                          <ErrorText text={error} />
                          {trade.status === "completed" ? <Button label="View Pass" onPress={() => router.push({ pathname: "/asset/[id]", params: { id: trade.entitlement_id, guest: "1" } })} /> : null}
                          {trade.status === "cancelled" ? <Button label="Browse Offers" onPress={() => router.replace("/" as Href)} /> : null}
                          {canCancel && !confirmCancel ? <Button secondary label="Cancel checkout" disabled={cancel.isPending} onPress={() => setConfirmCancel(true)} /> : null}
                          {canCancel && confirmCancel ? <View style={ui.panel}>
                            <Text style={ui.body}>Request cancellation? Checkout remains reserved until the server confirms cancellation.</Text>
                            <Button label={cancel.isPending ? "Requesting…" : "Confirm cancellation"} disabled={cancel.isPending} onPress={() => void cancelCheckout()} />
                            <Button secondary label="Keep checkout" onPress={() => setConfirmCancel(false)} />
                          </View> : null}
                          <Button secondary label={query.isFetching ? "Refreshing…" : "Refresh status"} disabled={query.isFetching} onPress={() => void query.refetch()} />
                        </> : <StatePanel title="Checkout unavailable" message="Could not load this guest checkout." />}
    </Page>
  );
}
