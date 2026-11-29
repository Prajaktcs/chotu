import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useSyncExternalStore } from "react";

import type { FinanceAccount } from "@/api";
import { Button } from "@/components/button";
import { Card } from "@/components/card";
import { Progress } from "@/components/progress";
import { ThemedText } from "@/components/themed-text";
import { messageForError, useProfileSession } from "@/connection";
import { localDate, shiftDate } from "@/food/format";

import {
  accountsKey,
  ambiguousFinanceError,
  categoriesKey,
  type FinanceActions,
  type FinanceOperation,
  financeActions,
  overviewKey,
  transactionsKey,
} from "./actions";

/** An account untouched by imports this long is called out as stale. */
export const STALE_IMPORT_DAYS = 35;

export function useOverview(month: string | undefined) {
  const { client, scope } = useProfileSession();
  return useQuery({
    queryKey: overviewKey(scope, month ?? "current"),
    queryFn: () => client.financeOverview(month),
    retry: false,
  });
}

export function useAccounts() {
  const { client, scope } = useProfileSession();
  return useQuery({
    queryKey: accountsKey(scope),
    queryFn: () => client.financeAccounts(),
    retry: false,
  });
}

export function useCategories() {
  const { client, scope } = useProfileSession();
  return useQuery({
    queryKey: categoriesKey(scope),
    queryFn: () => client.financeCategories(),
    retry: false,
    staleTime: Infinity,
  });
}

/** The last `days` days (the server allows at most 90), with or without hidden rows. */
export function useTransactions(days: number, hidden: boolean) {
  const { client, scope } = useProfileSession();
  return useQuery({
    queryKey: transactionsKey(scope, days, hidden),
    queryFn: () => {
      // 30 days is the server's default range, ending on the household's today.
      if (days <= 30) return client.financeTransactions(hidden ? { hidden } : undefined);
      const to = localDate();
      return client.financeTransactions({ from: shiftDate(to, 1 - days), to, hidden });
    },
    retry: false,
  });
}

export function useFinanceActions(): {
  actions: FinanceActions;
  operation: FinanceOperation | null;
} {
  const { client, scope } = useProfileSession();
  const queryClient = useQueryClient();
  const actions = financeActions(queryClient, scope, client);
  const operation = useSyncExternalStore(
    actions.subscribe,
    actions.getSnapshot,
    actions.getSnapshot,
  );
  return { actions, operation };
}

/** An edit in progress, or why it failed with Retry (and Dismiss once nothing may be saved). */
export function WriteStatus({
  operation,
  showError,
  actions,
}: {
  operation: FinanceOperation | null;
  showError: boolean;
  actions: FinanceActions;
}) {
  if (!operation) return null;
  const label = operation.write.label;
  if (operation.pending) return <Progress label={`Saving ${label}…`} />;
  if (!showError) return null;
  const ambiguous = ambiguousFinanceError(operation.error);
  return (
    <Card title={`Couldn't save ${label}`}>
      <ThemedText accessibilityRole="alert">{messageForError(operation.error)}</ThemedText>
      {ambiguous ? (
        <ThemedText color="muted">
          The server may have saved this. Retry it unchanged before making another change.
        </ThemedText>
      ) : null}
      <Button label="Retry" accessibilityLabel="Retry" onPress={() => void actions.retry()} />
      {ambiguous ? null : (
        <Button
          label="Dismiss"
          accessibilityLabel="Dismiss"
          variant="text"
          onPress={() => actions.dismiss()}
        />
      )}
    </Card>
  );
}

/** `-12.50 CAD`: signed, two decimals, with the currency code. */
export function money(amount: number, currency: string): string {
  const sign = amount < 0 ? "-" : "";
  return `${sign}${Math.abs(amount).toFixed(2)} ${currency}`;
}

/** `YYYY-MM` shifted by whole months. */
export function shiftMonth(month: string, months: number): string {
  const year = Number(month.slice(0, 4));
  const index = Number(month.slice(5, 7));
  const total = year * 12 + (index - 1) + months;
  return `${Math.floor(total / 12)}-${String((total % 12) + 1).padStart(2, "0")}`;
}

/** `May 2026`. */
export function monthLabel(month: string): string {
  const year = Number(month.slice(0, 4));
  const index = Number(month.slice(5, 7));
  const names = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
  ];
  return `${names[index - 1]} ${year}`;
}

/** Whole days between an RFC 3339 instant and `now`. */
export function daysSince(timestamp: string, now = new Date()): number {
  return Math.floor((now.getTime() - new Date(timestamp).getTime()) / 86_400_000);
}

/** When the account was last imported, and whether that's stale. */
export function importStatus(
  account: FinanceAccount,
  now = new Date(),
): { text: string; stale: boolean } {
  if (!account.last_import_at) return { text: "No import recorded", stale: true };
  const days = daysSince(account.last_import_at, now);
  const text =
    days <= 0 ? "Imported today" : days === 1 ? "Imported yesterday" : `Imported ${days} days ago`;
  return { text, stale: days > STALE_IMPORT_DAYS };
}

/** `Yours` or `Joint`, from the profile's point of view. */
export function ownerLabel(account: FinanceAccount): string {
  return account.owner === "joint" ? "Joint" : "Yours";
}
