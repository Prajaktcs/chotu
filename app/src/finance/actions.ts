import type { QueryClient } from "@tanstack/react-query";

import {
  type ApiClient,
  ApiError,
  type FinanceTransaction,
  type FinanceTransactionEditRequest,
  type FinanceTransactionsResponse,
} from "@/api";
import { newRequestId } from "@/workout/ids";

/** One transaction edit; `label` names it in progress and failure text. */
export type FinanceWrite = {
  transactionId: string;
  label: string;
  edit: FinanceTransactionEditRequest;
};

export type FinanceOperation = {
  requestId: string;
  write: FinanceWrite;
  pending: boolean;
  error: unknown;
};

export const categoriesKey = (scope: string) => ["finance-categories", scope] as const;
export const accountsKey = (scope: string) => ["finance-accounts", scope] as const;
export const overviewKey = (scope: string, month: string) =>
  ["finance-overview", scope, month] as const;
export const transactionsKey = (scope: string, days: number, hidden: boolean) =>
  ["finance-transactions", scope, days, hidden] as const;
const actionsKey = (scope: string) => ["finance-actions", scope] as const;

/** The server may have applied it: retry the same request before any other change. */
export function ambiguousFinanceError(error: unknown): boolean {
  if (!(error instanceof ApiError)) return true;
  return (
    error.kind === "network" ||
    error.kind === "server" ||
    (error.detail.kind === "rejected" && [408, 409, 429].includes(error.detail.status))
  );
}

/**
 * One in-memory finance write per profile, like WellbeingActions: an ambiguous
 * answer keeps its request id for an unchanged retry, and it lives in the
 * QueryClient so leaving the tab can't drop it.
 */
export class FinanceActions {
  private operation: FinanceOperation | null = null;
  private listeners = new Set<() => void>();

  constructor(
    private queryClient: QueryClient,
    readonly scope: string,
    private client: ApiClient,
  ) {}

  setClient(client: ApiClient): void {
    this.client = client;
  }

  getSnapshot = (): FinanceOperation | null => this.operation;
  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  private owned(): boolean {
    return this.queryClient.getQueryData(actionsKey(this.scope)) === this;
  }

  private publish(operation: FinanceOperation | null): void {
    this.operation = operation;
    for (const listener of this.listeners) listener();
  }

  async start(write: FinanceWrite): Promise<void> {
    if (!this.owned() || this.operation) return;
    const operation = { requestId: newRequestId(), write, pending: true, error: null };
    this.publish(operation);
    await this.send(operation);
  }

  async retry(): Promise<void> {
    if (!this.owned() || !this.operation || this.operation.pending) return;
    const operation = { ...this.operation, pending: true, error: null };
    this.publish(operation);
    await this.send(operation);
  }

  dismiss(): void {
    const operation = this.operation;
    if (operation && !operation.pending && !ambiguousFinanceError(operation.error)) {
      this.publish(null);
    }
  }

  /** Replaces the edited row in every cached transaction list. */
  private store(row: FinanceTransaction): void {
    this.queryClient.setQueriesData<FinanceTransactionsResponse>(
      { queryKey: ["finance-transactions", this.scope] },
      (cached) =>
        cached
          ? {
              ...cached,
              transactions: cached.transactions.map((t) => (t.id === row.id ? row : t)),
            }
          : cached,
    );
  }

  private async send(operation: FinanceOperation): Promise<void> {
    const { write, requestId } = operation;
    try {
      const row = await this.client.editTransaction(write.transactionId, write.edit, requestId);
      if (!this.owned()) return;
      this.store(row);
      this.publish(null);
    } catch (error) {
      if (!this.owned()) return;
      this.publish({ ...operation, pending: false, error });
    }
    // Saved or refused, the server's answer is what the tabs should show.
    void this.queryClient.invalidateQueries({ queryKey: ["finance-transactions", this.scope] });
    void this.queryClient.invalidateQueries({ queryKey: ["finance-overview", this.scope] });
  }
}

export function financeActions(
  queryClient: QueryClient,
  scope: string,
  client: ApiClient,
): FinanceActions {
  const key = actionsKey(scope);
  let actions = queryClient.getQueryData<FinanceActions>(key);
  if (!actions) {
    queryClient.setQueryDefaults(key, { gcTime: Infinity });
    actions = new FinanceActions(queryClient, scope, client);
    queryClient.setQueryData(key, actions);
  }
  actions.setClient(client);
  return actions;
}
