import { useState } from "react";
import { Pressable, View } from "react-native";

import type { FinanceCategory, FinanceTransaction, FinanceTransactionEditRequest } from "@/api";
import { Button } from "@/components/button";
import { Card } from "@/components/card";
import { LoadFailed } from "@/components/load-failed";
import { Progress } from "@/components/progress";
import { Section } from "@/components/section";
import { TabScreen } from "@/components/tab-screen";
import { TextField } from "@/components/text-field";
import { ThemedText } from "@/components/themed-text";
import { messageForLoad, useAuthErrorRoute, useProfileSession } from "@/connection";
import { dayLabel, localDate } from "@/food/format";
import { useTheme } from "@/theme";

import type { FinanceActions } from "./actions";
import { money, useCategories, useFinanceActions, useTransactions, WriteStatus } from "./shared";

const RANGES = [30, 90] as const;

/** Finance › Transactions: recent rows by day, searchable, each editable. */
export function TransactionsScreen() {
  const session = useProfileSession();
  return <ProfileTransactions key={session.scope} />;
}

/** What a row's source means for the reader, if anything. */
export function sourceNote(row: FinanceTransaction): string | null {
  if (row.source === "email") return "From email, not on a statement yet";
  if (row.source === "receipt") return "From a receipt";
  return null;
}

/** The fields of an edit that differ from the row; blank text resets to the import. */
export function editFor(
  row: FinanceTransaction,
  form: { category: string; merchant: string; notes: string },
): FinanceTransactionEditRequest {
  const edit: FinanceTransactionEditRequest = {};
  if (form.category !== row.category) edit.category = form.category;
  const merchant = form.merchant.trim();
  if (merchant !== row.merchant) edit.merchant = merchant || null;
  const notes = form.notes.trim();
  if (notes !== (row.notes ?? "")) edit.notes = notes || null;
  return edit;
}

function ProfileTransactions() {
  const theme = useTheme();
  const [days, setDays] = useState<(typeof RANGES)[number]>(30);
  const [hidden, setHidden] = useState(false);
  const [search, setSearch] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const transactions = useTransactions(days, hidden);
  const categories = useCategories();
  const { actions, operation } = useFinanceActions();
  const authError = useAuthErrorRoute([transactions.error, categories.error, operation?.error]);
  const error = transactions.error ?? categories.error;
  const needle = search.trim().toLowerCase();
  const rows = (transactions.data?.transactions ?? []).filter(
    (row) => !needle || row.merchant.toLowerCase().includes(needle),
  );
  const today = localDate();
  const byDay = new Map<string, FinanceTransaction[]>();
  for (const row of rows) byDay.set(row.date, [...(byDay.get(row.date) ?? []), row]);

  return (
    <TabScreen
      screen="finance-transactions"
      onRefresh={() => Promise.all([transactions.refetch(), categories.refetch()])}
    >
      <TextField
        label="Search merchants"
        value={search}
        onChangeText={setSearch}
        placeholder="Grocer"
      />
      <View style={{ flexDirection: "row", gap: theme.spacing.sm, flexWrap: "wrap" }}>
        {RANGES.map((range) => (
          <Button
            key={range}
            label={`${range} days`}
            accessibilityLabel={`Show the last ${range} days`}
            variant={days === range ? "primary" : "secondary"}
            onPress={() => setDays(range)}
          />
        ))}
        <Button
          label={hidden ? "Hide hidden" : "Show hidden"}
          accessibilityLabel={
            hidden ? "Leave out hidden transactions" : "Include hidden transactions"
          }
          variant="text"
          onPress={() => setHidden(!hidden)}
        />
      </View>
      <WriteStatus operation={operation} showError={!authError} actions={actions} />
      {!transactions.data && transactions.isPending ? (
        <Progress label="Loading transactions" />
      ) : null}
      {error && !authError ? (
        <LoadFailed
          what="transactions"
          noun="transactions"
          message={messageForLoad(error)}
          keptNote={transactions.data ? "Showing the last loaded transactions." : undefined}
          onRetry={() => void Promise.all([transactions.refetch(), categories.refetch()])}
        />
      ) : null}
      {transactions.data && rows.length === 0 ? (
        <ThemedText color="muted">
          {needle
            ? "No merchant matches that search."
            : `No transactions in the last ${days} days.`}
        </ThemedText>
      ) : null}
      {[...byDay.entries()].map(([date, dayRows]) => (
        <Section key={date} title={dayLabel(date, today)}>
          {dayRows.map((row) =>
            open === row.id ? (
              <Editor
                key={row.id}
                row={row}
                categories={categories.data?.categories ?? []}
                busy={operation !== null}
                actions={actions}
                onClose={() => setOpen(null)}
              />
            ) : (
              <TransactionRow key={row.id} row={row} onPress={() => setOpen(row.id)} />
            ),
          )}
        </Section>
      ))}
    </TabScreen>
  );
}

