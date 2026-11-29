// Hand-written mirrors of the coordinator's serde structs. Field names are the
// wire names (snake_case). Sources:
//   coordinator/src/api.rs          Health, Me, Profile, ErrorBody
//   coordinator/src/api/workout.rs  LogSetRequest and the workout bodies
//   coordinator/src/api/workout_history.rs  WorkoutHistoryResponse, WorkoutTrendsResponse
//   coordinator/src/api/tasks.rs    Task bodies
//   coordinator/src/api/status.rs   StatusResponse, StatusTipResponse
//   coordinator/src/api/calendar.rs CalendarResponse
//   coordinator/src/api/plan.rs     PlanResponse
// /v1 changes are additive only (docs/app-api.md), so a field here is never
// renamed or removed server-side without a 426 or a /v2.

/** `GET /v1/health` (no auth). */
export type Health = {
  status: "ok";
  /** Crate version plus git commit, e.g. `0.1.0+87dd739`. */
  server_version: string;
  /** The oldest `major.minor.patch` app the server accepts. */
  min_app_version: string;
};

export type Profile = {
  id: string;
  name: string;
  weight_unit?: WeightUnit;
};

/** `GET /v1/me`. */
export type Me = {
  device: string;
  /** The profile named by `X-Chotu-Member`, or null when none was sent. */
  member: Profile | null;
  /** Profiles this device may act as. */
  profiles: Profile[];
};

export type PlanDayKind = "rest" | "strength" | "cardio" | "mixed";

export type PlanDay = {
  weekday: string;
  kind: PlanDayKind;
  notes: string;
};

/** A prescription: the next target for a planned lift. */
export type Target = {
  /** Pounds; null is bodyweight. */
  weight_lb: number | null;
  /** Weight in the member's server-configured unit (absent on older servers). */
  weight?: number | null;
  unit?: WeightUnit;
  /** Reps per set. */
  reps: number[];
  note: string | null;
};

/** A curated hosted asset pair or public YouTube video ID. */
export type ExerciseMedia =
  | { type: "hosted"; video_url: string; poster_url: string }
  | { type: "youtube"; video_id: string };

export type PlannedExercise = {
  name: string;
  sets: number;
  /** The plan's rep range as written, e.g. `8-10`. */
  reps: string;
  target: Target | null;
  media?: ExerciseMedia;
};

export type LoggedSet = {
  id: string;
  exercise: string;
  /** Pounds, unrounded; null is bodyweight. */
  weight_lb: number | null;
  weight?: number | null;
  unit?: WeightUnit;
  reps: number;
  media?: ExerciseMedia;
};

export type Workout = {
  session_id: string;
  current_exercise: string | null;
  /** Null without a weekly plan covering today. */
  plan_day: PlanDay | null;
  /** Empty on rest days and without a plan. */
  exercises: PlannedExercise[];
  /** Oldest first, including lifts outside the plan. */
  sets: LoggedSet[];
};

/**
 * Today's planned lifts with their next targets, sent by `GET /v1/workout`
 * before a workout is open.
 */
export type TodayPlan = {
  plan_day: PlanDay | null;
  /** Never empty: the server omits `plan` on rest days and without a plan. */
  exercises: PlannedExercise[];
};

/** `GET /v1/workout`. */
export type WorkoutResponse = {
  /** The household's day this answer is for, `2026-10-24`. Absent from older servers. */
  date?: string;
  workout: Workout | null;
  /**
   * Only while no workout is open and today has planned lifts. Reading it
   * opens nothing; the first logged set starts the workout.
   */
  plan?: TodayPlan;
};

export type WeightUnit = "lb" | "kg";

/** `POST /v1/workout/sets` body. */
export type LogSetRequest = {
  exercise: string;
  /** In `unit`; null is bodyweight. Required, even when null. */
  weight: number | null;
  unit: WeightUnit;
  /** 1-100. */
  reps: number;
  /** RFC 3339 with an offset. Server time when omitted. */
  performed_at?: string;
};

