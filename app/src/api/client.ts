import { APP_VERSION } from "./app-version";
import { ApiError } from "./errors";
import type {
  CalendarResponse,
  CheckinRequest,
  CheckinsResponse,
  ConditionsResponse,
  HealthTrendsResponse,
  AdjustDayRequest,
  ClearDayRequest,
  CorrectMealRequest,
  CorrectMealResponse,
  CompletedTasksResponse,
  CreatedTaskResponse,
  CreateTaskRequest,
  AddMealRequest,
  EditMealRequest,
  ErrorBody,
  FinanceAccountsResponse,
  FinanceCategoriesResponse,
  FinanceOverviewResponse,
  FinanceTransaction,
  FinanceTransactionEditRequest,
  FinanceTransactionsResponse,
  FoodDayResponse,
  FoodTrendsResponse,
  Health,
  LogSetRequest,
  Me,
  PlanResponse,
  SetDeletedResponse,
  SetLoggedResponse,
  StatusResponse,
  StatusTipResponse,
  TaskResponse,
  TasksResponse,
  TaskTrendsResponse,
  WorkoutDoneResponse,
  WorkoutHistoryResponse,
  WorkoutResponse,
  WorkoutTrendsResponse,
} from "./types";

export type ApiClientConfig = {
  /** e.g. `https://mini.tailnet.ts.net:8787`; a trailing slash is fine. */
  serverUrl: string;
  /** The device token. Sent only as `Authorization: Bearer`. */
  token: string;
  /** The chosen profile, sent as `X-Chotu-Member`. Null before one is chosen. */
  memberId?: string | null;
  /** Defaults to this build's version. */
  appVersion?: string;
  /** Defaults to the global fetch; injectable for tests. */
  fetch?: typeof fetch;
};

type RequestOptions = {
  method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  path: string;
  /** Unauthenticated endpoints (health) send no token or member. */
  auth: boolean;
  body?: unknown;
  /** Required on writes. The caller keeps it so a retry reuses the same id. */
  idempotencyKey?: string;
};

/** Typed access to the coordinator's `/v1` API. */
export type ApiClient = {
  health(): Promise<Health>;
  me(): Promise<Me>;
  workout(): Promise<WorkoutResponse>;
  logSet(set: LogSetRequest, idempotencyKey: string): Promise<SetLoggedResponse>;
  finishWorkout(idempotencyKey: string): Promise<WorkoutDoneResponse>;
  deleteSet(setId: string, idempotencyKey: string): Promise<SetDeletedResponse>;
  /** Past workouts on up to `days` workout days before `before` (newest first). */
  workoutHistory(page?: { before?: string; days?: number }): Promise<WorkoutHistoryResponse>;
  /** Training over the last `days` household days (7–90). */
  workoutTrends(days: number): Promise<WorkoutTrendsResponse>;
  tasks(): Promise<TasksResponse>;
  completeTask(taskId: string, requestId: string): Promise<TaskResponse>;
  snoozeTask(taskId: string, days: number, requestId: string): Promise<TaskResponse>;
  reopenTask(taskId: string, requestId: string): Promise<TaskResponse>;
  /** Takes the task for the chosen profile. */
  assignTask(taskId: string, requestId: string): Promise<TaskResponse>;
  createTask(task: CreateTaskRequest, requestId: string): Promise<CreatedTaskResponse>;
  completedTasks(page?: { before?: string; limit?: number }): Promise<CompletedTasksResponse>;
  taskTrends(days: number): Promise<TaskTrendsResponse>;
  status(): Promise<StatusResponse>;
  /** A fresh coach tip from the local model; slow, and `503 coach_unavailable` when it fails. */
  statusTip(): Promise<StatusTipResponse>;
  /** Today's events on the chosen profile's own calendar; `502 calendar_failed` when Google fails. */
  calendar(): Promise<CalendarResponse>;
  plan(): Promise<PlanResponse>;
  generatePlan(requestId: string): Promise<PlanResponse>;
  regeneratePlan(requestId: string): Promise<PlanResponse>;
  /** The household's today when `date` is omitted. */
  food(date?: string): Promise<FoodDayResponse>;
  addMeal(meal: AddMealRequest, requestId: string): Promise<FoodDayResponse>;
  editMeal(mealId: string, edit: EditMealRequest, requestId: string): Promise<FoodDayResponse>;
  correctMeal(
    mealId: string,
    correction: CorrectMealRequest,
    requestId: string,
  ): Promise<CorrectMealResponse>;
  deleteMeal(mealId: string, requestId: string): Promise<FoodDayResponse>;
  clearFoodDay(day: ClearDayRequest, requestId: string): Promise<FoodDayResponse>;
  adjustFoodDay(totals: AdjustDayRequest, requestId: string): Promise<FoodDayResponse>;
  foodTrends(days: number): Promise<FoodTrendsResponse>;
  healthConditions(): Promise<ConditionsResponse>;
  setWatch(
    conditionId: string,
    tag: string,
    watched: boolean,
    requestId: string,
  ): Promise<ConditionsResponse>;
  /** The last 7 days when the range is omitted. */
  checkins(range?: { from: string; to: string }): Promise<CheckinsResponse>;
  putCheckin(
    date: string,
    conditionId: string,
    checkin: CheckinRequest,
    requestId: string,
  ): Promise<CheckinsResponse>;
  deleteCheckin(date: string, conditionId: string, requestId: string): Promise<CheckinsResponse>;
  healthTrends(days: number): Promise<HealthTrendsResponse>;
  financeCategories(): Promise<FinanceCategoriesResponse>;
  financeAccounts(): Promise<FinanceAccountsResponse>;
  /** At most 90 days, inclusive; the last 30 by default. */
  financeTransactions(query?: {
    from?: string;
    to?: string;
    hidden?: boolean;
  }): Promise<FinanceTransactionsResponse>;
  editTransaction(
    transactionId: string,
    edit: FinanceTransactionEditRequest,
    requestId: string,
  ): Promise<FinanceTransaction>;
  financeOverview(month?: string): Promise<FinanceOverviewResponse>;
};

