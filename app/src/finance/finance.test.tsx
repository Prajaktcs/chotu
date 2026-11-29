import Storage from "expo-sqlite/kv-store";
import { cleanup, fireEvent, renderRouter, screen, waitFor } from "expo-router/testing-library";
import { AppState } from "react-native";

import type {
  FinanceAccountsResponse,
  FinanceOverviewResponse,
  FinanceTransaction,
  FinanceTransactionsResponse,
} from "@/api";
import { SETTINGS_KEY, TOKEN_KEY } from "@/connection/storage";
import { type FetchCall, HEALTH, json, mockFetch } from "@/test/fetch-mock";
import type { SecureStoreMock } from "@/test/secure-store-mock";
import type * as SecureStoreModule from "@/test/secure-store-mock";

import categories from "../api/fixtures/finance-categories.json";
import { budgetSummary } from "./overview-screen";
import { editFor } from "./transactions-screen";

jest.mock("expo-secure-store", () =>
  jest.requireActual<typeof SecureStoreModule>("@/test/secure-store-mock").createSecureStoreMock(),
);
const secure = jest.requireMock<SecureStoreMock>("expo-secure-store");
const initialAppState = Object.getOwnPropertyDescriptor(AppState, "currentState");

const TODAY = "2026-11-28";
let overview: FinanceOverviewResponse;
let accounts: FinanceAccountsResponse;
let transactions: FinanceTransactionsResponse;
let write: (call: FetchCall) => Response = () => json(500, { error: "unexpected" });
let calls: FetchCall[] = [];
let restoreFetch = () => {};

const cafe: FinanceTransaction = {
  id: "t1",
  date: TODAY,
  timestamp: `${TODAY}T16:00:00+00:00`,
  amount: -12.5,
  currency: "CAD",
  merchant: "Cafe",
  category: "Coffee",
  group: "Food",
  kind: "expense",
  account: "Bank:card",
  source: "statement",
  hidden: false,
};
const grocer: FinanceTransaction = {
  ...cafe,
  id: "t2",
  date: "2026-11-27",
  amount: -40,
  merchant: "Grocer",
  category: "Food and drink",
  account: undefined,
  source: "email",
};

beforeEach(async () => {
  Object.defineProperty(AppState, "currentState", { configurable: true, value: "active" });
  jest.useFakeTimers({ now: new Date(`${TODAY}T15:00:00`), doNotFake: ["nextTick"] });
  secure.reset();
  await Storage.clear();
  secure.items.set(TOKEN_KEY, "alex_phone.test-token");
  secure.items.set(
    SETTINGS_KEY,
    JSON.stringify({
      version: 1,
      serverUrl: "https://mini.ts.net:8787",
      profile: { id: "alex", name: "Alex", weight_unit: "lb" },
    }),
  );
  overview = {
    month: "2026-11",
    currency: "CAD",
    income: 2000,
    spending: 52.5,
    net: 1947.5,
    spending_by_group: [{ group: "Food", amount: 52.5 }],
    budgets: [
      { category: "Food", spent: 52.5, limit: 50, pct: 105 },
      { category: "Shopping", spent: 10, limit: 100, pct: 10 },
    ],
  };
  accounts = {
    accounts: [
      {
        id: "Bank:card",
        institution: "Bank",
        name: "Card",
        type: "credit",
        owner: "alex",
        last_import_at: "2026-11-26T12:00:00+00:00",
        last_transaction_at: null,
      },
      {
        id: "Bank:joint",
        institution: "Bank",
        name: "Chequing",
        type: "chequing",
        owner: "joint",
        last_import_at: "2026-09-01T12:00:00+00:00",
        last_transaction_at: null,
      },
    ],
  };
  transactions = { from: "2026-10-30", to: TODAY, transactions: [cafe, grocer] };
  const mock = mockFetch({
    "GET /v1/health": () => json(200, HEALTH),
    "GET /v1/finance/overview": () => json(200, overview),
    "GET /v1/finance/accounts": () => json(200, accounts),
    "GET /v1/finance/categories": () => json(200, categories),
    "GET /v1/finance/transactions": () => json(200, transactions),
    "PATCH /v1/finance/transactions/t1": () => write(calls.at(-1)!),
  });
  calls = mock.calls;
  restoreFetch = mock.restore;
});

afterEach(async () => {
  await cleanup();
  restoreFetch();
  jest.useRealTimers();
  if (initialAppState) Object.defineProperty(AppState, "currentState", initialAppState);
});

const writes = () => calls.filter((call) => call.method !== "GET");

