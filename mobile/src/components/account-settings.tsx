import { useState } from "react";
import { Switch, Text, View } from "react-native";
import { useLocalSearchParams, useRouter } from "expo-router";
import { useQueryClient } from "@tanstack/react-query";
import {
  ApiError,
  ckbFromShannons,
  shannonsFromCkb,
  type Preferences,
  type SavedSearch,
  type SavedSearchInput,
} from "../data/api";
import { accountKey, useDeleteSearch, usePreferences, useSavePreferences, useSaveSearch, useSavedSearches } from "../hooks/use-account";
import { useSessionStore } from "../state/session";
import { useTheme } from "../theme";
import { Button, StatePanel } from "./ui";
import { ErrorText, Field, Page } from "./screens";
import { formatApiError } from "./account";

function optional(value: string) { return value.trim() || null; }
function categories(value: string) { return [...new Set(value.split(",").map((item) => item.trim()).filter(Boolean))]; }
function validQuietHours(value: string) { return !value || /^(?:[01]\d|2[0-3]):[0-5]\d$/.test(value); }

type PreferenceDraft = {
  city: string; timezone: string; currency: string; categories: string;
  minimum: string; maximum: string; merchant_ids: string[];
  availability: boolean; push: boolean; email: boolean; quietStart: string; quietEnd: string;
};
function fromPreferences(value: Preferences): PreferenceDraft {
  return {
    city: value.city ?? "", timezone: value.timezone ?? "", currency: value.currency ?? "",
    categories: value.categories.join(", "), minimum: ckbFromShannons(value.minimum_price),
    maximum: ckbFromShannons(value.maximum_price), merchant_ids: value.merchant_ids,
    availability: value.availability_alerts_enabled, push: value.push_alerts_enabled,
    email: value.email_alerts_enabled, quietStart: value.quiet_hours_start ?? "", quietEnd: value.quiet_hours_end ?? "",
  };
}
function toPreferences(draft: PreferenceDraft): Preferences | string {
  const currency = draft.currency.trim().toUpperCase();
  if (currency && !/^[A-Z]{3}$/.test(currency)) return "Currency must be a three-letter code such as NGN.";
  if (!validQuietHours(draft.quietStart) || !validQuietHours(draft.quietEnd) || Boolean(draft.quietStart) !== Boolean(draft.quietEnd)) return "Enter both quiet hours as HH:MM, or leave both empty.";
  const minimum = shannonsFromCkb(draft.minimum);
  const maximum = shannonsFromCkb(draft.maximum);
  if (minimum === null || maximum === null) return "Prices must be non-negative CKB amounts with up to 8 decimal places.";
  if (minimum !== "" && maximum !== "" && BigInt(minimum) > BigInt(maximum)) return "Minimum price cannot exceed maximum price.";
  return {
    city: optional(draft.city), timezone: optional(draft.timezone), currency: currency || null,
    categories: categories(draft.categories), merchant_ids: draft.merchant_ids,
    minimum_price: minimum || null, maximum_price: maximum || null,
    availability_alerts_enabled: draft.availability, push_alerts_enabled: draft.push,
    email_alerts_enabled: draft.email, quiet_hours_start: optional(draft.quietStart),
    quiet_hours_end: optional(draft.quietEnd),
  };
}

export function PreferencesScreen() {
  const router = useRouter();
  const session = useSessionStore((state) => state.session);
  const query = usePreferences();
  if (!session) return <Page title="Preferences" back><StatePanel title="Sign in required" message="Sign in to manage your account preferences." action="Sign in" onAction={() => router.push("/sign-in")} /></Page>;
  if (query.isError && !query.data) return <Page title="Preferences" back><StatePanel title="Preferences couldn’t be loaded" message={query.error.message} action="Retry" onAction={() => void query.refetch()} /></Page>;
  if (query.isPending || !query.data) return <Page title="Preferences" back><StatePanel title="Loading preferences" message="One moment." /></Page>;
  return <PreferencesForm key={session.id} initial={query.data} />;
}