export function createApiClient(config: ApiClientConfig): ApiClient {
  const request = <T>(options: RequestOptions) => send<T>(config, options);
  return {
    health: async () => {
      const health = await request<Health>({ method: "GET", path: "/v1/health", auth: false });
      const installed = (config.appVersion ?? APP_VERSION).split(/[+-]/)[0]!.split(".").map(Number);
      const minimum = health.min_app_version.split(/[+-]/)[0]!.split(".").map(Number);
      for (let i = 0; i < 3; i++) {
        if (installed[i]! < minimum[i]!) {
          throw new ApiError({
            kind: "updateRequired",
            status: 426,
            minAppVersion: health.min_app_version,
          });
        }
        if (installed[i]! > minimum[i]!) break;
      }
      return health;
    },
    me: () => request({ method: "GET", path: "/v1/me", auth: true }),
    workout: () => request({ method: "GET", path: "/v1/workout", auth: true }),
    workoutHistory: (page = {}) => {
      const query = new URLSearchParams();
      if (page.before !== undefined) query.set("before", page.before);
      if (page.days !== undefined) query.set("days", String(page.days));
      const search = query.toString();
      return request({
        method: "GET",
        path: search ? `/v1/workout/history?${search}` : "/v1/workout/history",
        auth: true,
      });
    },
    workoutTrends: (days) =>
      request({ method: "GET", path: `/v1/workout/trends?days=${days}`, auth: true }),
    tasks: () => request({ method: "GET", path: "/v1/tasks", auth: true }),
    status: () => request({ method: "GET", path: "/v1/status", auth: true }),
    statusTip: () => request({ method: "GET", path: "/v1/status/tip", auth: true }),
    calendar: () => request({ method: "GET", path: "/v1/calendar", auth: true }),
    plan: () => request({ method: "GET", path: "/v1/plan", auth: true }),
    generatePlan: (idempotencyKey) =>
      request({ method: "POST", path: "/v1/plan", auth: true, idempotencyKey }),
    regeneratePlan: (idempotencyKey) =>
      request({ method: "POST", path: "/v1/plan/regenerate", auth: true, idempotencyKey }),
    food: (date) =>
      request({
        method: "GET",
        path: date === undefined ? "/v1/food" : `/v1/food?date=${encodeURIComponent(date)}`,
        auth: true,
      }),
    addMeal: (meal, idempotencyKey) =>
      request({ method: "POST", path: "/v1/food", auth: true, body: meal, idempotencyKey }),
    editMeal: (mealId, edit, idempotencyKey) =>
      request({
        method: "PATCH",
        path: `/v1/food/${encodeURIComponent(mealId)}`,
        auth: true,
        body: edit,
        idempotencyKey,
      }),
    correctMeal: (mealId, correction, idempotencyKey) =>
      request({
        method: "POST",
        path: `/v1/food/${encodeURIComponent(mealId)}/correct`,
        auth: true,
        body: correction,
        idempotencyKey,
      }),
    deleteMeal: (mealId, idempotencyKey) =>
      request({
        method: "DELETE",
        path: `/v1/food/${encodeURIComponent(mealId)}`,
        auth: true,
        idempotencyKey,
      }),
    clearFoodDay: (day, idempotencyKey) =>
      request({ method: "POST", path: "/v1/food/clear", auth: true, body: day, idempotencyKey }),
    adjustFoodDay: (totals, idempotencyKey) =>
      request({
        method: "POST",
        path: "/v1/food/adjust",
        auth: true,
        body: totals,
        idempotencyKey,
      }),
    foodTrends: (days) =>
      request({ method: "GET", path: `/v1/food/trends?days=${days}`, auth: true }),
    healthConditions: () => request({ method: "GET", path: "/v1/health/conditions", auth: true }),
    setWatch: (conditionId, tag, watched, idempotencyKey) =>
      request({
        method: watched ? "PUT" : "DELETE",
        path: `/v1/health/conditions/${encodeURIComponent(conditionId)}/watchlist/${encodeURIComponent(tag)}`,
        auth: true,
        idempotencyKey,
      }),
    checkins: (range) =>
      request({
        method: "GET",
        path: range
          ? `/v1/health/checkins?from=${encodeURIComponent(range.from)}&to=${encodeURIComponent(range.to)}`
          : "/v1/health/checkins",
        auth: true,
      }),
    putCheckin: (date, conditionId, checkin, idempotencyKey) =>
      request({
        method: "PUT",
        path: `/v1/health/checkins/${encodeURIComponent(date)}/${encodeURIComponent(conditionId)}`,
        auth: true,
        body: checkin,
        idempotencyKey,
      }),
    deleteCheckin: (date, conditionId, idempotencyKey) =>
      request({
        method: "DELETE",
        path: `/v1/health/checkins/${encodeURIComponent(date)}/${encodeURIComponent(conditionId)}`,
        auth: true,
        idempotencyKey,
      }),
    healthTrends: (days) =>
      request({ method: "GET", path: `/v1/health/trends?days=${days}`, auth: true }),
    financeCategories: () => request({ method: "GET", path: "/v1/finance/categories", auth: true }),
    financeAccounts: () => request({ method: "GET", path: "/v1/finance/accounts", auth: true }),
    financeTransactions: (query = {}) => {
      const params = new URLSearchParams();
      if (query.from) params.set("from", query.from);
      if (query.to) params.set("to", query.to);
      if (query.hidden) params.set("hidden", "true");
      const search = params.toString();
      return request({
        method: "GET",
        path: `/v1/finance/transactions${search ? `?${search}` : ""}`,
        auth: true,
      });
    },
    editTransaction: (transactionId, edit, idempotencyKey) =>
      request({
        method: "PATCH",
        path: `/v1/finance/transactions/${encodeURIComponent(transactionId)}`,
        auth: true,
        body: edit,
        idempotencyKey,
      }),
    financeOverview: (month) =>
      request({
        method: "GET",
        path: month
          ? `/v1/finance/overview?month=${encodeURIComponent(month)}`
          : "/v1/finance/overview",
        auth: true,
      }),
    completeTask: (taskId, idempotencyKey) =>
      request({
        method: "POST",
        path: `/v1/tasks/${encodeURIComponent(taskId)}/complete`,
        auth: true,
        idempotencyKey,
      }),
    snoozeTask: (taskId, days, idempotencyKey) =>
      request({
        method: "POST",
        path: `/v1/tasks/${encodeURIComponent(taskId)}/snooze`,
        auth: true,
        body: { days },
        idempotencyKey,
      }),
    reopenTask: (taskId, idempotencyKey) =>
      request({
        method: "POST",
        path: `/v1/tasks/${encodeURIComponent(taskId)}/reopen`,
        auth: true,
        idempotencyKey,
      }),
    assignTask: (taskId, idempotencyKey) =>
      request({
        method: "POST",
        path: `/v1/tasks/${encodeURIComponent(taskId)}/assign`,
        auth: true,
        idempotencyKey,
      }),
    createTask: (task, idempotencyKey) =>
      request({ method: "POST", path: "/v1/tasks", auth: true, body: task, idempotencyKey }),
    completedTasks: (page = {}) => {
      const query = new URLSearchParams();
      if (page.before !== undefined) query.set("before", page.before);
      if (page.limit !== undefined) query.set("limit", String(page.limit));
      const search = query.toString();
      return request({
        method: "GET",
        path: search ? `/v1/tasks/completed?${search}` : "/v1/tasks/completed",
        auth: true,
      });
    },
    taskTrends: (days) =>
      request({ method: "GET", path: `/v1/tasks/trends?days=${days}`, auth: true }),
    logSet: (set, idempotencyKey) =>
      request({ method: "POST", path: "/v1/workout/sets", auth: true, body: set, idempotencyKey }),
    finishWorkout: (idempotencyKey) =>
      request({ method: "POST", path: "/v1/workout/done", auth: true, idempotencyKey }),
    deleteSet: (setId, idempotencyKey) =>
      request({
        method: "DELETE",
        path: `/v1/workout/sets/${encodeURIComponent(setId)}`,
        auth: true,
        idempotencyKey,
      }),
  };
}