/** `POST /v1/workout/sets` (201). */
export type SetLoggedResponse = {
  set: LoggedSet;
  /** The workout the set joined; for an earlier set, possibly a closed one. */
  workout: Workout;
};

/** `DELETE /v1/workout/sets/{id}` (200). */
export type SetDeletedResponse = {
  set: LoggedSet;
  workout: Workout;
};

export type SetRecord = {
  weight_lb: number | null;
  weight?: number | null;
  unit?: WeightUnit;
  reps: number;
};

export type ExerciseSummary = {
  name: string;
  sets: SetRecord[];
  next: Target | null;
  media?: ExerciseMedia;
};

/** `POST /v1/workout/done` (200). Exercises in first-logged order. */
export type WorkoutDoneResponse = {
  exercises: ExerciseSummary[];
};

/** Task wire bodies from `coordinator/src/api/tasks.rs`. */
export type Task = {
  id: string;
  title: string;
  status: "open" | "snoozed" | "done";
  due_date: string | null;
  due_at: string | null;
  due_has_time: boolean;
  assigned_to: string | null;
  email_subject: string | null;
};

export type TasksResponse = {
  /** The household's day, `YYYY-MM-DD`: tasks due on or before it are due. Absent from older servers. */
  date?: string;
  tasks: Task[];
};
export type TaskResponse = { task: Task; calendar_warning?: string };

/** `POST /v1/tasks`: a task for the caller, parsed the way Signal's `/task` is. */
export type CreateTaskRequest = {
  title: string;
  /** Signal's due text: `tomorrow 3pm`, `friday`, `2026-11-05`. */
  due?: string;
  details?: string;
};

export type CreatedTaskResponse = {
  task: Task;
  /** Context the model pulled out (addresses, preparation). */
  details: string | null;
  /** Why the saved title or due time differs from what was sent. */
  note: string | null;
  /** Null without a due time. */
  calendar: "scheduled" | "not_linked" | "failed" | null;
};

export type DoneTask = Task & {
  /** RFC 3339: when it was completed. */
  completed_at: string;
};

/** `GET /v1/tasks/completed?before=&limit=`: most recently completed first. */
export type CompletedTasksResponse = {
  tasks: DoneTask[];
  /** Opaque; pass as `before` for the next page. Null on the last page. */
  next_before: string | null;
};

/** `GET /v1/tasks/trends?days=`: tasks created and completed per household week. */
export type TaskTrendsResponse = {
  from: string;
  to: string;
  days: number;
  created: number;
  completed: number;
  /** Open tasks now, and how many of them are past due. */
  open: number;
  overdue: number;
  weeks: { week_start: string; created: number; completed: number }[];
};

/**
 * Status and plan bodies from `coordinator/src/api/status.rs` and
 * `coordinator/src/api/plan.rs`. Numbers arrive rounded the way Signal prints
 * them, so the screens show Signal's digits (docs/app-api.md).
 */
export type StatusActivity = {
  steps: number;
  active_calories: number;
  /** One decimal; null until synced. */
  sleep_hours: number | null;
  /** 1-10; null until reported. */
  energy: number | null;
};

export type FitnessOutcome = {
  intent: string | null;
  target_date: string | null;
  /** Negative once the target date has passed. */
  days_to_target: number | null;
  focus: string | null;
};

export type Nutrient = {
  key: string;
  label: string;
  /** Whole kcal for calories, otherwise one decimal. */
  amount: number;
  unit: string;
  /** A breakdown of fat, shown indented under it. */
  sub: boolean;
};

export type GoalProgress = {
  key: string;
  label: string;
  /** `actual`, `goal` and `percent` are whole numbers. */
  actual: number;
  goal: number;
  percent: number;
  /** `kcal`, `g`, or empty for steps. */
  unit: string;
};