it("shows the month's cash flow, budgets and stale accounts", async () => {
  const router = await renderRouter("./src/app", { initialUrl: "/finance" });
  expect(await screen.findByLabelText("Net: 1947.50 CAD")).toBeTruthy();
  expect(screen.getByRole("header", { name: "November 2026" })).toBeTruthy();
  expect(screen.getByLabelText("Food: 52.50 CAD")).toBeTruthy();
  expect(screen.getByText("1 over, 1 on track.")).toBeTruthy();
  expect(screen.getByLabelText("Card, Yours. Imported 2 days ago")).toBeTruthy();
  expect(
    screen.getByLabelText(/^Chequing, Joint\. Imported \d+ days ago, needs a new import$/),
  ).toBeTruthy();
  expect(calls.find((c) => c.path === "/v1/finance/overview")?.headers["x-chotu-member"]).toBe(
    "alex",
  );
  expect(screen.getByRole("button", { name: "Next month" })).toBeDisabled();

  await fireEvent.press(screen.getByRole("button", { name: "Previous month" }));
  await waitFor(() =>
    expect(
      calls.some((c) => c.path === "/v1/finance/overview" && c.search === "?month=2026-10"),
    ).toBe(true),
  );
  await fireEvent.press(await screen.findByRole("button", { name: "Open budgets" }));
  await waitFor(() => expect(router.getPathname()).toBe("/finance/budgets"));
  expect(await screen.findByLabelText("Food: 52.50 CAD of 50.00 CAD · 105%, Over")).toBeTruthy();
});

it("lists transactions by day, searches, and edits one with a key", async () => {
  write = () => {
    const edited = { ...cafe, category: "Restaurants", merchant: "Corner cafe" };
    transactions = { ...transactions, transactions: [edited, grocer] };
    return json(200, edited);
  };
  await renderRouter("./src/app", { initialUrl: "/finance/transactions" });
  expect(await screen.findByRole("header", { name: "Today" })).toBeTruthy();
  expect(screen.getByRole("header", { name: "Yesterday" })).toBeTruthy();
  expect(
    screen.getByRole("button", {
      name: "Grocer, -40.00 CAD, Food and drink · From email, not on a statement yet. Edit",
    }),
  ).toBeTruthy();

  await fireEvent.changeText(screen.getByLabelText("Search merchants"), "groc");
  expect(screen.queryByRole("button", { name: /^Cafe,/ })).toBeNull();
  await fireEvent.changeText(screen.getByLabelText("Search merchants"), "");

  await fireEvent.press(screen.getByRole("button", { name: /^Cafe,/ }));
  const save = await screen.findByRole("button", { name: "Save Cafe" });
  expect(save).toBeDisabled();
  await fireEvent.press(screen.getByRole("radio", { name: "Restaurants" }));
  await fireEvent.changeText(screen.getByLabelText("Merchant"), " Corner cafe ");
  await fireEvent.press(screen.getByRole("button", { name: "Save Cafe" }));
  await waitFor(() => expect(writes()).toHaveLength(1));
  expect(writes()[0]).toMatchObject({
    method: "PATCH",
    path: "/v1/finance/transactions/t1",
    body: { category: "Restaurants", merchant: "Corner cafe" },
  });
  expect(writes()[0]?.headers["idempotency-key"]).toBeTruthy();
  expect(
    await screen.findByRole("button", { name: /^Corner cafe, -12.50 CAD, Restaurants/ }),
  ).toBeTruthy();
});

it("keeps an unanswered edit for an unchanged retry", async () => {
  const answers = [json(503, { error: "unavailable" }), json(200, { ...cafe, hidden: true })];
  write = () => answers.shift() ?? json(500, { error: "unexpected" });
  await renderRouter("./src/app", { initialUrl: "/finance/transactions" });
  await fireEvent.press(await screen.findByRole("button", { name: /^Cafe,/ }));
  await fireEvent.press(screen.getByRole("button", { name: "Hide Cafe from reports" }));
  expect(await screen.findByText("Couldn't save Cafe")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Dismiss" })).toBeNull();
  await fireEvent.press(screen.getByRole("button", { name: "Retry" }));
  await waitFor(() => expect(writes()).toHaveLength(2));
  expect(writes()[1]?.headers["idempotency-key"]).toBe(writes()[0]?.headers["idempotency-key"]);
  expect(writes()[1]?.body).toEqual({ hidden: true });
});

it("sends only what changed, and blank text resets", () => {
  expect(editFor(cafe, { category: "Coffee", merchant: "Cafe", notes: "" })).toEqual({});
  expect(editFor(cafe, { category: "Coffee", merchant: "  ", notes: " lunch " })).toEqual({
    merchant: null,
    notes: "lunch",
  });
  expect(
    editFor({ ...cafe, notes: "x" }, { category: "Travel", merchant: "Cafe", notes: "" }),
  ).toEqual({ category: "Travel", notes: null });
  expect(budgetSummary([85, 120, 10, 99])).toBe("1 over, 2 close to their limit, 1 on track.");
});
