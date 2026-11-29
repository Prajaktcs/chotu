import { View } from "react-native";

import { Card } from "@/components/card";
import { LoadFailed } from "@/components/load-failed";
import { Progress } from "@/components/progress";
import { Section } from "@/components/section";
import { TabScreen } from "@/components/tab-screen";
import { ThemedText } from "@/components/themed-text";
import { messageForLoad, useAuthErrorRoute, useProfileSession } from "@/connection";
import { useTheme } from "@/theme";

import { money, monthLabel, useOverview } from "./shared";

/** Finance › Budgets: this month's spending against each budget. */
export function BudgetsScreen() {
  const session = useProfileSession();
  return <ProfileBudgets key={session.scope} />;
}

/** `Over`, `Close to limit` or `On track`, as Signal's `/budget` marks them. */
export function budgetStatus(pct: number): string {
  if (pct >= 100) return "Over";
  if (pct >= 80) return "Close to limit";
  return "On track";
}

function ProfileBudgets() {
  const theme = useTheme();
  const overview = useOverview(undefined);
  const authError = useAuthErrorRoute([overview.error]);
  const data = overview.data;
  return (
    <TabScreen screen="finance-budgets" onRefresh={() => overview.refetch()}>
      {!data && overview.isPending ? <Progress label="Loading budgets" /> : null}
      {overview.error && !authError ? (
        <LoadFailed
          what="budgets"
          noun="budgets"
          message={messageForLoad(overview.error)}
          keptNote={data ? "Showing the last loaded budgets." : undefined}
          onRetry={() => void overview.refetch()}
        />
      ) : null}
      {data && data.budgets.length === 0 ? (
        <Card title="Budgets">
          <ThemedText variant="title" accessibilityRole="header">
            No budgets yet
          </ThemedText>
          <ThemedText color="muted">
            Set one in Signal with /budget set, for example /budget set Food 800. A budget names a
            group (like Food) or a single category.
          </ThemedText>
        </Card>
      ) : null}
      {data && data.budgets.length > 0 ? (
        <Section
          title={monthLabel(data.month)}
          subtitle="Counts your accounts and joint ones. Change budgets with /budget set in Signal."
        >
          {data.budgets.map((budget) => {
            const status = budgetStatus(budget.pct);
            const line = `${money(budget.spent, data.currency)} of ${money(budget.limit, data.currency)} · ${Math.round(budget.pct)}%`;
            return (
              <View
                key={budget.category}
                accessible
                accessibilityLabel={`${budget.category}: ${line}, ${status}`}
                style={{ gap: theme.spacing.xs }}
              >
                <View style={{ flexDirection: "row", justifyContent: "space-between" }}>
                  <ThemedText medium>{budget.category}</ThemedText>
                  <ThemedText color={budget.pct >= 100 ? "error" : "muted"} medium>
                    {status}
                  </ThemedText>
                </View>
                <ThemedText color="muted">{line}</ThemedText>
                <View
                  style={{
                    height: theme.spacing.xs,
                    borderRadius: theme.radii.full,
                    backgroundColor: theme.colors.container,
                    overflow: "hidden",
                  }}
                >
                  <View
                    style={{
                      width: `${Math.min(100, Math.max(0, budget.pct))}%`,
                      height: "100%",
                      backgroundColor:
                        budget.pct >= 100 ? theme.colors.error : theme.colors.primary,
                    }}
                  />
                </View>
              </View>
            );
          })}
        </Section>
      ) : null}
    </TabScreen>
  );
}