/** `GET /v1/status`. */
export type StatusResponse = {
  /** The household's day, `2026-10-26`. */
  date: string;
  member: Profile;
  activity: StatusActivity;
  /** Synced exercise descriptions, oldest first. */
  exercises: string[];
  /** Null without fitness goals. */
  fitness: FitnessOutcome | null;
  /** Empty until calories or a macro is logged. */
  nutrition: Nutrient[];
  /** Configured goals only. */
  goals: GoalProgress[];
};

/** `GET /v1/status/tip`: the coach line Signal's `/status` ends with. */
export type StatusTipResponse = {
  date: string;
  /** Null when nothing is logged or planned yet (no model call was made). */
  tip: string | null;
};

export type CalendarEvent = {
  id: string;
  title: string;
  /** RFC 3339. */
  start: string;
  end: string;
  all_day: boolean;
  /** Household time: `all day`, `09:30–10:00`, or weekday-dated ends: `Sun 23:00–08:00`. */
  when: string;
  location: string | null;
};

/** `GET /v1/calendar`: the chosen profile's calendar today, never another member's. */
export type CalendarResponse = {
  /** The household's day. */
  date: string;
  /** False when this profile has no linked calendar (`/login calendar` in Signal). */
  linked: boolean;
  events: CalendarEvent[];
};

export type WeekPlanExercise = {
  name: string;
  sets: number;
  reps: string;
  media?: ExerciseMedia;
};

export type WeekPlanDay = {
  date: string;
  weekday: string;
  kind: PlanDayKind;
  notes: string;
  is_today: boolean;
  exercises: WeekPlanExercise[];
};

export type PlanProgress = {
  sessions_matched: number;
  sessions_planned: number;
  cardio_minutes: number;
  planned_cardio_minutes: number;
};

export type WeekPlan = {
  theme: string;
  /** Monday to Sunday. */
  days: WeekPlanDay[];
  /** Today's session with targets, the same as `GET /v1/workout`'s. */
  today: (PlanDay & { exercises: PlannedExercise[] }) | null;
  progress: PlanProgress | null;
};

/** `GET /v1/plan`. */
export type PlanResponse = {
  date: string;
  week_start: string;
  plan: WeekPlan | null;
  /** Why `plan` is null. */
  reason?: "no_fitness_goals" | "not_generated" | "unreadable";
};

/** Food bodies from `coordinator/src/api/food.rs`. */
export type Meal = {
  id: string;
  /** Sent back on edit, so a meal changed elsewhere is not overwritten. */
  revision: number;
  /** When it was eaten, RFC 3339 UTC. */
  eaten_at: string;
  description: string;
  calories: number;
  protein_g: number;
  carbs_g: number;
  fat_g: number;
};

/** `GET /v1/food` and every food write: one household day's meals, oldest first. */
export type FoodDayResponse = {
  date: string;
  meals: Meal[];
  /**
   * After an add or correction: the profile's condition watchlists the meal
   * matched, each tag once per day as in Signal. Absent when none.
   */
  watchlist_flags?: WatchlistFlag[];
};

export type WatchlistFlag = { condition: string; tags: string[] };

/**
 * `POST /v1/food`. `date` is `YYYY-MM-DD`, today or earlier. With a `photo`,
 * `description` is an optional caption and the meal is described from the photo.
 */
export type AddMealRequest = { description: string; date: string; photo?: MealPhoto };

/** A plate, package or barcode photo; the server estimates from it and does not keep it. */
export type MealPhoto = {
  /** `image/jpeg`, `image/png`, `image/webp`, `image/heic` or `image/heif`. */
  content_type: string;
  /** Standard base64, at most 8 MB decoded. */
  data: string;
};

/** `PATCH /v1/food/{id}`: the replacement description, re-estimated. */
export type EditMealRequest = { description: string; revision: number };

/**
 * `POST /v1/food/{id}/correct`: Signal's meal correction. `correction` names
 * what changed; it is required without a photo and an optional caption with
 * one. A barcode photo is refused (`422 barcode_update`).
 */
export type CorrectMealRequest = { revision: number; correction: string; photo?: MealPhoto };