async function send<T>(config: ApiClientConfig, options: RequestOptions): Promise<T> {
  const headers: Record<string, string> = {
    Accept: "application/json",
    "X-Chotu-App-Version": config.appVersion ?? APP_VERSION,
  };
  if (options.auth) {
    headers.Authorization = `Bearer ${config.token}`;
    if (config.memberId) {
      headers["X-Chotu-Member"] = config.memberId;
    }
  }
  if (options.idempotencyKey !== undefined) {
    headers["Idempotency-Key"] = options.idempotencyKey;
  }
  if (options.body !== undefined) {
    headers["Content-Type"] = "application/json";
  }

  const fetchImpl = config.fetch ?? fetch;
  let response: Response;
  try {
    response = await fetchImpl(`${config.serverUrl.replace(/\/+$/, "")}${options.path}`, {
      method: options.method,
      headers,
      body: options.body === undefined ? undefined : JSON.stringify(options.body),
    });
  } catch (cause) {
    throw new ApiError({ kind: "network" }, { cause });
  }

  const body = await readJson(response);
  if (response.ok) {
    if (body === undefined) {
      throw new ApiError({ kind: "server", status: response.status });
    }
    // The JSON boundary: bodies are trusted to match types.ts, which mirrors
    // the server's serde structs.
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion
    return body as T;
  }
  throw errorFor(response.status, body);
}