function PreferencesForm({ initial }: { initial: Preferences }) {
  const { ui } = useTheme();
  const save = useSavePreferences();
  const [draft, setDraft] = useState(() => fromPreferences(initial));
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  function update<K extends keyof PreferenceDraft>(key: K, value: PreferenceDraft[K]) { setDraft((current) => ({ ...current, [key]: value })); setSaved(false); }
  async function submit() {
    const input = toPreferences(draft);
    if (typeof input === "string") { setError(input); return; }
    setError(""); setSaved(false);
    try { await save.mutateAsync(input); setSaved(true); }
    catch (e) { setError(formatApiError(e)); }
  }
  return (
    <Page title="Preferences" back>
      <Text style={ui.body}>These optional choices help describe what you are looking for. You can leave any field empty.</Text>
      <Field label="City" value={draft.city} onChange={(value) => update("city", value)} />
      <Field label="Time zone (for example Africa/Lagos)" value={draft.timezone} onChange={(value) => update("timezone", value)} autoCapitalize="none" />
      <Field label="Currency code (for example NGN)" value={draft.currency} onChange={(value) => update("currency", value)} autoCapitalize="characters" />
      <Field label="Categories, separated by commas" value={draft.categories} onChange={(value) => update("categories", value)} />
      <Field label="Minimum price in CKB (optional)" value={draft.minimum} onChange={(value) => update("minimum", value)} keyboardType="decimal-pad" />
      <Field label="Maximum price in CKB (optional)" value={draft.maximum} onChange={(value) => update("maximum", value)} keyboardType="decimal-pad" />
      {([ ["availability", "Availability alerts"], ["push", "Push alerts"], ["email", "Email alerts"] ] as const).map(([key, label]) => (
        <View key={key} style={ui.between}><Text style={[ui.body, { flex: 1 }]}>{label}</Text><Switch accessibilityLabel={label} value={draft[key]} onValueChange={(value) => update(key, value)} /></View>
      ))}
      <Text style={ui.muted}>Matching and alert delivery are not active yet. These settings save your choices for when those services are available. No device notification permission is requested here.</Text>
      <Field label="Quiet hours start (HH:MM, optional)" value={draft.quietStart} onChange={(value) => update("quietStart", value)} />
      <Field label="Quiet hours end (HH:MM, optional)" value={draft.quietEnd} onChange={(value) => update("quietEnd", value)} />
      <ErrorText text={error} />
      {saved && <Text accessibilityLiveRegion="polite" style={ui.body}>Preferences saved.</Text>}
      <Button label={save.isPending ? "Saving…" : "Save preferences"} disabled={save.isPending} onPress={() => void submit()} />
    </Page>
  );
}