/**
 * The meal's day after a correction, or a question when the correction was
 * ambiguous; `clarify` wrote nothing. `remote` is present only for a member
 * linked to Google Health: `pending` means the replacement finishes on the next sync.
 */
export type CorrectMealResponse =
  | { status: "updated"; day: FoodDayResponse; remote?: "synced" | "pending" }
  | { status: "clarify"; question: string };

/** `POST /v1/food/clear`: Signal's `/clearfood`; `date` must be the household's today. */
export type ClearDayRequest = { date: string };

/** `POST /v1/food/adjust`: Signal's `/adjustfood`, replacing today's meals with these totals. */
export type AdjustDayRequest = {
  date: string;
  calories: number;
  protein_g: number;
  carbs_g: number;
  fat_g: number;
};

/** `GET /v1/food/trends?days=`: daily nutrition summaries (the ones `/trends` reads). */
export type FoodTrendsResponse = {
  from: string;
  to: string;
  days: number;
  /** From `config.yaml`; null when unset. */
  goals: {
    calories: number | null;
    protein_g: number | null;
    carbs_g: number | null;
    fat_g: number | null;
    fiber_g: number | null;
  };
  /** Days with a summary, oldest first; other days have none. */
  summaries: {
    date: string;
    calories: number;
    protein_g: number;
    carbs_g: number;
    fat_g: number;
    fiber_g: number;
  }[];
};

/** Every error response body. */
export type ErrorBody = {
  error: string;
  /** A stable reason to act on, for the few refusals that have one (`too_old`). */
  code?: string;
  /** Only on 426. */
  min_app_version?: string;
};

/** One stored set in `GET /v1/workout/history`. */
export type HistorySet = {
  id: string;
  /** Pounds, unrounded; null is bodyweight. */
  weight_lb: number | null;
  weight: number | null;
  unit: WeightUnit;
  reps: number;
  /** RFC 3339, UTC: when the set was done. */
  performed_at: string;
};

export type HistoryWorkout = {
  session_id: string;
  /** Household-timezone day, `YYYY-MM-DD`. */
  date: string;
  /** False while the workout is still open. */
  closed: boolean;
  set_count: number;
  /** Per exercise, in first-logged order; sets oldest first. */
  exercises: { name: string; sets: HistorySet[] }[];
};

/** `GET /v1/workout/history?before=&days=`: newest workout day first. */
export type WorkoutHistoryResponse = {
  workouts: HistoryWorkout[];
  /** Pass as `before` for the next page; null on the last page. */
  next_before: string | null;
};

/** One day's working sets for an exercise: the top load and the reps done at it. */
export type TrendPoint = {
  date: string;
  /** Pounds; null when every set was bodyweight. */
  top_weight_lb: number | null;
  top_weight: number | null;
  unit: WeightUnit;
  reps: number[];
  /** All sets of the exercise that day. */
  sets: number;
};

/** `GET /v1/workout/trends?days=`: training over the last `days` household days. */
export type WorkoutTrendsResponse = {
  from: string;
  to: string;
  days: number;
  /** Days with logged sets or a synced strength session. */
  workout_days: number;
  sets: number;
  /** Monday-start weeks touching the range, oldest first. */
  weeks: { week_start: string; workout_days: number; sets: number }[];
  /** Most-trained first; points oldest first. */
  exercises: { name: string; points: TrendPoint[] }[];
};

/**
 * Wellbeing bodies from `coordinator/src/api/wellbeing.rs`. Every one is the
 * chosen profile's own data; there is no household view of health data.
 */
export type HealthCondition = {
  id: string;
  label: string;
  /** The evening check-in asks for this condition's score. */
  check_in: boolean;
  /** Food logged this many days before a score counts, `[min, max]`. */
  lag_window: [number, number];
  notes?: string;
  watchlist: string[];
};

export type FoodTag = { tag: string; label: string; description: string };

/** `GET /v1/health/conditions` and every watchlist write. */
export type ConditionsResponse = { conditions: HealthCondition[]; tags: FoodTag[] };

