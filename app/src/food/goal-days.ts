import type { FoodTrendsResponse } from "@/api";

import { shiftDate } from "./format";

type Summary = FoodTrendsResponse["summaries"][number];
type Goals = FoodTrendsResponse["goals"];

export type NutrientKey = keyof Goals;

/**
 * How a day is judged against a goal:
 * - `floor`: reach the goal or more (protein, fiber).
 * - `target`: land within {@link TARGET_TOLERANCE} of it either way (calories, carbs, fat).
 */
export type GoalRule = "floor" | "target";

export const NUTRIENTS: readonly {
  key: NutrientKey;
  label: string;
  unit: string;
  rule: GoalRule;
}[] = [
  { key: "calories", label: "Calories", unit: "kcal", rule: "target" },
  { key: "protein_g", label: "Protein", unit: "g", rule: "floor" },
  { key: "carbs_g", label: "Carbs", unit: "g", rule: "target" },
  { key: "fat_g", label: "Fat", unit: "g", rule: "target" },
  { key: "fiber_g", label: "Fiber", unit: "g", rule: "floor" },
];

export type Nutrient = (typeof NUTRIENTS)[number];

/** A `target` day within 10% of the goal is met; within 20% is close. */
export const TARGET_TOLERANCE = 0.1;
const CLOSE_TOLERANCE = 0.2;
/** A `floor` day at 90% of the goal or more is close. */
const FLOOR_CLOSE = 0.9;

export type GoalStatus = "met" | "close" | "off";

export function goalStatus(rule: GoalRule, value: number, goal: number): GoalStatus {
  if (goal <= 0) return value <= 0 ? "met" : "off";
  if (rule === "floor") {
    if (value >= goal) return "met";
    return value >= goal * FLOOR_CLOSE ? "close" : "off";
  }
  const miss = Math.abs(value - goal) / goal;
  if (miss <= TARGET_TOLERANCE) return "met";
  return miss <= CLOSE_TOLERANCE ? "close" : "off";
}

/** `150 g or more`, `2200 kcal ± 10%`. */
export function ruleText(nutrient: Nutrient, goal: number): string {
  const amount = `${Math.round(goal)} ${nutrient.unit}`;
  return nutrient.rule === "floor"
    ? `${amount} or more`
    : `${amount} ± ${Math.round(TARGET_TOLERANCE * 100)}%`;
}

export type RangeDay = {
  date: string;
  /** Null when nothing was eaten-logged that day (a steps-only sync row counts as none). */
  summary: Summary | null;
  /** The range ends on the household's today, which is still being logged. */
  isToday: boolean;
};

function hasFood(day: Summary): boolean {
  return day.calories > 0 || day.protein_g > 0 || day.carbs_g > 0 || day.fat_g > 0;
}

/** Every calendar day `from..to`, oldest first, with its summary when food was logged. */
export function rangeDays(
  trends: Pick<FoodTrendsResponse, "from" | "to" | "summaries">,
): RangeDay[] {
  const byDate = new Map(trends.summaries.filter(hasFood).map((day) => [day.date, day]));
  const days: RangeDay[] = [];
  // The server caps ranges at 90 days; the bound only guards a malformed range.
  for (let date = trends.from; date <= trends.to && days.length < 366; date = shiftDate(date, 1)) {
    days.push({ date, summary: byDate.get(date) ?? null, isToday: date === trends.to });
  }
  return days;
}

/** A day against one goal: not logged, today and not yet met, or judged. */
export type DayMark = GoalStatus | "pending" | null;

export type GoalTrack = {
  nutrient: Nutrient;
  goal: number;
  days: { date: string; value: number | null; mark: DayMark }[];
  /** Judged days that met the goal. */
  met: number;
  /** Logged days before today, plus today once it has met the goal. */
  judged: number;
  /** Met days in a row up to the latest judged day; a missed or unlogged day ends it. */
  streak: number;
};

function mark(day: RangeDay, status: GoalStatus | null): DayMark {
  if (!day.summary || status === null) return null;
  return day.isToday && status !== "met" ? "pending" : status;
}