function searchInput(search: SavedSearch): SavedSearchInput {
  return {
    name: search.name, city: search.city, currency: search.currency, categories: search.categories,
    merchant_ids: search.merchant_ids, minimum_price: search.minimum_price,
    maximum_price: search.maximum_price, intended_redemption_at: search.intended_redemption_at,
    availability_only: search.availability_only, enabled: search.enabled,
  };
}
export function SavedSearchesScreen() {
  const { ui } = useTheme();
  const router = useRouter();
  const session = useSessionStore((state) => state.session);
  const query = useSavedSearches();
  const save = useSaveSearch();
  const remove = useDeleteSearch();
  const [confirm, setConfirm] = useState("");
  const [message, setMessage] = useState("");
  if (!session) return <Page title="Saved searches" back><StatePanel title="Sign in required" message="Your saved searches belong to your Reworth account." action="Sign in" onAction={() => router.push("/sign-in")} /></Page>;
  return (
    <Page title="Saved searches" back>
      <Text style={ui.body}>Save filters to manage the Offers you are looking for. Matching and alert delivery are not active yet.</Text>
      <Button label="Create saved search" onPress={() => router.push("/saved-searches/new")} />
      {query.isPending ? <StatePanel title="Loading searches" message="One moment." /> : query.isError ? <StatePanel title="Searches couldn’t be loaded" message={query.error.message} action="Retry" onAction={() => void query.refetch()} /> : query.data?.length === 0 ? <StatePanel title="No saved searches yet" message="Create one to keep your Offer filters together." /> : query.data?.map((search) => (
        <View key={search.id} style={ui.panel}>
          <Text style={ui.heading}>{search.name || search.city || "Saved search"}</Text>
          <Text style={ui.muted}>{[search.city, search.categories.join(", ")].filter(Boolean).join(" · ") || "No filters"} · {search.enabled ? "Enabled" : "Disabled"}</Text>
          {confirm === search.id ? (
            <>
              <Text style={ui.body}>Delete this saved search?</Text>
              <Button label={remove.isPending ? "Deleting…" : "Confirm delete"} disabled={remove.isPending} onPress={() => { setMessage(""); remove.mutate(search.id, { onSuccess: () => setConfirm(""), onError: (error) => setMessage(formatApiError(error)) }); }} />
              <Button secondary label="Keep search" onPress={() => setConfirm("")} />
            </>
          ) : (
            <>
              <Button secondary label="Edit" onPress={() => router.push(`/saved-searches/${search.id}`)} />
              <Button secondary label={save.isPending ? "Saving…" : search.enabled ? "Disable" : "Enable"} disabled={save.isPending} onPress={() => save.mutate({ ...searchInput(search), enabled: !search.enabled }, { onError: (error) => setMessage(formatApiError(error)) })} />
              <Button secondary label="Delete" onPress={() => setConfirm(search.id)} />
            </>
          )}
        </View>
      ))}
      {!!message && <ErrorText text={message} />}
    </Page>
  );
}

export function SavedSearchEditor() {
  const router = useRouter();
  const { id } = useLocalSearchParams<{ id?: string }>();
  const editId = id && id !== "new" ? id : undefined;
  const query = useSavedSearches();
  const session = useSessionStore((state) => state.session);
  const existing = query.data?.find((search) => search.id === editId);
  if (!session) return <Page title="Saved search" back><StatePanel title="Sign in required" message="Sign in to manage saved searches." action="Sign in" onAction={() => router.push("/sign-in")} /></Page>;
  if (editId && query.isPending) return <Page title="Saved search" back><StatePanel title="Loading search" message="One moment." /></Page>;
  if (editId && query.isError) return <Page title="Saved search" back><StatePanel title="Search couldn’t be loaded" message={query.error.message} action="Retry" onAction={() => void query.refetch()} /></Page>;
  if (editId && query.data && !existing) return <Page title="Saved search" back><StatePanel title="Search unavailable" message="It may have been deleted." action="Back to searches" onAction={() => router.replace("/saved-searches")} /></Page>;
  return <SavedSearchForm key={editId ?? "new"} editId={editId} existing={existing} />;
}