/** A recorded 0-5 score. A skipped day has none: it is unknown, never 0. */
export type Checkin = { date: string; condition_id: string; score: number; note?: string };

/** `GET /v1/health/checkins?from=&to=` and every check-in write (for that day). */
export type CheckinsResponse = {
  /** The household's today, the latest day a check-in can be for. */
  today: string;
  from: string;
  to: string;
  checkins: Checkin[];
};

/** `PUT /v1/health/checkins/{date}/{condition_id}`: today or up to 7 days back. */
export type CheckinRequest = { score: number; note?: string };

export type ConditionTrendDay = {
  date: string;
  score: number | null;
  sleep_hours: number | null;
  /** Watchlist tags logged in the lag window before this day. */
  watch_hits: string[];
  /** Food was logged on every day of the lag window. */
  food_covered: boolean;
};

/** `GET /v1/health/trends?days=7..90`: Signal's condition timelines, as data. */
export type HealthTrendsResponse = {
  from: string;
  to: string;
  days: number;
  thresholds: {
    /** Check-ins needed before a timeline is shown. */
    timeline_checkins: number;
    /** Sleep-matched day pairs needed before a comparison is shown. */
    comparison_pairs: number;
    sleep_caliper_hours: number;
  };
  conditions: {
    id: string;
    label: string;
    lag_window: [number, number];
    watchlist: string[];
    checkins: number;
    /** Every day of the window, oldest first. */
    days: ConditionTrendDay[];
    /** Descriptive only: score difference with the tag vs. matched days without it. */
    comparisons: { tag: string; difference: number; pairs: number }[];
  }[];
};

export type FinanceCategoryKind = "expense" | "income" | "transfer" | "investment";

/** One category of the fixed finance taxonomy. */
export type FinanceCategory = { name: string; group: string; kind: FinanceCategoryKind };

/** `GET /v1/finance/categories`: the category picker's choices, in order. */
export type FinanceCategoriesResponse = { categories: FinanceCategory[] };

/** An account the profile may see: its own or a joint one. */
export type FinanceAccount = {
  id: string;
  institution: string;
  name: string;
  type: "chequing" | "savings" | "credit" | "investment" | "loan" | null;
  /** The member ID or `joint`. */
  owner: string;
  /** RFC 3339; null when no CSV import is recorded. */
  last_import_at: string | null;
  last_transaction_at: string | null;
};

/** `GET /v1/finance/accounts`. */
export type FinanceAccountsResponse = { accounts: FinanceAccount[] };

export type FinanceTransaction = {
  id: string;
  /** Household-timezone day. */
  date: string;
  timestamp: string;
  /** Signed cash flow in `currency`: negative is money out. */
  amount: number;
  currency: string;
  merchant: string;
  category: string;
  group: string;
  kind: FinanceCategoryKind;
  /** Statement rows only. */
  account?: string;
  /** `email` rows are not on a statement yet. */
  source: "statement" | "email" | "receipt";
  notes?: string;
  hidden: boolean;
};

/** `GET /v1/finance/transactions?from=&to=&account=&category=&q=&hidden=` (at most 90 days). */
export type FinanceTransactionsResponse = {
  from: string;
  to: string;
  transactions: FinanceTransaction[];
};

/**
 * `PATCH /v1/finance/transactions/{id}`; the response is the updated
 * `FinanceTransaction`. Absent fields stay; `null` resets to the imported value.
 */
export type FinanceTransactionEditRequest = {
  category?: string | null;
  merchant?: string | null;
  notes?: string | null;
  hidden?: boolean;
};

/** `GET /v1/finance/overview?month=YYYY-MM`, in the base `currency`. */
export type FinanceOverviewResponse = {
  month: string;
  currency: string;
  income: number;
  spending: number;
  net: number;
  /** Largest first. */
  spending_by_group: { group: string; amount: number }[];
  budgets: { category: string; spent: number; limit: number; pct: number }[];
};