function counts(marks: readonly DayMark[]): { met: number; judged: number; streak: number } {
  const judged = marks.filter((m) => m !== null && m !== "pending");
  let streak = 0;
  for (let i = marks.length - 1; i >= 0; i--) {
    if (marks[i] === "pending") continue;
    if (marks[i] !== "met") break;
    streak++;
  }
  return { met: judged.filter((m) => m === "met").length, judged: judged.length, streak };
}

/** One track per nutrient that has a goal, in {@link NUTRIENTS} order. */
export function goalTracks(days: readonly RangeDay[], goals: Goals): GoalTrack[] {
  return NUTRIENTS.flatMap((nutrient) => {
    const goal = goals[nutrient.key];
    if (goal === null) return [];
    const marked = days.map((day) => {
      const value = day.summary ? day.summary[nutrient.key] : null;
      const status = value === null ? null : goalStatus(nutrient.rule, value, goal);
      return { date: day.date, value, mark: mark(day, status) };
    });
    return [{ nutrient, goal, days: marked, ...counts(marked.map((d) => d.mark)) }];
  });
}

export type DailyMark = {
  date: string;
  /** Goals met that day, of `total`. */
  met: number;
  total: number;
  /** `pending`: today, with goals still open. `empty`: nothing logged. */
  state: "all" | "some" | "none" | "pending" | "empty";
};

/** Each day's goals met across every track. */
export function dailyMarks(days: readonly RangeDay[], tracks: readonly GoalTrack[]): DailyMark[] {
  return days.map((day, i) => {
    const total = tracks.length;
    const met = tracks.filter((track) => track.days[i]!.mark === "met").length;
    if (!day.summary) return { date: day.date, met, total, state: "empty" };
    if (met === total) return { date: day.date, met, total, state: "all" };
    if (day.isToday) return { date: day.date, met, total, state: "pending" };
    return { date: day.date, met, total, state: met === 0 ? "none" : "some" };
  });
}

/** Days with every goal met, out of judged days, and the current run of them. */
export function allGoalsSummary(marks: readonly DailyMark[]): {
  met: number;
  judged: number;
  streak: number;
} {
  return counts(
    marks.map((m) => {
      if (m.state === "empty") return null;
      if (m.state === "pending") return "pending";
      return m.state === "all" ? "met" : "off";
    }),
  );
}

/** Mean over logged days before today: today's total is still growing. */
export function finishedAverage(days: readonly RangeDay[], key: NutrientKey): number | null {
  const values = days.flatMap((day) => (day.summary && !day.isToday ? [day.summary[key]] : []));
  if (values.length === 0) return null;
  return values.reduce((sum, value) => sum + value, 0) / values.length;
}

export type ChartBar = {
  /** First day of the bar. */
  date: string;
  /** Days the bar covers: 1, or up to 7 for a weekly bar. */
  span: number;
  value: number | null;
  mark: DayMark;
};

/** Ranges longer than this chart weekly averages instead of single days. */
export const DAILY_BAR_LIMIT = 28;

/**
 * Bars for one nutrient: a bar a day up to {@link DAILY_BAR_LIMIT} days, else weekly
 * averages over logged days, counted back from today so the last bar is the latest week.
 */
export function chartBars(
  days: readonly RangeDay[],
  nutrient: Nutrient,
  goal: number | null,
): ChartBar[] {
  const judge = (value: number | null, isToday: boolean): DayMark => {
    if (value === null || goal === null) return null;
    const status = goalStatus(nutrient.rule, value, goal);
    return isToday && status !== "met" ? "pending" : status;
  };
  if (days.length <= DAILY_BAR_LIMIT) {
    return days.map((day) => {
      const value = day.summary ? day.summary[nutrient.key] : null;
      return { date: day.date, span: 1, value, mark: judge(value, day.isToday) };
    });
  }
  const weeks: RangeDay[][] = [];
  for (let end = days.length; end > 0; end -= 7) {
    weeks.unshift(days.slice(Math.max(0, end - 7), end));
  }
  return weeks.map((week) => {
    const finished = week.filter((day) => day.summary && !day.isToday);
    const logged = finished.length > 0 ? finished : week.filter((day) => day.summary);
    const value =
      logged.length === 0
        ? null
        : logged.reduce((sum, day) => sum + day.summary![nutrient.key], 0) / logged.length;
    return { date: week[0]!.date, span: week.length, value, mark: judge(value, false) };
  });
}
