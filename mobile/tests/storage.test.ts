import assert from "node:assert/strict";
import { test } from "node:test";
import {
  accountStore,
  initialSnapshot,
  type Snapshot,
} from "../src/data/storage.ts";
import { seedDemo, transact } from "../src/data/demo.ts";

function storage(raw: string | null = null) {
  return {
    raw,
    unavailable: false,
    async getItem() {
      return this.raw;
    },
    async setItem(_key: string, value: string) {
      if (this.unavailable) throw new Error("Storage full");
      this.raw = value;
    },
  };
}
test("writes serialize and a failed write leaves the last published snapshot intact", async () => {
  const disk = storage();
  let latest: Snapshot = initialSnapshot();
  const store = accountStore(disk, (s) => {
    latest = s;
  });
  await store.load();
  const add = (name: string) =>
    store.update((s) => ({
      ...s,
      profile: { ...s.profile, followed: [...s.profile.followed, name] },
    }));
  await Promise.all([add("a"), add("b")]);
  disk.unavailable = true;
  await assert.rejects(add("lost"));
  assert.deepEqual(latest.profile.followed, ["a", "b"]);
  disk.unavailable = false;
  await add("c");
  await accountStore(disk, (s) => {
    latest = s;
  }).load();
  assert.deepEqual(latest.profile.followed, ["a", "b", "c"]);
});
test("invalid saves and read failures never replace existing data and can be retried", async () => {
  for (const raw of [
    "{",
    '{"version":2}',
    JSON.stringify({ ...initialSnapshot(), state: { assets: [{}] } }),
  ]) {
    const disk = storage(raw);
    const store = accountStore(disk, () => {});
    await assert.rejects(store.load());
    assert.equal(disk.raw, raw);
    disk.raw = JSON.stringify(initialSnapshot());
    await store.load();
  }
  const disk = storage("existing data");
  const store = accountStore(
    {
      ...disk,
      getItem: async () => {
        throw new Error("unavailable");
      },
      setItem: async () => {
        assert.fail("overwrote unread data");
      },
    },
    () => {},
  );
  await assert.rejects(store.load(), /unavailable/);
});
test("reopening releases expired reservations and preserves completed requests", async () => {
  const past = Date.now() - 10000;
  const state = transact(
    seedDemo(past),
    {
      type: "list",
      assetId: "seed-0",
      quantity: 2,
      priceKobo: 4000,
      expiresAt: past + 1000,
    },
    "sale",
    past,
  );
  const disk = storage(JSON.stringify({ ...initialSnapshot(), state }));
  await accountStore(disk, () => {}).load();
  const saved: Snapshot = JSON.parse(disk.raw!);
  assert.equal(saved.state.assets[0].reserved, 0);
  assert.equal(saved.state.sales[0].status, "cancelled");
  assert.deepEqual(saved.state.completed, ["sale"]);
});