function SavedSearchForm({ editId, existing }: { editId?: string; existing?: SavedSearch }) {
  const { ui } = useTheme();
  const router = useRouter();
  const client = useQueryClient();
  const session = useSessionStore((state) => state.session);
  const save = useSaveSearch(editId);
  const [name, setName] = useState(existing?.name ?? "");
  const [city, setCity] = useState(existing?.city ?? "");
  const [currency, setCurrency] = useState(existing?.currency ?? "");
  const [categoryText, setCategoryText] = useState(existing?.categories.join(", ") ?? "");
  const [minimum, setMinimum] = useState(() => ckbFromShannons(existing?.minimum_price ?? null));
  const [maximum, setMaximum] = useState(() => ckbFromShannons(existing?.maximum_price ?? null));
  const [redemption, setRedemption] = useState(existing?.intended_redemption_at ?? "");
  const [availability, setAvailability] = useState(existing?.availability_only ?? true);
  const [enabled, setEnabled] = useState(existing?.enabled ?? true);
  const [merchantIds] = useState(existing?.merchant_ids ?? []);
  const [error, setError] = useState("");
  const [unknownCreate, setUnknownCreate] = useState(false);
  async function submit() {
    const min = shannonsFromCkb(minimum); const max = shannonsFromCkb(maximum);
    if (min === null || max === null) { setError("Prices must be non-negative CKB amounts with up to 8 decimal places."); return; }
    if (min && max && BigInt(min) > BigInt(max)) { setError("Minimum price cannot exceed maximum price."); return; }
    const code = currency.trim().toUpperCase();
    if (code && !/^[A-Z]{3}$/.test(code)) { setError("Currency must be a three-letter code such as NGN."); return; }
    if (redemption.trim() && !/^\d{4}-\d\d-\d\dT\d\d:\d\d(?::\d\d(?:\.\d+)?)?(?:Z|[+-]\d\d:\d\d)$/.test(redemption.trim())) { setError("Use a full date and time with a time zone, for example 2027-01-15T10:00:00Z."); return; }
    const input: SavedSearchInput = {
      name: optional(name), city: optional(city), currency: code || null,
      categories: categories(categoryText), merchant_ids: merchantIds,
      minimum_price: min || null, maximum_price: max || null,
      intended_redemption_at: optional(redemption), availability_only: availability, enabled,
    };
    setError(""); setUnknownCreate(false);
    try { await save.mutateAsync(input); router.replace("/saved-searches"); }
    catch (e) {
      const noResponse = !(e instanceof ApiError) || e.status === undefined;
      if (!editId && noResponse) {
        setUnknownCreate(true);
        if (session) await client.refetchQueries({ queryKey: accountKey(session.id, "saved-searches"), type: "all" });
      }
      setError(formatApiError(e));
    }
  }
  return (
    <Page title={editId ? "Edit saved search" : "New saved search"} back>
      <Text style={ui.body}>Filters are optional. Matching and alerts are not active yet. Existing merchant selections are preserved when you edit a search.</Text>
      <Field label="Name (optional)" value={name} onChange={setName} />
      <Field label="City (optional)" value={city} onChange={setCity} />
      <Field label="Currency code (optional)" value={currency} onChange={setCurrency} autoCapitalize="characters" />
      <Field label="Categories, separated by commas" value={categoryText} onChange={setCategoryText} />
      <Field label="Minimum price in CKB (optional)" value={minimum} onChange={setMinimum} keyboardType="decimal-pad" />
      <Field label="Maximum price in CKB (optional)" value={maximum} onChange={setMaximum} keyboardType="decimal-pad" />
      <Field label="Intended redemption (RFC3339, optional)" value={redemption} onChange={setRedemption} autoCapitalize="none" />
      <Text style={ui.muted}>Example: 2027-01-15T10:00:00Z. Include Z or a UTC offset.</Text>
      <View style={ui.between}><Text style={[ui.body, { flex: 1 }]}>Availability only</Text><Switch accessibilityLabel="Availability only" value={availability} onValueChange={setAvailability} /></View>
      <View style={ui.between}><Text style={[ui.body, { flex: 1 }]}>Search enabled</Text><Switch accessibilityLabel="Search enabled" value={enabled} onValueChange={setEnabled} /></View>
      <ErrorText text={error} />
      {unknownCreate && <>
        <Text style={ui.muted}>The server response was unclear, so the saved-search list has been refreshed. Review it before starting another create request.</Text>
        <Button secondary label="Review saved searches" onPress={() => router.replace("/saved-searches")} />
      </>}
      <Button label={save.isPending ? "Saving…" : editId ? "Save search" : "Create search"} disabled={save.isPending || unknownCreate} onPress={() => void submit()} />
    </Page>
  );
}