function TransactionRow({ row, onPress }: { row: FinanceTransaction; onPress: () => void }) {
  const theme = useTheme();
  const note = sourceNote(row);
  const details = [row.category, row.hidden ? "Hidden" : null, note].filter(Boolean).join(" · ");
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`${row.merchant}, ${money(row.amount, row.currency)}, ${details}. Edit`}
      onPress={onPress}
      style={{
        minHeight: theme.minTapTarget,
        flexDirection: "row",
        alignItems: "center",
        gap: theme.spacing.sm,
      }}
    >
      <View style={{ flex: 1, gap: theme.spacing.xs }}>
        <ThemedText medium color={row.hidden ? "muted" : "text"}>
          {row.merchant}
        </ThemedText>
        <ThemedText variant="label" color="muted">
          {details}
        </ThemedText>
      </View>
      <ThemedText medium color={row.hidden ? "muted" : "text"}>
        {money(row.amount, row.currency)}
      </ThemedText>
    </Pressable>
  );
}

function Editor({
  row,
  categories,
  busy,
  actions,
  onClose,
}: {
  row: FinanceTransaction;
  categories: FinanceCategory[];
  busy: boolean;
  actions: FinanceActions;
  onClose: () => void;
}) {
  const theme = useTheme();
  const [category, setCategory] = useState(row.category);
  const [merchant, setMerchant] = useState(row.merchant);
  const [notes, setNotes] = useState(row.notes ?? "");
  const edit = editFor(row, { category, merchant, notes });
  const unchanged = Object.keys(edit).length === 0;
  const label = row.merchant;
  const groups = [...new Set(categories.map((c) => c.group))];
  return (
    <Card title={`${row.merchant} · ${money(row.amount, row.currency)}`}>
      {sourceNote(row) ? <ThemedText color="muted">{sourceNote(row)}</ThemedText> : null}
      <ThemedText variant="label" color="muted" medium>
        Category
      </ThemedText>
      {groups.map((group) => (
        <View key={group} style={{ gap: theme.spacing.xs }}>
          <ThemedText variant="label" color="muted">
            {group}
          </ThemedText>
          <View
            accessibilityRole="radiogroup"
            accessibilityLabel={`${group} categories`}
            style={{ flexDirection: "row", flexWrap: "wrap", gap: theme.spacing.xs }}
          >
            {categories
              .filter((c) => c.group === group)
              .map((c) => (
                <Pressable
                  key={c.name}
                  accessibilityRole="radio"
                  accessibilityLabel={c.name}
                  accessibilityState={{ checked: category === c.name, disabled: busy }}
                  aria-checked={category === c.name}
                  disabled={busy}
                  onPress={() => setCategory(c.name)}
                  style={{
                    minHeight: theme.minTapTarget,
                    paddingHorizontal: theme.spacing.md,
                    justifyContent: "center",
                    borderRadius: theme.radii.full,
                    borderWidth: 1,
                    borderColor: theme.colors.outline,
                    backgroundColor: category === c.name ? theme.colors.container : "transparent",
                  }}
                >
                  <ThemedText>{c.name}</ThemedText>
                </Pressable>
              ))}
          </View>
        </View>
      ))}
      <TextField label="Merchant" value={merchant} onChangeText={setMerchant} />
      <TextField label="Notes (optional)" value={notes} onChangeText={setNotes} prose />
      <Button
        label="Save"
        accessibilityLabel={`Save ${label}`}
        disabled={busy || unchanged}
        onPress={() => void actions.start({ transactionId: row.id, label, edit }).then(onClose)}
      />
      <Button
        label={row.hidden ? "Unhide" : "Hide"}
        accessibilityLabel={row.hidden ? `Unhide ${label}` : `Hide ${label} from reports`}
        variant="secondary"
        disabled={busy}
        onPress={() =>
          void actions
            .start({ transactionId: row.id, label, edit: { hidden: !row.hidden } })
            .then(onClose)
        }
      />
      <Button
        label="Reset to imported"
        accessibilityLabel={`Reset ${label} category and merchant to the imported values`}
        variant="text"
        disabled={busy}
        onPress={() =>
          void actions
            .start({ transactionId: row.id, label, edit: { category: null, merchant: null } })
            .then(onClose)
        }
      />
      <Button
        label="Cancel"
        accessibilityLabel="Close the editor"
        variant="text"
        onPress={onClose}
      />
    </Card>
  );
}