/** The parsed JSON body, or undefined when there is none or it is not JSON. */
async function readJson(response: Response): Promise<unknown> {
  try {
    return (await response.json()) as unknown;
  } catch {
    return undefined;
  }
}

function errorFor(status: number, body: unknown): ApiError {
  const error = isErrorBody(body) ? body : undefined;
  if (status === 401) return new ApiError({ kind: "unauthorized", status: 401 });
  if (status === 403) return new ApiError({ kind: "forbidden", status: 403 });
  if (status === 426) {
    return new ApiError({
      kind: "updateRequired",
      status: 426,
      minAppVersion: error?.min_app_version ?? null,
    });
  }
  if (status >= 400 && status < 500) {
    const message = error?.error ?? `HTTP ${status}`;
    return new ApiError(
      typeof error?.code === "string"
        ? { kind: "rejected", status, message, code: error.code }
        : { kind: "rejected", status, message },
    );
  }
  // Only coded 5xx bodies explain a state worth showing (`deletion_pending`).
  return new ApiError(
    typeof error?.code === "string"
      ? { kind: "server", status, message: error.error, code: error.code }
      : { kind: "server", status },
  );
}

function isErrorBody(body: unknown): body is ErrorBody {
  return (
    typeof body === "object" &&
    body !== null &&
    typeof (body as { error?: unknown }).error === "string"
  );
}
