import { useState } from "react";
import { View } from "react-native";

import { Button } from "@/components/button";
import { LoadFailed } from "@/components/load-failed";
import { Progress } from "@/components/progress";
import { Section } from "@/components/section";
import { useSectionNavigation } from "@/components/section-nav";
import { TabScreen } from "@/components/tab-screen";
import { ThemedText } from "@/components/themed-text";
import { messageForLoad, useAuthErrorRoute, useProfileSession } from "@/connection";
import { useTheme } from "@/theme";

import {
  importStatus,
  money,
  monthLabel,
  ownerLabel,
  shiftMonth,
  useAccounts,
  useOverview,
} from "./shared";

/** Finance › Overview: a month's cash flow and spending, and each account's import status. */
export function FinanceOverviewScreen() {
  const session = useProfileSession();
  return <ProfileOverview key={session.scope} />;
}

function Row({ label, value, strong = false }: { label: string; value: string; strong?: boolean }) {
  return (
    <View
      accessible
      accessibilityLabel={`${label}: ${value}`}
      style={{ flexDirection: "row", justifyContent: "space-between" }}
    >
      <ThemedText medium={strong}>{label}</ThemedText>
      <ThemedText medium>{value}</ThemedText>
    </View>
  );
}

function ProfileOverview() {
  const theme = useTheme();
  const go = useSectionNavigation("finance");
  // Undefined is the server's current month; once loaded, arrows pick others.
  const [month, setMonth] = useState<string | undefined>(undefined);
  const [current, setCurrent] = useState<string | undefined>(undefined);
  const overview = useOverview(month);
  const accounts = useAccounts();
  const authError = useAuthErrorRoute([overview.error, accounts.error]);
  const error = overview.error ?? accounts.error;
  const data = overview.data;
  if (data && month === undefined && current !== data.month) setCurrent(data.month);
  const shown = data?.month ?? month;
  const refresh = () => Promise.all([overview.refetch(), accounts.refetch()]);

  return (
    <TabScreen screen="finance" onRefresh={refresh}>
      {(!data && overview.isPending) || (!accounts.data && accounts.isPending) ? (
        <Progress label="Loading your finances" />
      ) : null}
      {error && !authError ? (
        <LoadFailed
          what="your finances"
          noun="finances"
          message={messageForLoad(error)}
          keptNote={data ? "Showing the last loaded month." : undefined}
          onRetry={() => void refresh()}
        />
      ) : null}
      {shown ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: theme.spacing.sm }}>
          <Button
            label="‹"
            accessibilityLabel="Previous month"
            variant="secondary"
            onPress={() => setMonth(shiftMonth(shown, -1))}
          />
          <View style={{ flex: 1, alignItems: "center" }}>
            <ThemedText variant="title" accessibilityRole="header" accessibilityLiveRegion="polite">
              {monthLabel(shown)}
            </ThemedText>
          </View>
          <Button
            label="›"
            accessibilityLabel="Next month"
            variant="secondary"
            disabled={!current || shown >= current}
            onPress={() => setMonth(shiftMonth(shown, 1))}
          />
        </View>
      ) : null}
      {data ? (
        <>
          <Section
            title="Cash flow"
            subtitle="Your accounts and joint ones. Transfers are left out."
          >
            <Row label="Income" value={money(data.income, data.currency)} />
            <Row label="Spending" value={money(data.spending, data.currency)} />
            <Row label="Net" value={money(data.net, data.currency)} strong />
            <Button
              label="See transactions"
              accessibilityLabel="Open transactions"
              variant="text"
              onPress={() => go("finance-transactions")}
            />
          </Section>
          <Section title="Spending by group">
            {data.spending_by_group.length === 0 ? (
              <ThemedText color="muted">No spending this month.</ThemedText>
            ) : (
              data.spending_by_group.map((group) => (
                <Row
                  key={group.group}
                  label={group.group}
                  value={money(group.amount, data.currency)}
                />
              ))
            )}
          </Section>
          {data.budgets.length > 0 ? (
            <Section title="Budgets">
              <ThemedText color="muted">{budgetSummary(data.budgets.map((b) => b.pct))}</ThemedText>
              <Button
                label="See budgets"
                accessibilityLabel="Open budgets"
                variant="secondary"
                onPress={() => go("finance-budgets")}
              />
            </Section>
          ) : null}
        </>
      ) : null}
      {accounts.data ? (
        <Section
          title="Accounts"
          subtitle="Import a new CSV by dropping it in your folder in chotu_drop."
        >
          {accounts.data.accounts.length === 0 ? (
            <ThemedText color="muted">
              No accounts yet. An account appears after its first CSV import, once it has an owner.
            </ThemedText>
          ) : (
            accounts.data.accounts.map((account) => {
              const status = importStatus(account);
              return (
                <View
                  key={account.id}
                  accessible
                  accessibilityLabel={`${account.name}, ${ownerLabel(account)}. ${status.text}${status.stale ? ", needs a new import" : ""}`}
                  style={{ gap: theme.spacing.xs }}
                >
                  <ThemedText medium>{`${account.name} · ${ownerLabel(account)}`}</ThemedText>
                  <ThemedText color={status.stale ? "error" : "muted"}>
                    {status.stale ? `${status.text}. Time for a new export.` : status.text}
                  </ThemedText>
                </View>
              );
            })
          )}
        </Section>
      ) : null}
    </TabScreen>
  );
}

/** `2 over, 1 close to its limit, 3 on track.` */
export function budgetSummary(pcts: number[]): string {
  const over = pcts.filter((pct) => pct >= 100).length;
  const watch = pcts.filter((pct) => pct >= 80 && pct < 100).length;
  const ok = pcts.length - over - watch;
  const parts = [
    over ? `${over} over` : null,
    watch ? `${watch} close to ${watch === 1 ? "its" : "their"} limit` : null,
    ok ? `${ok} on track` : null,
  ].filter(Boolean);
  return `${parts.join(", ")}.`;
}
